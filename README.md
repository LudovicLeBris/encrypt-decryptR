# encrypt-decryptR

Outil graphique de chiffrement / déchiffrement des **secure properties MuleSoft**, en remplacement du
JAR officiel `secure-properties-tool-j17.jar`.

Rust + [egui/eframe](https://github.com/emilk/egui). Aucune JVM requise.

## Documentation

| Document | Contenu |
|---|---|
| [`documentation/01-objectif.md`](documentation/01-objectif.md) | Contexte, problème, objectif, périmètre |
| [`documentation/02-specifications-iteration-1.md`](documentation/02-specifications-iteration-1.md) | Spécification de l'itération 1 telle que livrée : récits utilisateur, critères d'acceptation, algorithme, limite connues |

## Démarrage

```bash
cargo run              # lancement en développement
cargo build --release  # binaire dans target/release/
cargo clippy -- -D warnings
```

## État

Itération 1 livrée : AES (128/192/256) en mode CBC, IV dérivé de la clé (comportement MuleSoft par défaut)
ou IV aléatoire, format `![...]` optionnel. Aucun test automatisé dans le dépôt.

Builds produits : Windows et Linux. macOS non réalisé (aucune machine disponible) — voir les limites.
