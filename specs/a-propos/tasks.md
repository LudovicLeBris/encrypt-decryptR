# Tâches — Fenêtre « À propos » et vérification de version

Conception validée le 2026-12-23 (`design.md`). Une tâche est terminée quand ses critères d'acceptation
(CA) sont vérifiés par les tests ou la recette indiquée.

## T1 — Module `update.rs`

- [x] `Version` (parse `v?X.Y.Z[-suffixe][+build]`, comparaison numérique, sans suffixe > avec suffixe,
  `Display`), `ReleaseInfo`, `UpdateOutcome`, `UpdateError` (`Localizable`, clé dédiée pour `403`).
- [x] `parse_release` (fixtures), `classify_response` (pur), `check_for_update` (agent `ureq` 3, timeout
  global 8 s, User-Agent et Accept, corps limité à 256 Kio, sans authentification).
- [x] Tests unitaires versions, verdicts, erreurs ; test `#[ignore]` d'appel réel à l'API GitHub.
- CA couverts : CA-2.2, CA-2.3, CA-2.4, CA-3.1, CA-3.3, CA-4.1, CA-4.2, CA-4.3.

## T2 — Module `about.rs`

- [x] Fenêtre modale centrée (`about.title`), nom, version compilée, licence MIT, lien dépôt cliquable,
  bouton vérifier / « Vérification… », rendu des trois verdicts, erreur de lien, pied « Fermer ».
- [x] Aucu état réseau ; retourne `AboutAction::CheckUpdates` / `AboutAction::OpenUrl`.
- [x] Tests de rendu des trois états et des deux langues sans fenêtre.
- CA couverts : CA-1.1, CA-1.2, CA-1.3, CA-1.4, CA-2.3.

## T3 — Intégration dans `MuleApp`

- [x] Bouton `ⓘ` (infobulle `about.tooltip`) dans la barre supérieure ; ouverture en état neutre.
- [x] `UpdateJob` + `poll_jobs` (thread détaché, repaint), `UpdateUiState`, action `CheckUpdates`
  (démarre le fil), `OpenUrl` (`webbrowser::open`, échec → `error.about.open_link`).
- [x] Fermeture (bouton, croix, Échap) → `close_about` remet tout à zéro ; résultat tardif ignoré.
- [x] Rien dans `Config` ; aucune requête au démarrage.
- CA couverts : CA-2.1, CA-2.5, CA-2.6, CA-5.4, CA-6.

## T4 — i18n, documentation, dépendances

- [x] 20 clés ajoutées dans `fr.json` et `en.json` (128 clés au total) ; `UpdateError` ajouté à la
  couverture des clés d'erreur ; test dédié des clés `about.*`.
- [x] `ureq` 3 (rustls) et `webbrowser` 1 ajoutés ; section « Dépendances » du README complétée.
- CA couverts : CA-5.1, CA-5.2.

## T5 — Qualité et vérification

- [x] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo check --locked`.
- [x] `cargo test` : 86 tests verts (1 ignoré : appel réseau réel).
- [x] Appel réel à l'API GitHub vérifié manuellement (`verification_reelle_api_github`) : verdict
  `UpToDate(0.3.1)` face à la release courante v0.3.1.
- [ ] Recette visuelle de Ludovic sur Windows et Linux (fenêtre À propos, FR/EN, vérification en ligne et
  hors ligne, lien navigateur).
- CA couverts : CA-5.3, CA-7.

## Hors périmètre (rappel)

Téléchargement et installation automatique (palier 3), vérification au démarrage, pré-releases, cache
persistant, bump de version.
