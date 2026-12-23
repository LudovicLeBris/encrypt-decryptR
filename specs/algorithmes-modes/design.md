# Conception — Algorithmes et modes supplémentaires

> Conception **soumise à validation**, rédigée le 2026-12-23, après merge de l'itération langue
> (`main` = `5630887`). Décisions actées : pas de persistance algo/mode, ordre des listes = celui des
> énumérations du JAR, libellés en clés i18n dès le départ, bornes de clés figées par la recette JAR.

## 1. Périmètre technique

- 5 algorithmes symétriques : `AES`, `Blowfish`, `DES`, `DESede`, `RC2`.
- 5 modes : `CBC`, `CFB`, `ECB`, `OFB`, `GCM` (ce dernier uniquement avec `AES`).
- 21 combinaisons valides : AES × 5 modes ; les 4 autres × 4 modes.
- Rien dans `config.json`, rien de persisté pour algorithme/mode (démarrage sur `AES` + `CBC`).

## 2. Dépendances (`Cargo.toml`)

Ajout de crates RustCrypto de l'écosystème `cipher 0.4`, déjà présent via `aes 0.8`/`cbc 0.1` :

| Crate | Version | Usage |
|---|---|---|
| `blowfish` | 0.9 | `Blowfish` (bloc 8 octets, clé 4–56) |
| `des` | 0.8 | `Des` (8 octets) et `Tdes` = DESede (24 octets) |
| `rc2` | 0.8 | `Rc2` (bloc 8 octets, clé 5–128) |
| `aes-gcm` | 0.10 | `AES/GCM/NoPadding` (nonce 12, tag 16) |

Pas de crate de mode pour `ECB`, `CFB`, `OFB` : ils sont écrits à la main sur le trait
`cipher::BlockEncrypt`/`BlockDecrypt` (§ 3.3) — une trentaine de lignes au total, ce qui garantit le
remplissage PKCS#5 et le retour par blocs **exactement** comme `javax.crypto` avec
`<ALGO>/<MODE>/PKCS5Padding` (cf. § 3.2). `Cargo.lock` est mis à jour et commité ; la CI compile en
`--locked`.

## 3. Moteur interne (`src/crypto.rs`)

### 3.1 Énumérations

```rust
pub enum Algorithm { Aes, Blowfish, Des, Desede, Rc2 }
pub enum CipherMode { Cbc, Cfb, Ecb, Ofb, Gcm }
```

- `Algorithm::ALL: [Algorithm; 5]` et `CipherMode::ALL: [CipherMode; 5]` (ordre du JAR).
- `Algorithm::name() -> "AES" | "Blowfish" | "DES" | "DESede" | "RC2"` et
  `CipherMode::name() -> "CBC" | "CFB" | "ECB" | "OFB" | "GCM"` : source unique pour l'affichage
  (remplace `format!("{:?}").to_uppercase()` dans `main.rs`) et pour `jar::algorithm_name` /
  `jar::mode_name` (qui deviennent de simples délégations, noms Java inchangés).
- `CipherMode::ALLOWED_FOR: fn allowed_modes(algorithm) -> &'static [CipherMode]` :
  `Aes` → les 5 ; autres → `CBC, CFB, ECB, OFB`.
- `Algorithm` : taille de bloc (`16` pour AES, `8` pour les autres), tailles de clé acceptées
  (tableau ci-dessous, figé par la recette JAR — le tableau de `requirements.md` US-4 est la référence ;
  toute correction issue des vecteurs met à jour cette méthode **et** le REQUIREMENTS) :

```rust
fn key_length_ok(self, len: usize) -> bool {
    match self {
        Self::Aes => matches!(len, 16 | 24 | 32),
        Self::Blowfish => (4..=56).contains(&len),
        Self::Des => len == 8,
        Self::Desede => len == 24,
        Self::Rc2 => (5..=128).contains(&len),
    }
}
```

- `pub fn effective_random_iv(algorithm, mode, requested: bool) -> bool` — **règle unique** partagée
  interface / moteur interne / moteur JAR :
  - `Gcm` → toujours `true` (le nonce est toujours aléatoire et préfixé) ;
  - `Ecb` → toujours `false` (aucun IV) ;
  - sinon → `requested`.
  `engine::process` applique cette règle au `Request` avant de dispatcher : l'interface n'a pas à
  « corriger » l'option, et un appel programmatique avec `ECB` + `use_random_iv = true` se comporte comme
  Mule (IV ignoré).

### 3.2 Erreurs (`CryptoError`, étendue)

| Variante | Clé i18n | Paramètres |
|---|---|---|
| `EmptyKey`, `EmptyInput`, `InvalidBase64`, `DecryptFailed`, `InvalidUtf8` | inchangées | — |
| `InvalidKeyLength { algorithm, got }` | `error.crypto.invalid_key_length.aes` / `.blowfish` / `.des` / `.desede` / `.rc2` | `{got}` (l'attendu est dans le texte de la clé : « Attendu : 16, 24 ou 32. », « 4 à 56 », « 8 », « 24 », « 5 à 128 ») |
| `TooShortForIv { got }` (généralisée à la taille d'IV/nonce de l'algorithme) | `error.crypto.too_short_for_iv` | `{got}` |
| `GcmRequiresRandomIv` | `error.crypto.gcm_requires_random_iv` | — |
| `AuthenticationFailed` | `error.crypto.gcm_auth_failed` | — |
| `UnsupportedMode { algorithm, mode }` (GCM hors AES, appel direct) | `error.crypto.unsupported_mode` | `{algo}`, `{mode}` |

**Écart constaté sur le JAR réel (recette) et tranché par les vecteurs :**
- l'IV dérivé de la clé est `Arrays.copyOf(key, blockSize)` : premiers octets de la clé, **complétés par des
  zéros** si la clé est plus courte qu'un bloc. Le JAR accepte donc RC2 5–7 octets en CBC sans erreur — pas de
  variante `KeyTooShortForIv` (CA-4.4 de `requirements.md` est contredit par le JAR : à mettre à jour) ;
- Blowfish : le JAR accepte 1–56 octets (provider interne), la bibliothèque RustCrypto `blowfish` exige
  4–56. Le moteur interne refuse 1–3 octets (`InvalidKeyLength`), le mode JAR les accepte toujours —
  écart documenté, aucune clé réelle n'utilise 1–3 octets.

Choix des clés par algorithme pour `InvalidKeyLength` : évite une double résolution de paramètre
traduit ; chaque texte est complet dans les deux fichiers. Les noms d'algorithmes dans `{algo}` ne sont
jamais traduits.

### 3.3 Implémentation par famille de chiffrement

Fonctions internes génériques sur `C: BlockEncrypt + BlockDecrypt` (bloc `B`) :

- `check_key(algorithm, key, needs_derived_iv)` : longueur valide (`key_length_ok`) et, si un IV dérivé
  est requis, `key.len() >= block_size` (`KeyTooShortForIv`).
- **CBC** : crate `cbc` actuel (déjà un `Encryptor`/`Decryptor` par type de clé AES), étendu à
  `Blowfish`/`Des`/`Tdes`/`Rc2` par un helper générique `cbc_encrypt::<C>` / `cbc_decrypt::<C>` ; même
  remplissage PKCS7 — le crate `cbc` avec `Pkcs7` produit déjà le même résultat que le JAR sur AES.
- **ECB** : remplissage PKCS7 manuel (bloc plein ajouté si la longueur est déjà un multiple), puis
  bloc à bloc ; déchiffrement inverse et validation du remplissage (`DecryptFailed` si invalide).
- **CFB** (retour par blocs pleins, CFB128 pour AES, CFB64 pour les blocs de 8 octets) : remplissage
  PKCS7 d'abord, puis `C_i = P_i ⊕ E(C_{i-1})`, `C_0 = IV` ; déchiffrement
  `P_i = C_i ⊕ E(C_{i-1})`, puis retrait du remplissage. **L'IV ne sert que de graine, jamais de sortie**
  (sauf Random IV où il est préfixé, comme aujourd'hui).
- **OFB** : remplissage PKCS7 d'abord, flux `O_0 = E(IV)`, `O_i = E(O_{i-1})`, XOR bloc à bloc,
  troncature à la longueur remplie ; déchiffrement identique.
- **GCM** : `aes-gcm` (`Aes128Gcm`/`Aes192Gcm`/`Aes256Gcm`), nonce aléatoire 12 octets (OS RNG via
  `rand::RngCore`), tag 16 octets ; sortie `Base64(nonce ‖ chiffré ‖ tag)` ; déchiffrement : longueur
  minimale 28 (`TooShortForIv`), nonce 12 premiers octets, `AuthenticationFailed` sur tag invalide.
  `GcmRequiresRandomIv` si `effective_random_iv` est `false` (filet de sécurité, CA-3.4).
- **IV** : sans Random IV, IV = `key[..block_size]` (AES 16, autres 8) ; avec Random IV, IV/nonce tiré
  aléatoirement, préfixé à la sortie avant Base64 (GCM : nonce 12). `Ecb` n'utilise aucun IV.

Les opérations sur des buffers sont faites en mémoire (l'outil traite des valeurs de propriété, pas des
fichiers) ; pas de streaming.

## 4. Moteur JAR (`src/jar.rs`)

- `algorithm_name`/`mode_name` délèguent à `Algorithm::name()`/`CipherMode::name()` (déjà les noms
  d'énumération Java attendus, sensibles à la casse).
- `--use-random-iv` est passé selon `Request.use_random_iv` **déjà normalisé** par `effective_random_iv`
  (donc `GCM` reçoit toujours l'option, `ECB` jamais). Aucun autre changement : le JAR valide lui-même
  clé et combinaison ; ses objections remontent en `JarError::ToolRejected` (déjà localisé).

## 5. Façade (`src/engine.rs`)

- `Request` inchangé ; `Engine::process` calcule `request.use_random_iv =
  crypto::effective_random_iv(request.algorithm, request.mode, request.use_random_iv)` avant de
  dispatcher (moteur interne comme JAR).
- `EngineError` inchangé (déjà extensible : `Crypto(CryptoError)` et `Jar(JarError)`).

## 6. Indicateur de clé et aide (`src/appearance.rs`)

- `key_status(key: &str, algorithm: Algorithm) -> KeyStatus` : `Empty` si vide, `Valid(len)` si
  `algorithm.key_length_ok(len)`, `Invalid(len)` sinon. `key_label` inchangé (clés `key.*`).
- `main.rs` lui passe `self.algorithm` ; l'indicateur reste informatif, jamais bloquant (CA-4.3).

## 7. Interface (`src/main.rs`)

- **Listes** : l'algorithme et le mode parcourent `Algorithm::ALL` et `CipherMode::ALL` ; les entrées du
  mode sont filtrées par `crypto::allowed_modes(self.algorithm)`.
- **Changement d'algorithme** : si le mode courant n'est pas dans `allowed_modes`, il bascule sur `Cbc` ;
  sinon il est conservé. Rien d'autre ne bouge (clé, texte, options, résultat affiché).
- **Case Random IV** :
  - mode `Gcm` : affichée cochée et désactivée (`ui.add_enabled(false, Checkbox…)`) ;
  - mode `Ecb` : affichée décochée et désactivée ;
  - autres modes : active, liée à `self.use_random_iv`.
  La valeur mémorisée (`self.use_random_iv`, persistée dans `config.json`) n'est **pas** modifiée par le
  changement de mode : revenir à CBC restitue l'état choisi par l'utilisateur. L'état affiché et la valeur
  mémorisée sont séparés (une variable locale `shown` pour la case désactivée).
- **Hints** : `cipher.key_hint.aes` (remplace `cipher.key_hint_aes`), `.blowfish`, `.des`, `.desede`,
  `.rc2` — « 16, 24 ou 32 caractères pour AES », « 8 caractères pour DES », etc. ; sélection par
  `self.algorithm`.
- **Avertissement legacy** : `cipher.legacy_warning` (« DES, DESede, RC2 et Blowfish sont des
  algorithmes obsolètes : l'outil reproduit Mule, il ne les recommande pas. ») affiché en texte atténué
  sous la ligne Options quand l'algorithme n'est pas AES. Non bloquant.

### Nouvelles clés i18n (à ajouter dans `fr.json` et `en.json`)

`error.crypto.invalid_key_length.{aes,blowfish,des,desede,rc2}` (remplace
`error.crypto.invalid_key_length`), `error.crypto.key_too_short_for_iv` (nouveaux paramètres `{algo}`,
`{needed}`), `error.crypto.too_short_for_iv` (texte adapté : « … pour contenir l'IV ({got} octets) »),
`error.crypto.gcm_requires_random_iv`, `error.crypto.gcm_auth_failed`, `cipher.key_hint.{aes,blowfish,des,desede,rc2}`
(supprime `cipher.key_hint_aes`), `cipher.legacy_warning`. Parité et couverture des clés d'erreur
étendues au test i18n existant.

## 8. Fichiers touchés

| Fichier | Nature |
|---|---|
| `Cargo.toml`, `Cargo.lock` | + `blowfish`, `des`, `rc2`, `aes-gcm` |
| `src/crypto.rs` | énumérations, règles de clés/IV, implémentations par mode, erreurs, tests/vecteurs |
| `src/jar.rs` | délégation des noms, tests |
| `src/engine.rs` | normalisation Random IV |
| `src/appearance.rs` | `key_status` paramétré par l'algorithme, tests |
| `src/main.rs` | listes, bascule de mode, case Random IV, hints, avertissement legacy, tests UI |
| `src/integration_tests.rs` | matrices de parité interne/JAR et vecteurs |
| `i18n/fr.json`, `i18n/en.json` | clés § 7 |
| `specs/algorithmes-modes/tasks.md` | découpage |

Inchangés : `config.rs` (pas de champ), `i18n.rs` (mécanique), README/documentation (hors périmètre),
workflows.

## 9. Vecteurs et tests

1. **Vecteurs de référence JAR (US-5)** : un jeu généré avec le JAR officiel local (JRE 17,
   `secure-properties-tool.jar`), documenté dans le module de tests (commande et version) :
   - CBC/CFB/ECB/OFB : pour chaque algorithme et chaque mode, un vecteur (clé connue de taille valide,
     texte ASCII et texte accentué) sans Random IV ; plus un vecteur AES par mode avec Random IV
     (l'IV est préfixé, donc le chiffré est déterministe et vérifiable).
   - GCM : un vecteur JAR par taille de clé AES (nonce inclus dans le Base64) vérifié par
     déchiffrement dans les deux moteurs ; le chiffrement est vérifié par aller-retour et par
     déchiffrement JAR d'une valeur produite par le moteur interne.
2. **Tests unitaires `crypto`** : pour chaque algorithme/mode, allers-retours interne (ASCII, accents,
   texte vide, texte de longueur multiple du bloc) ; clés de chaque taille valide/invalide ; clé trop
   courte pour l'IV dérivé (ex. Blowfish 4 octets en CBC sans Random IV → `KeyTooShortForIv`) ;
   `GcmRequiresRandomIv` ; `AuthenticationFailed` sur tag/nonce/chiffré altérés et sur troncature ;
   `TooShortForIv` ; Base64 invalide ; `effective_random_iv` (ECB/GCM/autres) ; modes refusés pour un
   algorithme non-AES si appelés directement.
3. **Tests `appearance`** : `key_status` par algorithme (16 valide pour AES, invalide pour DES ; 8
   valide pour DES/Blowfish ; 24 pour DESede ; bornes Blowfish 4/56, RC2 5/128).
4. **Tests UI sans fenêtre (`main.rs`)** : listes de modes filtrées par algorithme ; AES+GCM → DES
   bascule sur CBC ; conservation en sens inverse (CBC reste CBC) ; case Random IV désactivée et à la
   bonne forme en ECB et GCM, état mémorisé intact après retour à CBC ; bascule FR/EN des nouveaux
   textes sans panic ; tabulation toujours verte.
5. **Tests `jar`** : `algorithm_name`/`mode_name` pour les 5 × 5 ; `--use-random-iv` présent pour GCM,
   absent pour ECB même si le `Request` demandait l'inverse (via `engine`).
6. **Intégration réelle (`MULESOFT_JAR`)** : matrice des 21 combinaisons — parité octet pour octet
   interne/JAR sans Random IV sur un texte accentué ; pour GCM, croisement interne → JAR (le JAR
   déchiffre la sortie interne) ; recette des bornes de clé par algorithme (une taille valide et une
   invalide) pour figer le tableau § 3.1.
7. **Recette manuelle** : lancer l'application, parcourir les 21 combinaisons en FR et EN, vérifier
   l'indicateur de clé et les infobulles, captures à taille minimale.
8. **Qualité** : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` ;
   `cargo check --locked`.

## 10. Risques et points de vigilance

- **Parité CFB/OFB avec PKCS#5** : c'est le point délicat ; les vecteurs JAR tranchent. Le retour par
  blocs (`CFB128`/`CFB64`) est le défaut JCE pour `CFB` sans suffixe — à confirmer par vecteur (un CFB8
  donnerait d'autres octets).
- **Bornes de clé** : figées par la recette JAR § 9.6 — AES 16/24/32, Blowfish 4–56 (voir écart 1–3),
  DES 8, DESede 24, RC2 5–128 ; DESede 16 est refusé par le JAR.
- **`aes-gcm` et `rand`** : nonce généré avec `rand::thread_rng()` (déjà présent) ; aucun
  `OsRng` supplémentaire à ajouter.
- **Taille de clé RC2** : le crate `rc2` peut avoir des contraintes de taille internes (mots effectifs) ;
  un test unitaire par taille de la plage évite les mauvaises surprises.
- **Poids du binaire** : quatre crates en plus, sans bibliothèque système — la portabilité est conservée.
- **Gel des releases** : pas de bump, pas de tag dans cette itération.

## 11. Hors périmètre (rappel)

RSA, algorithmes exigeant un provider JCE externe, types fichier, détection automatique, persistance
algo/mode, traduction des messages bruts du JAR (déjà couvert par l'itération langue), documentation
utilisateur et captures autres que la mise à jour factuelle.
