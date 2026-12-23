# encrypt-decryptR

Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft** — algorithmes AES,
Blowfish, DES, DESede et RC2 ; modes CBC, CFB, ECB, OFB et GCM (AES uniquement).

Rust + [egui/eframe](https://github.com/emilk/egui). Deux moteurs de calcul : une implémentation Rust
embarquée (aucune JVM, aucun accès réseau) et, en option, l'exécution du **JAR officiel MuleSoft**
(`secure-properties-tool.jar`) par une JVM locale pour recouper les valeurs avec le runtime de référence.

[![build](https://github.com/LudovicLeBris/encrypt-decryptR/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/LudovicLeBris/encrypt-decryptR/actions/workflows/build.yml)

## Aperçu

| Thème sombre | Thème clair |
|---|---|
| ![Interface en thème sombre](documentation/captures/interface-sombre.png) | ![Interface en thème clair](documentation/captures/interface-clair.png) |

## Télécharger

| Plateforme | Archive | Notes |
|---|---|---|
| **macOS** (universel Intel + Apple Silicon) | [`encrypt-decryptR-macos-universal.zip`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/encrypt-decryptR-macos-universal.zip) | minimum macOS 11 |
| **Windows** x64 | [`encrypt-decryptR-windows-x86_64.zip`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/encrypt-decryptR-windows-x86_64.zip) | exécutable autonome |
| **Linux** x86_64 | [`encrypt-decryptR-linux-x86_64.tar.gz`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/encrypt-decryptR-linux-x86_64.tar.gz) | glibc 2.35+, X11 ou Wayland |

Empreintes des trois archives : [`SHA256SUMS`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/SHA256SUMS)

Sur macOS, glisser `Encrypt-decryptR.app` dans `/Applications` ; sur Windows, dézipper et lancer le
`.exe` ; sur Linux, `tar -xzf …` puis `./encrypt-decryptR`.

> **Avertissement au premier lancement.** Les binaires ne sont ni notarisés par Apple ni signés pour
> Windows : macOS affiche « développeur non identifié » (clic droit → **Ouvrir**, ou
> `xattr -d com.apple.quarantine Encrypt-decryptR.app`) et SmartScreen affiche « Windows a protégé votre
> PC » (**Informations complémentaires** → **Exécuter quand même**). Détails :
> [`documentation/03-builds-et-releases.md`](documentation/03-builds-et-releases.md).

Toutes les versions : [releases](https://github.com/LudovicLeBris/encrypt-decryptR/releases).

## Utilisation

1. Choisir le **moteur** : « Interne » (par défaut, aucune dépendance) ou « JAR MuleSoft ».
2. Choisir **Encrypt** ou **Decrypt**.
3. Choisir l'**algorithme** et le **mode**. Saisir la clé : 16, 24 ou 32 octets pour AES, 8 pour DES, 24
   pour DESede, 4 à 56 pour Blowfish, 5 à 128 pour RC2. C'est une clé, pas un mot de passe — aucune
   dérivation, aucun KDF.
4. Coller la valeur ; au déchiffrement, la syntaxe Mule `![...]` est acceptée telle quelle.
5. Cocher **Random IV** si les valeurs du projet ont été chiffrées avec `--use-random-iv` (toujours actif
   avec GCM, sans effet avec ECB).

Les valeurs produites sont compatibles octet pour octet avec celles de Mule : la même clé et le même
texte donnent la même sortie, et Mule déchiffre ce que produit l'outil.

### Thème, zoom, raccourcis

- **Thème** : sombre par défaut ; le bouton de la barre supérieure bascule en clair, et le choix est
  mémorisé. Aucun suivi automatique du thème du système.
- **Zoom** : `−` / pourcentage / `+` dans la barre supérieure (20 % à 500 %, pas de 10 %) ; cliquer sur le
  pourcentage revient à 100 %. Le facteur est mémorisé.
- **Raccourcis** : `Ctrl+Entrée` lance l'opération, `Ctrl+Maj+C` copie le résultat, `Ctrl +` / `Ctrl -` /
  `Ctrl 0` agissent sur le zoom (`Cmd` sur macOS).
- Taille et position de la fenêtre sont retrouvées au lancement suivant.
- La fenêtre porte son icône et s'annonce comme `encrypt-decryptR` au système : plus de « inconnu » dans le
  sélecteur de tâches.

Détails et limites : [`documentation/05-interface.md`](documentation/05-interface.md).

### Mode JAR MuleSoft

Pour garantir la conformité avec le runtime d'un projet, l'outil peut déléguer le calcul au JAR officiel.

1. Cocher le moteur **JAR MuleSoft**.
2. Cliquer sur **Choisir le JAR…** et désigner `secure-properties-tool.jar`
   ([téléchargement officiel MuleSoft](https://docs.mulesoft.com/mule-runtime/latest/_attachments/secure-properties-tool.jar)).
   La vérification se lance automatiquement et affiche la version de Java détectée.
3. Chiffrer ou déchiffrer normalement : l'écran ne change pas.

Prérequis : Java installé **et présent dans le PATH** (Java 17 recommandé ; le JAR historique démarre dès
Java 8, la variante `-j17.jar` exige Java 17), et le fichier JAR officiel de MuleSoft. Le chemin et le
moteur choisi sont mémorisés entre deux lancements — dans un fichier de configuration qui ne contient
jamais de clé. Détails, messages d'erreur et limites : [`documentation/04-moteur-jar.md`](documentation/04-moteur-jar.md).

## Dépendances

Dépendances directes (versions figées par `Cargo.lock`, toutes sous licence permissive MIT/Apache-2.0) :

| Crate | Rôle |
|---|---|
| `eframe` / `egui` | fenêtre, interface et thèmes |
| `egui-file-dialog` | sélecteur du fichier JAR |
| `aes`, `blowfish`, `des`, `rc2` | chiffrements par blocs AES, Blowfish, DES/DESede et RC2 |
| `aes-gcm` | mode GCM (AES uniquement) |
| `base64` | encodage des valeurs chiffrées |
| `rand` | IV et nonce aléatoires |
| `serde`, `serde_json` | configuration et fichiers de langue |
| `dirs` | dossier de configuration standard du système |
| `image` | icône embarquée dans le binaire |
| `ureq` | vérification manuelle des mises à jour (HTTPS, TLS `rustls` embarqué) |
| `webbrowser` | ouverture des liens (dépôt, release) dans le navigateur par défaut |

Aucune bibliothèque système n'est requise pour le moteur interne ; seule la détection des dépendances
transitives et le fichier `Cargo.lock` font foi (`cargo tree`).

## Compiler

```bash
cargo run              # lancement en développement
cargo build --release  # binaire dans target/release/
cargo clippy --all-targets -- -D warnings
cargo test             # tests unitaires ; les tests du mode JAR se désactivent sans JVM
```

> **Windows — piège de l'éditeur de liens.** Git pour Windows installe un `link.exe` (outil coreutils)
> dans `usr\bin` : s'il passe avant celui de Visual Studio, la compilation échoue avec
> `link: extra operand … Try 'link --help'`. Compiler depuis un **x64 Native Tools Command Prompt for VS**
> (ou après `vcvars64.bat`), et vérifier `where link` : la première entrée doit être
> `…\VC\Tools\MSVC\<version>\bin\Hostx64\x64\link.exe`. Le prérequis est le workload
> « Développement Desktop en C++ » des Build Tools Visual Studio.

Les tests unitaires tournent aussi dans la CI (job `test` du workflow `build`), avant toute compilation de
livrable.

Recette du mode JAR contre le fichier réel :

```bash
PATH=/chemin/vers/jre-17/bin:$PATH MULESOFT_JAR=/chemin/secure-properties-tool.jar cargo test
```

## Documentation

| Document | Contenu |
|---|---|
| [`documentation/01-objectif.md`](documentation/01-objectif.md) | Contexte, problème, objectif, périmètre |
| [`documentation/02-specifications-iteration-1.md`](documentation/02-specifications-iteration-1.md) | Spécification de l'itération 1 telle que livrée : récits utilisateur, critères d'acceptation, algorithme, vecteurs de référence, limites |
| [`documentation/03-builds-et-releases.md`](documentation/03-builds-et-releases.md) | Builds macOS / Windows / Linux via GitHub Actions : miroir, workflow, compatibilité, signature, limites |
| [`documentation/04-moteur-jar.md`](documentation/04-moteur-jar.md) | Moteur JAR : prérequis Java, grammaire réelle du JAR, vérification, messages d'erreur, limites |
| [`documentation/05-interface.md`](documentation/05-interface.md) | Interface : blocs, thème clair/sombre, zoom, raccourcis, mémoire de fenêtre, fichier de configuration |
| [`specs/moteur-jar/`](specs/moteur-jar/) | Exigences, conception technique et découpage de l'itération 2 |
| [`specs/refonte-ui/`](specs/refonte-ui/) | Exigences, conception technique et découpage de l'itération 3 (interface) |

## État

**0.3.1.** Deux moteurs de calcul, interface retravaillée, correctifs Windows et accessibilité clavier.

- Itération 1 : AES (128/192/256) en mode CBC, IV dérivé de la clé (comportement MuleSoft par défaut) ou
  IV aléatoire, format `![...]` optionnel.
- Itération 2 : second moteur exécutant le JAR officiel MuleSoft, choix mémorisé entre deux lancements,
  vérification explicite de Java et du JAR. 30 tests automatisés, dont la recette croisée des deux moteurs
  contre le JAR réel (vecteurs de référence, round-trip, équivalence stricte).
- Itération 3 : interface en blocs titrés, thème clair/sombre mémorisé, zoom 20–500 % mémorisé, actions
  Coller / Effacer / Copier, indicateur de validité de la clé, raccourcis clavier, mémoire de fenêtre,
  icône et identité `encrypt-decryptR` pour le système — calculs strictement inchangés. 46 tests
  automatisés.

macOS est produit par GitHub Actions sur ce miroir public (runners macOS gratuits). Le développement se
fait sur une forge Forgejo auto-hébergée ; ce dépôt en est le miroir de publication.

## Licence

**MIT** — voir [`LICENSE`](LICENSE). Utilisation, modification et redistribution autorisées, y compris
dans un produit commercial, sous la seule condition de conserver l'avis de copyright et le texte de la
licence. Aucune garantie.

MuleSoft est une marque de Salesforce, Inc. Ce projet est indépendant, sans affiliation ni approbation.

