# 04 — Moteur « JAR MuleSoft »

> Itération 2. Décrit le second moteur de calcul : l'exécution du `secure-properties-tool.jar` officiel
> de MuleSoft par une JVM locale, en alternative à l'implémentation Rust embarquée.

## 1. Pourquoi deux moteurs

Le moteur interne (`src/crypto.rs`) reproduit l'algorithme MuleSoft et reste la voie par défaut : aucune
JVM, aucune dépendance externe, quelques microsecondes par opération. Il ne peut pas, en revanche, garantir
qu'il suit la version du JAR utilisée par un projet donné : autre version de Mule, autre algorithme, autre
cas limite.

Le mode JAR répond à ce besoin : l'utilisateur désigne le fichier officiel, l'outil l'exécute, et la valeur
produite est **par construction** celle du runtime. L'interface ne change pas : même opération, mêmes
champs, mêmes options ; seul le moteur de calcul diffère.

## 2. Prérequis

| Prérequis | Détail |
|---|---|
| Java | Installé **et présent dans le PATH** (recherche complétée par `JAVA_HOME/bin`). Java 17 recommandé par MuleSoft ; le `secure-properties-tool.jar` historique est compilé en Java 8 et démarre dès cette version, tandis que la variante `secure-properties-tool-j17.jar` exige Java 17. |
| Fichier JAR | Le `secure-properties-tool.jar` officiel, récupéré auprès de MuleSoft (documentation « Secure Properties Tool ») ou dans les outils de l'édition Anypoint. Une archive quelconque est refusée à la vérification. |

L'outil ne recherche pas le JAR tout seul : le chemin est choisi une fois, puis mémorisé.

## 3. Utilisation

1. Choisir le moteur **JAR MuleSoft** en haut de la fenêtre.
2. Cliquer sur **Choisir le JAR…** et désigner le fichier `secure-properties-tool.jar`.
   La vérification démarre automatiquement.
3. Lire l'état : « Java 17.0.21.1 — JAR vérifié » en vert, ou le message d'erreur en rouge.
4. Chiffrer ou déchiffrer normalement. Le reste de l'écran est identique au mode interne.

Le chemin et le moteur choisi sont conservés d'un lancement à l'autre dans
`~/.config/encrypt-decryptR/config.json` (Linux), `%APPDATA%\encrypt-decryptR\config.json` (Windows) ou
`~/Library/Application Support/encrypt-decryptR/config.json` (macOS). Ce fichier ne contient **que** le
moteur et le chemin : jamais de clé, jamais de texte saisi.

Au lancement suivant, si le mode JAR était actif, la vérification est relancée automatiquement pour que
l'état affiché soit à jour.

## 4. Ce que fait réellement le JAR

Comportement relevé sur le fichier livré (`Main-Class` `com.mulesoft.tools.SecurePropertiesTool`,
bytecode Java 8, `mule-encryption 1.9.7`) :

```
java -cp <jar> com.mulesoft.tools.SecurePropertiesTool \
     string <encrypt|decrypt> <ALGORITHME> <MODE> <clé> <valeur> [--use-random-iv]
```

| Point | Comportement | Conséquence dans l'outil |
|---|---|---|
| Algorithme | nom d'énumération Java, **sensible à la casse** (`AES`, pas `aes`) | table de correspondance, le libellé d'interface n'est jamais transmis |
| Modes | `CBC`, `CFB`, `ECB`, `OFB`, `GCM` | seul CBC est exposé par l'interface, comme avant |
| Chiffrement | base64 nu sur stdout, sans `![...]` | l'enrobage Mule est appliqué par l'outil, pas par le JAR |
| Déchiffrement | refuse `![...]` (`Illegal base64 character 21`) | l'enrobage est retiré avant l'appel |
| Erreur métier | message sur stderr, code de sortie 2 | traduit puis affiché avec la sortie brute |
| Arguments invalides | `Invalid arguments` + `Usage:` sur stdout, code 1 | message dédié |
| Mauvais fichier | `ClassNotFoundException` sur stderr, code 1 | message « JAR MuleSoft exploitable » |

Le JAR valide lui-même la clé : un message comme `Invalid AES key length: 5 bytes` est restitué tel quel
sous la traduction française.

## 5. Vérification et messages d'erreur

Le bouton **Vérifier** fait deux choses, dans un fil séparé pour ne jamais figer la fenêtre :

1. localiser `java` et lire sa version (`java -version`, lue sur stderr) ;
2. lancer le JAR sans argument : l'aide du JAR doit apparaître. Un `ClassNotFoundException` désigne un
   mauvais fichier, une erreur de lancement une JVM inutilisable.

| Situation | Message |
|---|---|
| Aucun `java` trouvé | `Java introuvable dans le PATH. Installez un JRE 17 et vérifiez le PATH.` |
| Chemin mémorisé disparu | `Fichier JAR introuvable : <chemin>` |
| Fichier qui n'est pas le JAR MuleSoft | `Le fichier choisi n'est pas un JAR MuleSoft exploitable.` |
| JAR en erreur | `Le JAR a refusé l'opération.` suivi de la sortie Java brute |
| Aucune valeur produite | `Le JAR n'a rendu aucune valeur exploitable.` |
| JVM bloquée | `Le JAR n'a pas rendu la main en 15 s ; exécution interrompue.` |

Aucune opération n'est possible tant que la vérification n'a pas réussi : le bouton d'action reste inactif
et un rappel s'affiche.

## 6. Limites connues

| Réf. | Limite |
|---|---|
| L-8 | La clé transite en argument de ligne de commande : elle est visible dans la table des processus (`ps`) pendant l'exécution. Le JAR n'offre ni stdin ni fichier pour la clé. |
| L-9 | Latence de la JVM : environ 0,3 à 1 s par opération, contre quelques microsecondes en interne. |
| L-10 | Le mode dégrade volontairement les performances contre la garantie de conformité ; le moteur interne reste le défaut. |
| L-11 | Les messages d'erreur du JAR sont en anglais ; la traduction française les précède mais ne les remplace pas. |
| L-12 | Aucune détection automatique du JAR dans les dossiers d'Anypoint Studio : le chemin est choisi à la main. |
| L-13 | Le sélecteur de fichier est **dessiné par l'application** (dialogue egui intégré à la fenêtre), pas une boîte de dialogue native de l'OS : il n'offre ni favoris, ni lecteurs réseau, ni les raccourcis habituels du système. Choix assumé pour ne dépendre d'aucune bibliothèque graphique système ; un dialogue natif (`rfd`) exigerait GTK3 sous Linux, ou le service `xdg-desktop-portal`. |

## 7. Tests

- `cargo test` : 24 tests unitaires (configuration, construction des arguments, normalisation des sorties,
  classification des erreurs, non-régression du moteur interne). Ils tournent aussi en CI, dans le job
  `test` du workflow `build`, avant toute compilation de livrable.
- Recette contre le JAR réel, activée par deux variables d'environnement :

```bash
PATH=/chemin/jre-17/bin:$PATH \
MULESOFT_JAR=/chemin/secure-properties-tool.jar \
cargo test -- --nocapture
```

Les tests d'intégration vérifient les trois vecteurs de référence, le déchiffrement, le round-trip avec et
sans IV aléatoire, l'équivalence stricte des deux moteurs et les chemins d'erreur. Sans `MULESOFT_JAR` ou
sans `java`, ils s'annoncent `SKIP` et ne comptent pas comme un échec.
