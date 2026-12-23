# Tâches — Langue de l'interface (FR/EN)

Conception validée le 2026-12-23 (`design.md`). Une tâche est terminée quand ses critères d'acceptation
(CA) de `requirements.md` sont vérifiés par les tests ou la recette indiquée.

## T1 — Module `i18n` et fichiers de langue

- Créer `i18n/fr.json` et `i18n/en.json` (JSON plats, clés pointées, valeurs non vides).
- Créer `src/i18n.rs` : `Language` (Fr par défaut, `ALL`, `code`, `native_label`), désérialiseur tolérant
  `deserialize_language`, dictionnaires `OnceLock` sur `include_str!`, `Translator` (`new`, `set_language`,
  `language`, `t`, `t_args`, `error`), trait `Localizable`.
- Tests : parité des clés, valeurs non vides, repli EN→FR→clé, substitution `{param}`, paramètre inconnu.
- CA couverts : CA-2.3 (volet langue), CA-3.1, CA-3.2, CA-3.3 (structure), CA-4.1, CA-4.2, CA-4.3, CA-4.4.

## T2 — Erreurs typées des modules de calcul

- `crypto.rs` : `CryptoError` + `Localizable`, `process` et internes en `Result<String, CryptoError>`.
- `jar.rs` : `impl Localizable for JarError`, suppression de `message()` / `user_message()` ; `detail()`
  inchangé ; tests adaptés (variante + détail).
- `engine.rs` : `EngineError` + `Localizable` + `From`, `process`/`verify` en `Result<String, EngineError>`.
- `integration_tests.rs` : assertions sur variantes et `detail()`, plus sur des textes.
- CA couverts : CA-3.4 (erreurs typées), CA-3.5.

## T3 — Configuration v3

- `CONFIG_VERSION = 3`, champ `language` avec `#[serde(default, deserialize_with = ...)]`.
- `ConfigError` + `Localizable` ; `load`, `load_from`, `save`, `save_to` migrés ; suppression de
  `AppTheme::label()`.
- Tests : v2 sans langue → Fr ; aller-retour v3 ; langue inconnue → Fr sans perte ; versions 1/2/3
  acceptées ; `language` écrit dans le fichier.
- CA couverts : CA-1.2, CA-2.1, CA-2.2, CA-2.3, CA-2.4.

## T4 — Interface bilingue

- `main.rs` : `mod i18n`, `Translator`, sélecteur dans la barre supérieure, `UiError`, tous les textes
  passés par `t`/`t_args`, sélecteur de fichier reconstruit au changement de langue.
- `appearance.rs` : `key_label(status, translator)`.
- Tests : affichage sans panique dans les deux langues, bascule écrit `"language":"en"` et rafraîchit,
  tabulation inchangée, tests existants verts.
- CA couverts : CA-1.1, CA-1.3, CA-1.4, CA-1.5, CA-3.6, CA-5.1, CA-5.2.

## T5 — Qualité et recette

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Recette : recherche de littéraux français résiduels dans `src/`, captures aux deux langues en taille
  minimale, bascule pendant une erreur affichée, redémarrage.
