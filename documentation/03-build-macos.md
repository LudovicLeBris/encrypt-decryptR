# 03 — Build macOS

> Le code source vit sur `code.app.llb-pro.net/Ludovic/encrypt-decryptR`. Le binaire macOS est produit
> par **GitHub Actions**, sur un dépôt miroir public, parce que Forgejo ne fournit aucune machine — ses
> runners sont auto-hébergés et il n'existe pas de runner macOS hébergé.

## Pourquoi passer par GitHub

`Forgejo does not run the jobs, it relies on the Forgejo Runner` (doc admin). Un runner macOS est
possible techniquement (binaire compilé depuis les sources, `brew install forgejo-runner`), mais il faut
un Mac allumé en permanence. Pour un binaire compilé quelques fois par an, GitHub est gratuit :

- runners standard **gratuits et illimités sur dépôt public** (doc de facturation GitHub) ;
- `macos-latest` = 3 vCPU (M1, arm64), `macos-15-intel` = 4 vCPU Intel — les deux architectures sont
  donc compilées **nativement**, sans compilation croisée ;
- aucun crédit consommé, aucune carte bancaire requise.

## Chaîne de production

```
Forgejo (source de vérité)
   └── push mirror ──> github.com/LudovicLeBris/encrypt-decryptR (public)
                          └── .github/workflows/build-macos.yml
                                ├── job build   : aarch64 sur macos-latest + x86_64 sur macos-15-intel
                                └── job bundle  : lipo → Encrypt-decryptR.app → ad-hoc sign → zip
```

Points importants :

- `.github/workflows/` est **inerte sur Forgejo**, qui ne lit que `.forgejo/workflows/`. Le fichier est
  donc transporté par le miroir sans effet de bord côté forge.
- Le workflow se déclenche sur **tout push** (donc aussi sur une branche, ce qui permet de valider un
  changement avant merge) et manuellement (`workflow_dispatch`).
- Sur un tag `v*`, le zip et son empreinte SHA-256 sont attachés à une **release GitHub**.
- Les artefacts restent 14 jours (binaires intermédiaires) et 30 jours (`.app` universel).
- Actions utilisées : uniquement des actions GitHub officielles (`checkout`, `cache`, `upload-artifact`,
  `download-artifact`), pas d'action tierce dans un dépôt public.

## Récupérer un binaire

1. Onglet **Actions** du dépôt GitHub → dernier run `build-macos` réussi.
2. Télécharger l'artefact `encrypt-decryptR-macos-universal` (contient le zip et `sha256.txt`).
3. Décompresser, glisser `Encrypt-decryptR.app` dans `/Applications` (ou `~/Applications`).

## Publier une version

```bash
git tag v0.1.0
git push origin v0.1.0    # le miroir propage le tag, GitHub crée la release
```

## Gatekeeper : le point qui surprend

Le `.app` est signé **ad-hoc** (`codesign --sign -`), ce qui suffit à le faire démarrer sur Apple
Silicon, mais ce n'est **pas** une signature Developer ID et il n'est **pas notarisé**. Conséquence : au
premier lancement après téléchargement, macOS bloque l'application (« développeur non identifié »).

Trois façons de passer, de la plus propre à la plus expéditive :

- clic droit sur l'application → **Ouvrir** → confirmer (une seule fois) ;
- Réglages Système → Confidentialité et sécurité → **Ouvrir quand même** ;
- en ligne de commande : `xattr -d com.apple.quarantine /Applications/Encrypt-decryptR.app`.

Supprimer cet avertissement pour de bon demande un compte Apple Developer (99 $/an), un certificat
Developer ID et une étape de notarisation (`notarytool`). Hors périmètre à ce stade.

## Limites connues

| Réf. | Limite | Conséquence |
|---|---|---|
| M-1 | Signature ad-hoc, pas de notarisation | Avertissement Gatekeeper au premier lancement (§ ci-dessus). |
| M-2 | Pas d'icône | Le `.app` affiche l'icône générique ; `Info.plist` n'a pas de `CFBundleIconFile`. |
| M-3 | `LSMinimumSystemVersion` = 11.0 | Fixé à la main ; non testé sur du matériel réel en deçà de macOS 26. |
| M-4 | Aucune exécution de l'application en CI | Le job vérifie l'architecture (`lipo -archs`) et la signature (`codesign --verify`), il ne lance pas la GUI : un runner n'a pas d'affichage utilisable. Un binaire qui compile n'est pas un binaire qui s'ouvre. |
| M-5 | Public dépend de GitHub | Si le miroir casse ou si le dépôt GitHub est supprimé, plus de build macOS. Le code reste sur Forgejo, seule la CI disparaît. |
| M-6 | Le dépôt GitHub est public | Code, historique, doc et PR visibles et indexables. Décision assumée pour obtenir les runners gratuits. |

## Vérifications

**Premier run réel — 2026-12-12, run [#48984828066](https://github.com/LudovicLeBris/encrypt-decryptR/actions/runs/48984828066)**, déclenché par le push de `ci/build-macos`, durée totale 5 min 06 s :

- `build (x86_64)` : succès ; `build (aarch64)` : succès ; `bundle universel (.app)` : succès (9 étapes, l'étape release `skipped`, aucun tag).
- L'étape **Contrôles** est passée : `lipo -archs` renvoie bien `x86_64` **et** `arm64`, et `codesign --verify --strict` accepte la signature ad-hoc.
- Artefacts produits :

| Artefact | Taille | Contenu |
|---|---|---|
| `bin-x86_64` | 2 220 Ko | binaire Intel seul |
| `bin-aarch64` | 2 196 Ko | binaire Apple Silicon seul |
| `encrypt-decryptR-macos-universal` | 4 358 Ko | `Encrypt-decryptR.app` universel zippé + `sha256.txt` |

**Vérifications préalables, faites avant le run** (elles n'ont pas été jetées, elles ont servi à ne pas pousser un YAML cassé) :

- YAML valide, 2 jobs et 8 scripts `run` extraits et contrôlés avec `bash -n` : aucune erreur de syntaxe ;
- script d'assemblage du bundle rejoué localement avec `lipo`, `codesign`, `ditto` et `chmod` simulés :
  arborescence `.app` produite, `Info.plist` relu par `plistlib`, version injectée depuis `Cargo.toml`.

**Ce que ces vérifications ne prouvent pas** : que l'application **démarre** sur un Mac. Aucune étape du
workflow ne lance la GUI — un runner n'a pas d'affichage utilisable. Un binaire qui compile et dont la
signature est valide n'est pas un binaire qui s'ouvre : ce contrôle reste manuel (M-4).

## Incident rencontré : le miroir refusait le workflow

Première synchronisation en échec :

```
refusing to allow a Personal Access Token to create or update workflow
`.github/workflows/build-macos.yml` without `workflow` scope
```

GitHub interdit à un token HTTPS de créer ou modifier un fichier `.github/workflows/` sans la portée
dédiée. Le correctif est **sur le token du miroir**, pas sur le dépôt : portée `workflow` (en plus de
`repo`) pour un PAT classic, ou permission `Workflows: Read and write` (en plus de `Contents`) pour un
fine-grained PAT. Un miroir en SSH avec deploy key en écriture échappe à la restriction. Rien à corriger
dans le workflow : la branche n'était simplement jamais arrivée sur GitHub.

