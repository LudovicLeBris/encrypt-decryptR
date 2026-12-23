# Tâches — Algorithmes et modes supplémentaires

Conception validée le 2026-12-23 (`design.md`). Une tâche est terminée quand ses critères d'acceptation
(CA) sont vérifiés par les tests ou la recette indiquée.

## T1 — Dépendances et énumérations

- [x] `Cargo.toml` : `blowfish 0.9`, `des 0.8`, `rc2 0.8`, `aes-gcm 0.10` ; retrait de `cbc` (remplacé par
  l'implémentation générique) ; `Cargo.lock` à jour.
- [x] `crypto.rs` : `Algorithm::{Aes, Blowfish, Des, Desede, Rc2}` (`ALL`, `name`, `key_length_ok`),
  `CipherMode::{Cbc, Cfb, Ecb, Ofb, Gcm}` (`name`, `allowed_for`), `effective_random_iv`.
- CA couverts : CA-1.1, CA-1.4, CA-2.1, CA-2.2, CA-3.6.

## T2 — Moteur interne : modes, erreurs, vecteurs

- [x] Implémentation générique des modes CBC/ECB/CFB/OFB sur `BlockEncrypt`/`BlockDecrypt` (padding
  PKCS#7, CFB à retour par blocs pleins, IV `copyOf(key, bloc)`, IV aléatoire préfixé) et GCM via
  `aes-gcm` (nonce 12, tag 16, `AuthenticationFailed`).
- [x] `CryptoError` : `InvalidKeyLength { algorithm, got }`, `TooShortForIv { got }`,
  `GcmRequiresRandomIv`, `AuthenticationFailed`, `UnsupportedMode { algorithm, mode }` ; clés i18n par
  algorithme pour la longueur.
- [x] Vecteurs JAR générés et embarqués (40 vecteurs sans Random IV, 6 avec Random IV, 3 GCM) ; bornes de
  clés confirmées contre le JAR ; aller-retour sur les 21 combinaisons.
- CA couverts : CA-1.2, CA-1.3, CA-3.1, CA-3.4, CA-3.5, CA-5.1, CA-5.2, CA-6.1, CA-6.3.

## T3 — Moteur JAR et façade

- [x] `jar.rs` : `algorithm_name`/`mode_name` déléguent à `Algorithm::name`/`CipherMode::name`.
- [x] `engine.rs` : `normalized_request` applique `effective_random_iv` avant les deux moteurs.
- CA couverts : CA-2.4, CA-2.5, CA-3.6.

## T4 — Interface

- [x] `cipher_section` : listes `Algorithm::ALL` et modes filtrés par `allowed_for` ; bascule sur CBC si
  le mode devient invalide ; case Random IV grisée (cochée en GCM, décochée en ECB) sans toucher au
  réglage mémorisé ; hints par algorithme ; avertissement algorithmes obsolètes.
- [x] `appearance.rs` : `key_status(key, algorithm)`.
- [x] Clés i18n ajoutées dans les deux fichiers (`error.crypto.invalid_key_length.*`,
  `error.crypto.unsupported_mode`, `error.crypto.gcm_*`, `cipher.key_hint.*`, `cipher.legacy_warning`),
  parité et couverture testées.
- CA couverts : CA-1.1, CA-2.1–CA-2.3, CA-3.2, CA-3.3, CA-4.1–CA-4.5, CA-7.4.

## T5 — Tests d'intégration, qualité, recette

- [x] `integration_tests.rs` : matrice des 21 combinaisons contre le JAR réel (parité octet pour octet,
  croisement GCM), bornes de clés confrontées au JAR.
- [x] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (75 tests unitaires),
  `cargo check --locked`.
- [x] Recette JAR réelle (JRE 17 + `secure-properties-tool.jar`) : 8 tests d'intégration verts.
- [x] Recette visuelle de Ludovic sur Windows et Linux (deux langues, 21 combinaisons).
- CA couverts : CA-5.3, CA-5.4, CA-7.1–CA-7.3, CA-7.5.

## Écarts constatés (spec mise à jour le 2026-12-23)

- CA-4.4 de `requirements.md` (erreur si clé plus courte qu'un bloc avec IV dérivé) était contredit par le
  JAR réel : il accepte ces clés en complétant l'IV par des zéros (RC2 5–7 octets en CBC vérifié par
  vecteur). Le code suit le JAR ; **CA-4.4 corrigé dans `requirements.md`**.
- Blowfish 1–3 octets : accepté par le JAR, refusé par le moteur interne (limite de la bibliothèque
  RustCrypto `blowfish`, minimum 4 octets) ; le mode JAR reste disponible pour ces clés. Mention ajoutée
  dans `requirements.md` (US-4).
