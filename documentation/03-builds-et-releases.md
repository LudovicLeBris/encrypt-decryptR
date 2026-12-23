# 03 — Builds et releases (macOS, Windows, Linux)

> Le code source vit sur `code.app.llb-pro.net/Ludovic/encrypt-decryptR`. Les binaires des trois
> plateformes sont produits par **GitHub Actions**, sur un dépôt miroir public, parce que Forgejo ne
> fournit aucune machine — ses runners sont auto-hébergés, et il n'existe pas de runner macOS hébergé.

## Pourquoi passer par GitHub

`Forgejo does not run the jobs, it relies on the Forgejo Runner` (doc admin). Un runner macOS est
possible techniquement (binaire compilé depuis les sources, `brew install forgejo-runner`), mais il faut
un Mac allumé en permanence. Pour un binaire compilé quelques fois par an, GitHub est gratuit :

- runners standard **gratuits et illimités sur dépôt public** (doc de facturation GitHub) — les trois
  systèmes, macOS compris ;
- `macos-latest` = 3 vCPU (M1, arm64), `macos-15-intel` = 4 vCPU Intel : les deux architectures macOS
  sont compilées **nativement**, sans compilation croisée ;
- aucun crédit consommé, aucune carte bancaire requise.

## Chaîne de production

```
Forgejo (source de vérité)
   └── push mirror ──> github.com/LudovicLeBris/encrypt-decryptR (public)
                          └── .github/workflows/build.yml
                                ├── test    : ubuntu-22.04 → cargo test (aucun livrable sans tests verts)
                                ├── build   : aarch64 (macos-latest) + x86_64 (macos-15-intel)
                                ├── bundle  : lipo → Encrypt-decryptR.app universel → signature ad-hoc → zip
                                ├── linux   : ubuntu-22.04 → tar.gz
                                ├── windows : windows-latest → zip
                                └── release : SHA256SUMS + release GitHub (tags v*)
```

Le job `test` précède les trois compilations (`needs: test`) : un test rouge arrête la chaîne avant
qu'aucun binaire ne soit produit. Les runners n'ont ni JVM ni JAR MuleSoft, donc les tests d'intégration du
mode JAR s'annoncent `SKIP` (voir `src/integration_tests.rs`) ; les tests unitaires, eux, s'exécutent
toujours. La recette croisée contre le JAR réel reste une commande locale documentée dans
`04-moteur-jar.md`.

Le workflow s'appelle **`build`** (`build.yml`). Il a remplacé `build-macos.yml` le 2026-12-12, quand
Windows et Linux ont été ajoutés.

Points importants :

- `.github/workflows/` est **inerte sur Forgejo**, qui ne lit que `.forgejo/workflows/`. Le fichier est
  donc transporté par le miroir sans effet de bord côté forge.
- Déclenchement sur **tout push** — donc aussi sur une branche, ce qui valide un changement avant merge —
  et manuellement (`workflow_dispatch`).
- Sur un tag `v*`, les trois archives et un fichier `SHA256SUMS` sont attachés à une **release GitHub**.
- Un tag de préversion (`v0.1.0-rc1`) produit une *prerelease* : il n'écrase pas le lien « latest ».
- Sur `main`, les runs ne s'annulent pas entre eux (`cancel-in-progress` désactivé) : deux pushes
  rapprochés ne doivent pas laisser le badge de la vitrine en échec.
- Actions utilisées : uniquement des actions GitHub officielles (`checkout`, `cache`, `upload-artifact`,
  `download-artifact`), aucune action tierce dans un dépôt public.

## Assets publiés

| Plateforme | Fichier | Contenu |
|---|---|---|
| macOS | `encrypt-decryptR-<version>-macos-universal.zip` | `Encrypt-decryptR.app`, universel Intel + Apple Silicon |
| Linux | `encrypt-decryptR-<version>-linux-x86_64.tar.gz` | binaire + `README.md` |
| Windows | `encrypt-decryptR-<version>-windows-x86_64.zip` | `encrypt-decryptR.exe` + `README.md` |
| toutes | `SHA256SUMS` | empreintes des trois archives |

La version est lue depuis `Cargo.toml` par chaque job d'empaquetage ; le job `release` refuse de publier si
le tag ne correspond pas à cette version. Les liens « download » stables de GitHub n'étant plus utilisables
(nom variable), le README renvoie à la page des releases au lieu d'URL directes.

## Compatibilité des binaires

- **macOS** : minimum 11.0 (`LSMinimumSystemVersion`), signature ad-hoc, universel Intel + ARM.
- **Linux** : `ldd` ne réclame que `libc`, `libm` et `libgcc_s` — X11, Wayland et OpenGL sont chargés à
  l'exécution par `dlopen`, donc aucun paquet `-dev` n'est requis sur la machine cible. Compilé sur
  **ubuntu-22.04** (glibc 2.35) et non sur le dernier Ubuntu : un binaire compilé sur Debian 13 exige
  `GLIBC_2.39` et refuse de démarrer sur les distributions un peu en retard.
- **Windows** : MSVC, x64. `src/main.rs` porte
  `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` : hors build de debug, aucune
  console noire n'apparaît derrière la fenêtre.

## Récupérer un binaire

1. Onglet **Releases** du dépôt GitHub — accessible **sans compte**, contrairement aux artefacts de run
   qui exigent une authentification.
2. Télécharger l'archive de sa plateforme, vérifier son empreinte avec `SHA256SUMS`.

## Publier une version

1. **Bumper la version dans `Cargo.toml`** (et `Cargo.lock` suit) puis committer : c'est elle qui
   alimente `CFBundleShortVersionString` et la version embarquée dans les archives.
2. Poser le tag sur le commit mergé de `main` :

```bash
git tag -a v0.1.3 -m "..."   # sur un commit de main
git push origin v0.1.3       # le miroir propage le tag, GitHub crée la release
```

Un tag posé sur un `Cargo.toml` non bumpé produit un binaire qui s'annonce avec l'ancienne version :
incohérence invisible dans l'interface, visible dans les propriétés du fichier.

Le corps de la release vient de `.github/release-notes.md` (versionné) : un visiteur n'a pas à ouvrir
`documentation/` pour savoir installer l'outil.

## Gatekeeper et SmartScreen

Le `.app` est signé **ad-hoc** (`codesign --sign -`), ce qui suffit à le faire démarrer sur Apple
Silicon, mais ce n'est **pas** une signature Developer ID et il n'est **pas notarisé**. Au premier
lancement après téléchargement, macOS bloque l'application (« développeur non identifié ») :

- clic droit sur l'application → **Ouvrir** → confirmer (une seule fois) ;
- Réglages Système → Confidentialité et sécurité → **Ouvrir quand même** ;
- en ligne de commande : `xattr -d com.apple.quarantine /Applications/Encrypt-decryptR.app`.

Supprimer cet avertissement définitivement demande un compte Apple Developer (99 $/an), un certificat
Developer ID et une notarisation (`notarytool`) : hors périmètre. Le `.exe` Windows n'est pas signé non
plus, SmartScreen affichera « Windows a protégé votre PC » au premier lancement.

## Limites connues

| Réf. | Limite | Conséquence |
|---|---|---|
| B-1 | Signature ad-hoc (macOS), aucune signature Authenticode (Windows) | Avertissements Gatekeeper et SmartScreen au premier lancement. |
| B-2 | Icône partielle | La fenêtre et la barre des tâches ont désormais l'icône embarquée, mais le bundle macOS n'a pas de `CFBundleIconFile` et l'exécutable Windows n'a pas de ressource d'icône : l'icône du Finder/Explorateur et du Dock reste générique. |
| B-3 | Aucune exécution des binaires en CI | Les jobs vérifient architecture, signature et dépendances (`lipo -archs`, `codesign --verify`, `ldd`), ils ne lancent pas la GUI — un runner n'a pas d'affichage utilisable. Un binaire qui compile n'est pas un binaire qui s'ouvre. |
| B-4 | Pas d'AppImage ni de `.deb` | Archive tar.gz uniquement ; le fichier `packaging/encrypt-decryptR.desktop` est fourni dans le dépôt mais aucune archive ne l'installe dans le menu applicatif. |
| B-5 | Public dépend de GitHub | Si le miroir ou le dépôt GitHub disparaît, plus de build. Le code reste sur Forgejo. |
| B-6 | Le dépôt GitHub est public | Code, historique, doc et PR visibles et indexables. Décision assumée pour obtenir les runners gratuits. |
| B-7 | Windows et Linux non testés à l'exécution | Aucun binaire Windows ou Linux n'a encore été lancé en conditions réelles. |
| B-8 | Compilation Windows : `link.exe` de Git pour Windows | Git pour Windows place un `link.exe` coreutils dans `usr\bin` ; s'il précède celui de MSVC dans le `PATH`, l'édition de liens échoue (`link: extra operand`). Compiler depuis un x64 Native Tools Command Prompt for VS. Limite d'environnement, pas du projet. |

## Vérifications

**Runs réels (2026-12-12)** :

- `build-macos.yml`, run `48984828066` sur `60de4f9` : 3 jobs sur 3 en succès, 5 min 06 s. Artefacts
  `bin-x86_64` (2 220 Ko), `bin-aarch64` (2 196 Ko), `encrypt-decryptR-macos-universal` (4 358 Ko) ;
- l'étape *Contrôles* prouve `lipo -archs` = `x86_64 arm64` et l'acceptation par `codesign --verify` ;
- après correction du `concurrency`, badge `passing` sur la branche.

**Vérifications locales des ajouts Windows / Linux** :

- `cargo build --release --locked` : succès en 7 min 57 s, ce qui prouve aussi que l'attribut
  `windows_subsystem` ne casse pas la compilation sous Linux ;
- `ldd` sur le binaire Linux : `libc`, `libm`, `libgcc_s` seulement — aucune dépendance X11/GL au lien ;
- `objdump -T` : le binaire local exige `GLIBC_2.39` (Debian 13), d'où le choix d'`ubuntu-22.04` en CI ;
- YAML parsé, les 12 scripts `run` non-PowerShell extraits et contrôlés avec `bash -n` ; `runs-on` ne
  contient que des littéraux ou `matrix` — GitHub y interdit `env` ;
- script d'assemblage du bundle macOS rejoué localement avec `lipo`/`codesign`/`ditto` simulés :
  `Info.plist` relu par `plistlib`, version injectée depuis `Cargo.toml`.

**Non vérifié** : l'exécution des binaires Windows et Linux, et le job PowerShell de packaging — aucun
PowerShell sur cette machine pour le contrôler syntaxiquement.

## Incident rencontré : le miroir refusait le workflow

Première synchronisation en échec :

```
refusing to allow a Personal Access Token to create or update workflow
.github/workflows/build-macos.yml without workflow scope
```

GitHub interdit à un token HTTPS de créer ou modifier un fichier `.github/workflows/` sans la portée
dédiée. Le correctif est **sur le token du miroir**, pas sur le dépôt : portée `workflow` (en plus de
`repo`) pour un PAT classic, ou permission `Workflows: Read and write` (en plus de `Contents`) pour un
fine-grained PAT. Un miroir en SSH avec deploy key en écriture échappe à la restriction. Rien à corriger
dans le workflow : la branche n'était simplement jamais arrivée sur GitHub.
