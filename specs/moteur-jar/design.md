# Itération 2 — Conception technique du moteur « JAR MuleSoft »

> Conception soumise à validation avant toute implémentation. Elle s'appuie sur les exigences de
> `specs/moteur-jar/requirements.md` (validées le 2026-12-15) et sur des mesures faites sur le JAR réel
> fourni par Ludovic, exécuté avec un JRE 17 portable.

## 1. Ce que le JAR fait réellement (mesuré, pas supposé)

JAR de référence : `/home/llb/projets/secure-properties-tool.jar`, `Main-Class`
`com.mulesoft.tools.SecurePropertiesTool`, bytecode Java 8, version Maven `1.1.0-SNAPSHOT`,
`mule-encryption 1.9.7`.

| Observation | Conséquence sur la conception |
|---|---|
| L'algorithme doit être le **nom exact de l'énumération Java**, sensible à la casse : `aes` → `Invalid arguments`, `AES` → OK | Table de correspondance explicite côté Rust ; ne jamais passer le libellé d'affichage |
| Modes acceptés : `CBC`, `CFB`, `ECB`, `OFB`, `GCM` | Même correspondance pour le mode |
| Algorithmes acceptés : `AES`, `Blowfish`, `DES`, `DESede`, `Camellia`, `CAST5`, `CAST6`, `Noekeon`, `Rijndael`, `SEED`, `Serpent`, `Skipjack`, `TEA`, `Twofish`, `XTEA`, `RC2`, `RC5`, `RC6`, `RSA` | L'UI de l'itération 2 n'expose qu'AES/CBC, comme aujourd'hui ; le mapping est une table, prête à s'étendre |
| Chiffrement : base64 **nu** sur stdout, sans `![...]` | L'enrobage reste entièrement à la charge de l'outil Rust, comme au moteur interne |
| Déchiffrement : **ne tolère pas** `![...]` — `Illegal base64 character 21` (le `!`) | Le retrait de l'enrobage doit être fait **avant** l'appel (CA-4.1), comme au moteur interne |
| Erreur métier → message sur **stderr**, code de sortie **2**, pas de valeur sur stdout | Distinguer `stdout` (résultat) et `stderr` (diagnostic) |
| Arguments invalides → texte `Invalid arguments` + `Usage:` sur **stdout**, code **1** | Ne jamais chercher un résultat dans stdout si le code ≠ 0 |
| JAR absent de la classe → `ClassNotFoundException` sur stderr, code 1 | Cas « JAR invalide » distinct |
| `--use-random-iv` en 7ᵉ position, optionnelle | Position explicite à la fin |
| Clé invalide → `Invalid AES key length: N bytes`, code 2 | Message anglais restitué brut + traduction |
| Chemins, valeurs avec espaces, accents, `!`, `$` | Passent correctement **sans shell** |

Vecteurs vérifiés via le JAR (identiques à `documentation/02-specifications-iteration-1.md` §4) :

```
AES CBC 1234567890123456            "secret"                 → gmhxU9Ir4kk8AGO/NHD3cQ==
AES CBC 123456789012345678901234    "mule secure properties" → Lz2HW7Xxxioes6WJRbcY6Sa6m5Q5qUDpsA3iQwn48aY=
AES CBC 12345678901234567890123456789012 "mule secure properties" → ZPt8wxFAJAjc/Mu+IIpwGBfG27DdqbPTyopCq7Chcls=
```

## 2. Architecture

Trois modules, une seule porte d'entrée pour l'interface.

```
src/
  main.rs          interface egui — inchangée dans sa logique, + sélecteur de moteur et encart prérequis
  crypto.rs        moteur interne existant — NON MODIFIÉ
  engine.rs        façade : enum Engine, aiguillage, vérification des prérequis
  jar.rs           appel du JAR : construction des arguments, exécution, normalisation des sorties
  config.rs        persistance du réglage (moteur + chemin du JAR)
```

### 2.1 Façade `engine.rs`

```rust
pub enum EngineKind { Native, Jar }

pub struct Engine {
    pub kind: EngineKind,
    pub jar_path: Option<PathBuf>,
}

impl Engine {
    pub fn process(&self, req: &Request) -> Result<String, String>;
}
```

`Request` porte `operation`, `algorithm`, `mode`, `key`, `input`, `use_random_iv` — exactement les
paramètres actuels de `crypto::process`, plus rien. `crypto.rs` garde sa signature : aucune modification
du moteur interne, donc aucun risque de régression sur les vecteurs de l'itération 1.

Les deux moteurs retournent `Result<String, String>`, la valeur **sans** enrobage : l'application de
`![...]` reste dans `main.rs`, à un seul endroit, comme aujourd'hui.

### 2.2 Appel du JAR `jar.rs`

```rust
pub struct JarCall<'a> {
    pub jar: &'a Path,
    pub java: &'a Path,          // binaire java résolu une fois pour la session
    pub operation: Operation,
    pub algorithm: Algorithm,
    pub mode: CipherMode,
    pub key: &'a str,
    pub value: &'a str,          // déjà nettoyée (trim + retrait de ![ ])
    pub use_random_iv: bool,
}

pub fn build_args(call: &JarCall) -> Vec<OsString>;   // pure, testable
pub fn run(call: &JarCall, java: &Path, timeout: Duration) -> Result<String, JarError>;
pub fn normalize_stdout(raw: &str) -> Option<String>; // pure, testable
```

Arguments produits (`java` étant passé à `Command::new`, jamais par un shell) :

```
-cp <jar> com.mulesoft.tools.SecurePropertiesTool string <encrypt|decrypt> <AES> <CBC> <clé> <valeur>
[--use-random-iv]
```

- `-cp` + classe principale plutôt que `-jar` : c'est la forme documentée par l'outil, indépendante du
  manifeste, et elle rend l'erreur `ClassNotFoundException` interprétable comme « mauvais fichier ».
- Aucun `sh -c`, aucun `cmd /c` : c'est l'OS qui quote. Sous Windows, `CREATE_NO_WINDOW` (0x08000000) pour
  qu'aucune console noire ne clignote au-dessus de la fenêtre.
- `java` est résolu **une fois par session** (`java` sous Unix, `java.exe` sous Windows, d'abord dans le
  `PATH`, puis `$JAVA_HOME/bin`), et non à chaque frappe.
- `normalize_stdout` : dernière ligne non vide, `trim()`, retrait d'un éventuel `![...]` (défense contre
  une future version du JAR qui enroberait sa sortie).

### 2.3 Erreurs `JarError`

Une énumération, un message français par variante, et un champ `detail` qui porte la sortie brute Java :

| Variante | Message affiché |
|---|---|
| `JavaNotFound` | `Java introuvable dans le PATH. Installez un JRE 17 et vérifiez le PATH.` |
| `JarNotFound(path)` | `Fichier JAR introuvable : <chemin>` |
| `JarUnusable(detail)` | `Le fichier choisi n'est pas un JAR MuleSoft exploitable.` + détail |
| `ToolRejected(detail)` | message traduit de la cause (`Invalid AES key length…` → `Longueur de clé refusée par le JAR : …`) + stderr brut |
| `EmptyOutput` | `Le JAR n'a rendu aucune valeur exploitable.` + sortie brute |
| `Timeout(d)` | `Le JAR n'a pas rendu la main en <d> s ; exécution interrompue.` |
| `Spawn(msg)` | `Impossible de lancer java : <msg>` |

Le détail brut est affiché sous le message, jamais tronqué, jamais journalisé avec la clé (la ligne de
commande complète n'est pas mise dans le message d'erreur).

### 2.4 Exécution non bloquante

L'appel dure 0,3 à 1 s : l'exécuter dans `update()` gèlerait la fenêtre (CA-6.3). Un fil de travail est
lancé par opération, le résultat revient par `std::sync::mpsc`, l'interface est réveillée par
`ctx.request_repaint()`. Pendant l'exécution : bouton d'action désactivé, libellé « Chiffrement en
cours… », double clic impossible.

Le timeout est appliqué dans le fil (`try_wait` toutes les 50 ms, `kill()` puis message `Timeout`) :
l'interface, elle, n'attend jamais.

### 2.5 Pourquoi pas d'encapsulation de la JVM (JNI)

Option examinée et écartée, pour des raisons mesurées sur le JAR réel :

1. **`System.exit` tue le processus hôte.** `SecurePropertiesTool.main()` termine par `System.exit(...)` sur
   ses chemins d'erreur — c'est l'origine du code de sortie 2 observé sans trace d'exception quand la clé
   est trop courte. Sous JNI, une clé de 5 caractères fermerait l'application entière.
2. **Une JVM ne se crée qu'une fois par processus.** Changer de JAR, réessayer après un `exit`, ou
   réinitialiser un état cassé devient impossible sans redémarrer l'outil.
3. **Aucune API stable.** La seule entrée documentée du JAR est `main` ; appeler les classes internes
   (`EncrypterBuilder`, `mule-encryption 1.9.7`) lie l'outil à une version précise du fichier et casse à la
   première mise à jour.
4. **Aucun prérequis supprimé.** Il faudrait de toute façon une JVM installée, plus la localisation de
   `libjvm.so` / `jvm.dll` propre à chaque OS — plus complexe qu'un binaire `java` dans le PATH.
5. **Capturer stdout/stderr in-process** impose de détourner `System.out` globalement ; le sous-processus
   donne les trois flux et un `kill()` propre, donc le timeout.
6. **Sécurité et robustesse** : `unsafe` + crate `jni`, aucun bac à sable, un plantage natif devient un
   crash de l'interface.

Le sous-processus isole, borne et reste remplaçable ; il gagne ~0,5 s de latence, seul coût réel.

## 3. Persistance `config.rs`

```json
{ "version": 1, "engine": "jar", "jar_path": "/chemin/secure-properties-tool.jar" }
```

- Emplacement via le crate `dirs` (`config_dir()`), donc `~/.config/…` / `%APPDATA%` / `Application
  Support` selon l'OS, sous-dossier `encrypt-decryptR/`.
- Écriture **atomique** (fichier temporaire dans le même dossier puis `rename`), pour ne jamais laisser un
  JSON tronqué si l'application est tuée.
- Lecture tolérante : fichier absent, illisible, JSON invalide ou champ inconnu → configuration par défaut
  (moteur Interne, pas de JAR) et avertissement non bloquant affiché une fois. Le fichier est réécrit à la
  première modification.
- Aucune clé, aucun texte utilisateur n'est persisté. Test unitaire dédié qui relit le fichier écrit et
  vérifie qu'il ne contient que les deux champs attendus.
- Écriture à chaque changement de moteur ou de JAR, pas à chaque frappe.

## 4. Interface

Ajouts, sans réorganisation du reste :

1. **Sélecteur de moteur** juste sous le titre : deux boutons radio « Interne » / « JAR MuleSoft ».
2. **Bloc JAR**, visible seulement en mode JAR :
   - champ chemin en lecture seule (`TextEdit` désactivé) ;
   - bouton « Choisir le JAR… » ;
   - bouton « Vérifier » ;
   - état de la vérification (badge vert avec version Java / message rouge).
3. **Encart de prérequis** repliable (ouvert par défaut au premier passage en mode JAR), texte de CA-5.1.
4. Le reste — opération, algorithme, mode, Random IV, Format Mule, clé, entrée, bouton, résultat —
   inchangé, donc US-1 CA-1.3 est satisfait structurellement.

Sélecteur de fichiers : crate `egui-file-dialog` (dialogue **dans** la fenêtre, pur egui). Motif : `rfd`
tire GTK3 sous Linux et casse la compilation sans `libgtk-3-dev` ; sa variante `xdg-desktop-portal` n'est
utilisable que si le service est présent sur la machine, ce qui n'est pas le cas ici. Le dialogue intégré
n'ajoute aucune dépendance système et se comporte pareil sur les trois OS ; contrepartie assumée : ce n'est
pas une boîte native (limite L-13 de `documentation/04-moteur-jar.md`). Filtre `*.jar`, démarrage dans le
dernier dossier utilisé si connu.

Vérification (CA-5.2, CA-5.3) : deux temps, exécutés aussi dans le fil de travail —
`java -version` (présence + version, lue sur stderr, première ligne entre guillemets), puis un appel réel
`java -cp <jar> com.mulesoft.tools.SecurePropertiesTool` **sans argument** : le JAR répond le texte
`Usage…` avec le code 1. Un code 1 accompagné de `Usage` = JAR valide ; une `ClassNotFoundException` = JAR
invalide ; une erreur de lancement = Java inutilisable. `verified = true` seulement dans le premier cas,
remis à `false` à chaque changement de JAR ou de moteur.

## 5. Dépendances ajoutées

| Crate | Rôle | Justification |
|---|---|---|
| `dirs` | dossier de configuration par OS | évite une table de chemins maison |
| `serde` + `serde_json` | lecture/écriture du JSON de configuration | standard, déjà transitivement présent dans l'arbre eframe |
| `egui-file-dialog` | sélecteur de fichier intégré | zéro dépendance système, contrairement à `rfd` |

Aucune ne touche au réseau ni à la crypto. `crypto.rs` reste sur `aes`/`cbc`/`base64`/`rand`.

## 6. Tests

Unitaires (toujours exécutés, sans JVM) :

- `build_args` : ordre exact, présence conditionnelle de `--use-random-iv`, valeur contenant espaces,
  accents, `!`, `$`, guillemets, chemin de JAR avec espaces.
- `normalize_stdout` : base64 nu, `![…]`, sortie multi-lignes bruitée, sortie vide, espaces autour.
- Détection et retrait de l'enrobage avant appel (le JAR ne le tolère pas).
- `config` : aller-retour complet, JSON corrompu → défauts, fichier absent → défauts, absence de champ
  sensible.
- `Engine::process` en mode Interne : non-régression, mêmes résultats qu'avant.

Intégration (nécessitent `java` et un JAR, sinon **ignorés silencieusement**) :

- Les trois vecteurs de référence, via le JAR → CA-7.1.
- Déchiffrement des trois valeurs → CA-7.2.
- Round-trip avec et sans `--use-random-iv` → CA-7.3.
- Équivalence stricte moteur interne / JAR sur un jeu de valeurs variées.
- Cas d'erreur : clé trop courte, mauvaise clé, JAR inexistant.

Activation : variable d'environnement `MULESOFT_JAR` (chemin du JAR) et `java` présent dans le `PATH` ;
sinon les tests affichent `SKIP` et ne comptent pas comme échec (CA-7.4). Documenté dans le README.
Exemple de commande locale :

```bash
PATH=/home/llb/.hermes/tools/jre-17/bin:$PATH \
MULESOFT_JAR=/home/llb/projets/secure-properties-tool.jar \
cargo test -- --nocapture
```

## 7. Documentation

> Ces documents sont des **livrables d'implémentation** (tâches T7 et T8 de `tasks.md`), pas des fichiers
> existants : à l'étape de conception, seuls `specs/moteur-jar/requirements.md` et `design.md` existent.

- Nouveau `documentation/04-moteur-jar.md` : pourquoi deux moteurs, prérequis Java (17 recommandé, 8
  minimum selon le JAR), comportement observé du JAR (grammaire, codes de sortie), limites (clé visible
  dans `ps`, latence, messages en anglais).
- `documentation/02-specifications-iteration-1.md` : encart « suite → itération 2 » en tête, sans réécrire
  le contenu livré.
- `README.md` : section « Mode JAR MuleSoft » avec la procédure de vérification et la commande de test.
- Journal Obsidian : entrée datée à chaque étape franchie.

## 8. Versions et releases

- Aucune release, aucun tag, aucun push vers le miroir GitHub tant que la fonctionnalité n'est pas validée
  en `main`. Tout le travail reste sur `feat/moteur-jar`.
- Version `Cargo.toml` inchangée (0.1.2) pendant le développement ; passage à `0.2.0` au moment de la
  fusion, dans le commit de release — donc après validation.
- `build.yml` inchangé : ajouter `cargo test` au workflow est proposé, mais les tests JAR y seront ignorés
  faute de JVM et de JAR sur les runners ; à décider séparément.

## 9. Risques

| Risque | Parade |
|---|---|
| Une future version du JAR change la grammaire (comme `AES` vs `aes`, déjà constaté) | Mapping centralisé, message d'erreur restituant la sortie brute, test d'intégration en garde-fou |
| `egui-file-dialog` incompatible avec egui 0.29 | Vérification à la première compilation ; repli prévu : champ de saisie de chemin + bouton « Parcourir » maison sans dépendance |
| Un JAR ouvrant une fenêtre (RSA, GCM) bloque le processus | Timeout 15 s, `kill`, message explicite |
| Le PATH de l'application GUI diffère de celui du terminal (surtout macOS) | Résolution via `PATH` **puis** `JAVA_HOME` ; message explicite si absent ; piste `/usr/libexec/java_home` documentée comme évolution |
