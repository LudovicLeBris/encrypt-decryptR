# encrypt-decryptR

Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft**, en remplacement du
JAR officiel `secure-properties-tool-j17.jar`.

Rust + [egui/eframe](https://github.com/emilk/egui). Aucune JVM requise, aucun accès réseau.

[![build-macos](https://github.com/LudovicLeBris/encrypt-decryptR/actions/workflows/build-macos.yml/badge.svg?branch=main)](https://github.com/LudovicLeBris/encrypt-decryptR/actions/workflows/build-macos.yml)

## Télécharger

**macOS — binaire universel (Intel + Apple Silicon)**

[`encrypt-decryptR-macos-universal.zip`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/encrypt-decryptR-macos-universal.zip)
— empreinte dans [`sha256.txt`](https://github.com/LudovicLeBris/encrypt-decryptR/releases/latest/download/sha256.txt)

Le zip contient `Encrypt-decryptR.app`, à glisser dans `/Applications`. Minimum macOS 11.

> L'application est signée **ad-hoc**, pas notarisée par Apple. Au premier lancement, macOS affiche
> « développeur non identifié » : clic droit sur l'app → **Ouvrir**, ou
> `xattr -d com.apple.quarantine Encrypt-decryptR.app`. Détails :
> [`documentation/03-build-macos.md`](documentation/03-build-macos.md).

**Windows et Linux** — pas encore publiés. À compiler depuis les sources (voir ci-dessous) ;
`cargo build --release` produit un binaire natif sans dépendance.

Toutes les versions : [releases](https://github.com/LudovicLeBris/encrypt-decryptR/releases).

## Utilisation

1. Choisir **Encrypt** ou **Decrypt**.
2. Saisir la clé : 16, 24 ou 32 octets. C'est une clé, pas un mot de passe — aucune dérivation, aucun KDF.
3. Coller la valeur ; au déchiffrement, la syntaxe Mule `![...]` est acceptée telle quelle.
4. Cocher **Random IV** si les valeurs du projet ont été chiffrées avec `--use-random-iv`.

Les valeurs produites sont compatibles octet pour octet avec celles de Mule : la même clé et le même
texte donnent la même sortie, et Mule déchiffre ce que produit l'outil.

## Compiler

```bash
cargo run              # lancement en développement
cargo build --release  # binaire dans target/release/
cargo clippy -- -D warnings
```

## Documentation

| Document | Contenu |
|---|---|
| [`documentation/01-objectif.md`](documentation/01-objectif.md) | Contexte, problème, objectif, périmètre |
| [`documentation/02-specifications-iteration-1.md`](documentation/02-specifications-iteration-1.md) | Spécification de l'itération 1 telle que livrée : récits utilisateur, critères d'acceptation, algorithme, vecteurs de référence, limites |
| [`documentation/03-build-macos.md`](documentation/03-build-macos.md) | Build macOS via GitHub Actions : miroir, workflow, Gatekeeper, limites |

## État

Itération 1 livrée : AES (128/192/256) en mode CBC, IV dérivé de la clé (comportement MuleSoft par défaut)
ou IV aléatoire, format `![...]` optionnel. **Aucun test automatisé** dans le dépôt — les vecteurs de
référence de la spec sont le jeu de régression à reprendre.

macOS est produit par GitHub Actions sur ce miroir public (runners macOS gratuits). Le développement se
fait sur une forge Forgejo auto-hébergée ; ce dépôt en est le miroir de publication.
