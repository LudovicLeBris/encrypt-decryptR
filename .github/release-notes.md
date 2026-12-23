Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft** — algorithmes AES,
Blowfish, DES, DESede et RC2 ; modes CBC, CFB, ECB, OFB et GCM (AES uniquement) — avec un moteur interne
qui ne demande aucune JVM et un mode optionnel qui délègue le calcul au JAR officiel MuleSoft.

### Nouveautés de la 0.4.0

- **Nouveaux algorithmes et modes.** Outre AES, l'outil gère Blowfish, DES, DESede et RC2 ; outre CBC,
  les modes CFB, ECB, OFB et GCM (AES uniquement). Les 21 combinaisons valides sont vérifiées octet pour
  octet contre le JAR officiel. L'indicateur de clé et l'aide s'adaptent à l'algorithme ; les
  algorithmes obsolètes (DES, DESede, RC2, Blowfish) restent disponibles pour reproduire Mule, avec un
  avertissement.
- **Interface bilingue français / anglais.** Sélecteur dans la barre supérieure, choix mémorisé d'un
  lancement à l'autre, bascule immédiate sans perdre la saisie ni le résultat. Tous les libellés, aides
  et messages d'erreur de l'outil sont traduits ; les textes restent embarqués dans le binaire.
- **Fenêtre « À propos » et vérification des mises à jour.** Le bouton `i` de la barre supérieure ouvre
  une fenêtre avec la version, la licence et le lien du dépôt. « Vérifier les mises à jour » interroge
  l'API GitHub **à la demande uniquement** (jamais au démarrage), compare les versions et propose
  d'ouvrir la page de la release s'il en existe une plus récente. Aucun téléchargement automatique.
- **Archives versionnées.** Les fichiers publiés portent leur version dans leur nom
  (`encrypt-decryptR-0.4.0-…`) ; la publication refuse un tag dont la version ne correspond pas à
  `Cargo.toml`.

### Nouveautés de la 0.3.1

Correctifs issus de la recette de la 0.3.0 sous Windows et Linux. Aucun changement de calcul.

- **Windows : le moteur JAR fonctionne.** Les chemins rendus par le sélecteur de fichiers (`\\?\C:\…`) sont
  ramenés à une forme que Java sait lire dans un classpath.
- **Windows : plus de fenêtre de console** derrière l'application.
- **Tabulation conforme à l'écran** : `Tab` et `Maj+Tab` parcourent tous les éléments dans l'ordre visuel,
  zones de saisie comprises. Les boutons momentanément inactifs (« Effacer » sur un champ vide, « Chiffrer »
  sans clé valide) n'interrompent plus le parcours : ils restent atteignables et simplement atténués.
- **Cases mémorisées** : « Format Mule `![...]` » et « Random IV » conservent leur état d'un lancement à
  l'autre. La clé, le texte saisi et le résultat ne sont jamais enregistrés.
- Compilation sans avertissement avec les compilateurs récents (littéraux `f32` explicites).

### Nouveautés de la 0.3.0

- **Interface retravaillée** : un écran en blocs titrés (MOTEUR, CHIFFREMENT, ENTRÉE, RÉSULTAT), libellés
  alignés, bouton d'action toujours à portée, zone de résultat occupant environ un tiers de la fenêtre.
  Les calculs sont strictement inchangés.
- **Thème clair ou sombre**, sombre par défaut, bascule en un clic et choix retrouvé au lancement suivant.
- **Zoom de 20 % à 500 %** (`−` / pourcentage / `+`, clic sur le pourcentage = 100 %), mémorisé, avec les
  raccourcis `Ctrl +`, `Ctrl -` et `Ctrl 0`.
- **Confort de saisie** : boutons Coller / Effacer / Copier, indicateur de validité de la clé (16, 24 ou
  32 octets), compteur de caractères du résultat, raccourcis `Ctrl+Entrée` (lancer) et `Ctrl+Maj+C`
  (copier).
- **Fenêtre mémorisée** : taille et position sont retrouvées au lancement (la position seulement là où le
  système la communique, comme sous X11).
- **Icône et identité** : l'application porte son icône et s'annonce comme `encrypt-decryptR` au système —
  plus de « inconnu » ni d'icône générique dans le sélecteur de tâches.
- **Mode JAR plus discret** : le bloc de réglages se replie, son état reste visible sous forme de pastille
  (« JAR vérifié — Java 17 », « Java introuvable »…), et il se replie de lui-même après une vérification
  réussie.

### Nouveautés de la 0.2.0

- **Second moteur : JAR MuleSoft.** L'outil peut exécuter le `secure-properties-tool.jar` officiel par une
  JVM locale, pour produire des valeurs garanties conformes au runtime d'un projet. Le choix se fait en
  haut de la fenêtre ; le chemin du JAR et le moteur retenu sont mémorisés d'un lancement à l'autre.
- **Vérification explicite.** Un bouton « Vérifier » détecte Java, lit sa version et contrôle que le
  fichier choisi est bien le JAR MuleSoft. Un mauvais fichier (archive renommée, autre version) est
  refusé avec un message clair, et aucune opération n'est possible avant vérification.
- **Erreurs distinctes** : Java absent, JAR introuvable, JAR invalide, refus du JAR, sortie vide, ou JVM
  bloquée (interruption après 15 s).
- **Équivalence vérifiée** : les trois vecteurs de référence de l'itération 1 sortent identiques au moteur
  interne, ainsi que le round-trip avec et sans IV aléatoire.

Prérequis du mode JAR : Java installé et présent dans le `PATH` (Java 17 recommandé ; le JAR historique
démarre dès Java 8). Le moteur interne reste le défaut et ne demande rien.

### Contenu de cette version

| Plateforme | Archive |
|---|---|
| macOS (universel Intel + Apple Silicon) | `encrypt-decryptR-<version>-macos-universal.zip` |
| Windows x64 | `encrypt-decryptR-<version>-windows-x86_64.zip` |
| Linux x86_64 | `encrypt-decryptR-<version>-linux-x86_64.tar.gz` |
| — | `SHA256SUMS` (empreintes des trois archives) |

### Installation

**macOS** — dézipper, glisser `Encrypt-decryptR.app` dans `/Applications`. Minimum macOS 11.
Au premier lancement, macOS affiche « développeur non identifié » (application signée ad-hoc, pas
notarisée) : clic droit sur l'application → **Ouvrir** → confirmer, ou
`xattr -d com.apple.quarantine /Applications/Encrypt-decryptR.app`.

**Windows** — dézipper, lancer `encrypt-decryptR.exe`. SmartScreen affiche « Windows a protégé votre
PC » : **Informations complémentaires** → **Exécuter quand même** (exécutable non signé).

**Linux** — `tar -xzf encrypt-decryptR-<version>-linux-x86_64.tar.gz` puis `./encrypt-decryptR`. Requiert glibc
2.35 ou plus, et un serveur X11 ou Wayland.

### Vérifier le téléchargement

```bash
sha256sum -c SHA256SUMS        # Linux
shasum -a 256 -c SHA256SUMS    # macOS
certutil -hashfile <archive> SHA256   # Windows
```

### Compatibilité

AES-128/192/256, Blowfish, DES, DESede et RC2 ; modes CBC, CFB, ECB, OFB et GCM (AES uniquement ;
nonce aléatoire obligatoire et authentification). Sans l'option Random IV, l'IV est dérivé de la clé
(premiers octets, complétés par des zéros si besoin) comme le fait Mule ; avec `--use-random-iv`, il est
aléatoire et préfixé. Les valeurs produites sont déchiffrables par Mule et inversement. Détail du
comportement et limites connues : `documentation/02-specifications-iteration-1.md`,
`documentation/04-moteur-jar.md` et les spécifications d'itération (`specs/`) du dépôt.

Les trois binaires sont compilés par GitHub Actions sur des runners natifs, à partir du code source
poussé sur ce dépôt.
