# Conception — Langue de l'interface (français / anglais)

> Conception **soumise à validation**, rédigée le 2026-12-23 à partir de `requirements.md` (validé,
> PR #17 mergée). Aucun code avant accord explicite. Décisions actées : JSON plat à clés pointées embarqué
> dans le binaire, sélecteur en liste déroulante, défaut français, erreurs typées résolues par un module
> i18n séparé, itération traitée **avant** algorithmes/modes.

## 1. Principes

1. **Le texte ne quitte jamais les fichiers de langue.** Les modules métier (`crypto`, `jar`, `engine`,
   `config`) rendent du sens — une variante d'erreur et ses paramètres — jamais une phrase. Seule la
   couche d'affichage (`main.rs`, `appearance.rs`) interroge le module `i18n`.
2. **Un seul binaire portable.** Les deux fichiers JSON sont inclus à la compilation par `include_str!` ;
   rien n'est lu, extrait ni cherché à côté de l'exécutable.
3. **Résolution au rendu.** La langue active est un champ de `MuleApp` ; tout texte affiché est traduit à
   chaque frame. Changer de langue se fait donc sans état à reconstruire : les erreurs affichées sont
   stockées sous forme typée, pas sous forme de texte figé.
4. **Le français est la référence.** Chaque clé existe dans `fr.json` ; `en.json` doit avoir exactement le
   même jeu de clés. Une clé absente tombe sur le français, puis sur la clé elle-même.

## 2. Vue d'ensemble

```
i18n/fr.json  ──include_str!──┐
i18n/en.json  ──include_str!──┴──▶ src/i18n.rs   (Language, Translator, Localizable, dictionnaires)
                                        ▲
   src/crypto.rs  ── CryptoError ───────┤ key() + params(), aucun texte
   src/jar.rs     ── JarError ──────────┤ (existait, perd message()/user_message())
   src/engine.rs  ── EngineError ───────┤
   src/config.rs  ── ConfigError ───────┘
                                        │
   src/main.rs / src/appearance.rs ─────┴──▶ Translator::t / t_args / error → texte affiché
```

Aucune dépendance nouvelle : `serde` et `serde_json` sont déjà dans `Cargo.toml`. `i18n.rs` ne dépend que
d'eux (et de `serde` pour `Language`) ; il ne connaît ni `crypto`, ni `engine`, ni `jar`.
`Cargo.toml` : **inchangé**.

## 3. Module `i18n` (`src/i18n.rs`, nouveau)

### 3.1 Langue

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Fr,
    En,
}
```

- `code() -> "fr" | "en"` (écriture dans `config.json`) ;
- `native_label() -> "Français" | "English"` — constantes du code, jamais traduites ;
- `ALL: [Language; 2] = [Fr, En]` pour construire la liste déroulante.
- Désérialisation **tolérante** : un désérialiseur manuel (`deserialize_language`) lit une chaîne et rend
  `Fr` pour toute valeur inconnue, sans faire échouer la lecture du reste de la configuration (CA-2.3).
  La sérialisation reste `"fr"` / `"en"` via `serde`.

### 3.2 Fichiers de traduction

- Emplacement : `i18n/fr.json`, `i18n/en.json` à la racine du dépôt (hors `src/`), inclus depuis
  `src/i18n.rs` par `include_str!("../i18n/fr.json")` et `include_str!("../i18n/en.json")`.
- Format : objet JSON plat, clés pointées, valeurs chaînes non vides :
  `"cipher.label.key": "Clé"`, `"error.crypto.key_length": "Longueur de clé invalide pour {algo} ({got} octets). Attendu : {expected}."`.
- Paramètres : `{nom}` remplacés par `t_args`. Un paramètre inconnu est laissé tel quel (visible au test,
  pas de panic).
- Chargement : `fn dictionary(lang: Language) -> &'static HashMap<String, String>` via
  `std::sync::OnceLock`, parsé une fois par langue avec `serde_json::from_str(...).expect(...)`.
  Un JSON invalide fait échouer le test de parité (donc la CI) et, à défaut, panique bruyamment au premier
  usage — jamais un écran vide silencieux.

### 3.3 Traducteur et trait d'erreur

```rust
pub trait Localizable {
    fn key(&self) -> &'static str;
    fn params(&self) -> Vec<(String, String)> { Vec::new() }
    fn detail(&self) -> Option<&str> { None }   // sortie brute de Java, jamais traduite
}

pub struct Translator { language: Language }
impl Translator {
    pub fn new(language: Language) -> Self;
    pub fn set_language(&mut self, language: Language);
    pub fn language(&self) -> Language;
    pub fn t(&self, key: &str) -> String;                        // repli fr, puis clé
    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String;
    pub fn error(&self, err: &impl Localizable) -> String;       // t_args(key, params) + «\n » + detail
}
```

- `t` : cherche dans la langue active, sinon dans `fr.json`, sinon rend la clé elle-même.
- `error` : rend le texte traduit ; si `err.detail()` est `Some(detail)` non vide, ajoute `\n{detail}` —
  reproduit le comportement actuel de `JarError::user_message()` (message traduit puis sortie brute).
- `Translator::new` est appelé au démarrage avec `config.language` ; `set_language` au changement de
  sélecteur. `MuleApp` garde un `Translator` (ou un simple `Language` + `Translator` sans état partagé :
  le `Translator` est la source unique de la langue).

### 3.4 Convention de clés

Groupes par zone ou par domaine ; nom en français technique court, sans accents dans les clés :
`app.*`, `topbar.*`, `engine.*`, `jar.*`, `cipher.*`, `input.*`, `action.*`, `result.*`, `key.*`,
`theme.*`, `language.*`, `file_dialog.*`, `config.*`, `error.crypto.*`, `error.engine.*`, `error.jar.*`,
`error.config.*`, `hint.*`. Chaque clé est unique, les doublons sont impossibles (JSON) ; la parité est
testée.

## 4. Erreurs typées par module

Les types ci-dessous sont des données pures : chaque variante implémente `Localizable` dans **son** module
(la clé et les paramètres y vivent ; le texte est dans les JSON).

### 4.1 `crypto.rs`

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    EmptyKey,
    EmptyInput,
    InvalidKeyLength { got: usize },      // AES pour l'instant ; l'itération 5 ajoutera l'algorithme
    KeyTooShortForIv { got: usize },      // clé < 16 avec IV dérivé de la clé
    InvalidBase64,
    TooShortForIv { got: usize },         // données < 16 avec Random IV
    DecryptFailed,
    InvalidUtf8,
}
```

- `process` / `encrypt_aes_cbc` / `decrypt_aes_cbc` : `Result<String, String>` → `Result<String, CryptoError>`.
  Les `map_err(|e| e.to_string())` sur les erreurs de crate deviennent des variantes stables : une clé de
  longueur invalide est détectée **avant** la construction du chiffreur (déjà le cas pour 16/24/32), le
  reste retombe sur `DecryptFailed` (pas de texte brut de crate).
- Les variantes portent les paramètres minimaux (`got`) ; les libellés `16, 24 ou 32` restent dans les
  fichiers de langue (paramètre `{expected}` si l'itération 5 en a besoin par algorithme).

### 4.2 `jar.rs`

- `JarError` (existant) garde ses variantes et `detail()` ; **`message()` et `user_message()` sont
  supprimées**, remplacées par `impl Localizable` :
  - `JavaNotFound` → `error.jar.java_not_found`
  - `JarNotFound(path)` → `error.jar.not_found`, paramètre `{path}`
  - `JarUnusable(detail)` → `error.jar.unusable_class` si le détail contient `ClassNotFoundException` ou
    `Could not find or load main class`, sinon `error.jar.unusable_generic`
  - `ToolRejected(_)` → `error.jar.rejected`
  - `EmptyOutput(_)` → `error.jar.empty_output`
  - `Timeout(secs)` → `error.jar.timeout`, paramètre `{secs}`
  - `Spawn(_)` → `error.jar.spawn`
  - `detail()` : inchangé (sortie brute de Java, `None` pour `JavaNotFound`, `JarNotFound`, `Timeout`).
- `build_args`, `algorithm_name`, `mode_name`, `normalize_*`, `detect_java`, `verify`, `classify` :
  signatures inchangées.

### 4.3 `engine.rs`

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    NoJarSelected,
    JarFileMissing(PathBuf),
    JavaNotVerified,
    JavaVersionUnreadable,
    Crypto(CryptoError),
    Jar(JarError),
}
```

- `Engine::process` et `Engine::verify` : `Result<String, String>` → `Result<String, EngineError>`
  (`verify` rend la version Java en cas de succès).
- `From<CryptoError> for EngineError`, `From<JarError> for EngineError`.
- Les textes actuels de `engine.rs` (« Aucun JAR sélectionné… », « Java n'a pas été vérifié… », « Aucun
  JAR sélectionné : choisissez d'abord un fichier. », « Version de Java illisible… ») deviennent des clés
  `error.engine.*` ; `JarError::JarNotFound` continue d'être utilisé par `process_via_jar` pour le chemin
  mémorisé.

### 4.4 `config.rs`

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    NoConfigDir { save: bool },           // « dossier introuvable » : charger ou enregistrer
    ReadFailed(String),                   // détail io
    InvalidJson(String),                  // détail serde
    UnknownVersion,
    CreateDir { path: String, detail: String },
    Serialize(String),
    Write { path: String, detail: String },
    Rename { path: String, detail: String },
}
```

- `load()` / `load_from()` : `Option<String>` → `Option<ConfigError>`.
- `save()` / `save_to()` : `Result<(), String>` → `Result<(), ConfigError>`.
- Les chemins et détails io/serde sont des paramètres `{path}` / `{detail}` des messages
  `error.config.*`. Le message actuel « Chemin de configuration invalide : … » (parent absent) devient
  `CreateDir` (ou variante dédiée) — à trancher en tâche sans perdre le cas.
- `AppTheme::label()` est **supprimée** (le libellé « Sombre » / « Clair » passe par les clés
  `theme.dark` / `theme.light`).

### 4.5 `main.rs` : erreur affichée

```rust
enum UiError {
    Engine(EngineError),
    Config(ConfigError),
    OperationInterrupted,
    VerificationInterrupted,
}
```

- `MuleApp.error: Option<UiError>` (au lieu de `Option<String>`), `config_warning: Option<ConfigError>`,
  `verification: Option<Result<String, EngineError>>`, `OperationJob.rx: Receiver<Result<String, EngineError>>`,
  `VerificationJob.rx: Receiver<(Option<PathBuf>, Result<String, EngineError>)>`.
- `UiError` implémente `Localizable` en déléguant au type interne ; le rendu fait
  `translator.error(err)`.
- `poll_jobs` construit `UiError::Engine(err)` ; les deux messages « … s'est interrompue de façon
  inattendue » deviennent `OperationInterrupted` / `VerificationInterrupted`.
- Le message de succès de vérification « Java {version} — JAR vérifié » est composé à l'affichage
  (`translator.t_args("engine.verified", &[("version", &version)])`), plus stocké en chaîne.

## 5. Configuration (`config.rs`)

- `CONFIG_VERSION = 3`. Champ ajouté :

```rust
#[serde(default, deserialize_with = "i18n::deserialize_language")]
pub language: Language,
```

- `load_from` accepte les versions **1, 2 et 3** (aujourd'hui 1 et 2) et complète `version` à 3 à la
  relecture ; une version inconnue (0, 4, 99…) garde le comportement actuel (défauts + avertissement).
- Fichier v2 sans `language` → `Fr` ; fichier v3 avec `"language": "de"` → `Fr` et **le reste des réglages
  est conservé** (d'où le désérialiseur tolérant et non `#[serde(other)]`, qui ferait échouer la lecture
  du document entier dans le cas d'une variante inconnue sur ce champ… il fonctionnerait ici, mais le
  désérialiseur manuel est explicite et testable directement).
- `persist()` inclut `language: self.translator.language()`. Le fichier reste sans clé ni texte saisi
  (test existant `champs_inconnus_ignores_et_aucune_donnee_sensible` à étendre à `"language"`).

## 6. Interface

### 6.1 Barre supérieure

Dans `top_bar`, après le bouton de thème (même rangée, séparé par `ui.separator()` comme le zoom) :

```rust
egui::ComboBox::from_id_salt("langue_selector")
    .selected_text(self.translator.language().native_label())
    .show_ui(ui, |ui| {
        for lang in i18n::Language::ALL {
            if ui.selectable_value(&mut self.language, lang, lang.native_label()).changed() { … }
        }
    })
```

- Le changement met à jour `translator.set_language(lang)`, appelle `self.persist()` et force la frame
  suivante (egui redessine déjà sur interaction). Aucun autre état n'est touché (CA-1.4).
- Les entrées « Français » / « English » ne passent pas par `t()`.

### 6.2 Inventaire des textes à migrer

| Fichier | Textes (ordre de grandeur) | Traitement |
|---|---|---|
| `src/main.rs` | ~45 chaînes : aide de la barre, infobulles zoom/thème, libellés Moteur/Opération/Algorithme/Mode/Options/Clé, cases, hints, boutons (Afficher/Masquer, Choisir le JAR…, Vérifier, Coller, Effacer, Copier/Copié, Chiffrer/Déchiffrer/En cours…), titres de blocs (MOTEUR, CHIFFREMENT, ENTRÉE, Résultat), pastilles d'état du moteur, prérequis JAR, textes d'action, résultat, avertissements/interruptions, titre et filtre du sélecteur de fichier | `t()` / `t_args()` ; titres de blocs passés en **clés** (`section.*`) et mis en majuscules par `appearance::title` comme aujourd'hui |
| `src/appearance.rs` | `key_label` (« clé vide », « N octets — OK », « N octets — taille invalide ») | `key_label` prend le `Translator` (ou rend une clé + paramètres) ; `KeyStatus` inchangé |
| `src/config.rs` | libellés de thème, avertissements et erreurs | `theme.*`, `error.config.*` |
| `src/jar.rs` | `JarError::message()` (8 messages) | `Localizable` |
| `src/engine.rs` | 5 messages | `EngineError` + `Localizable` |
| `src/crypto.rs` | 9 messages | `CryptoError` + `Localizable` |

Les noms d'algorithmes/modes, `encrypt-decryptR`, `JAR`, `Java`, les exemples `secret` /
`gmhxU9Ir4kk8AGO/NHD3cQ==`, les raccourcis `Ctrl+Entrée` / `Ctrl+Maj+C` (ASCII dans les clés, formulation
« Ctrl+Enter » en anglais) : voir CA-3.6 — les raccourcis sont traduits (`{shortcut.run}` etc.), les noms
techniques ne le sont pas.

### 6.3 Contraintes de mise en page

- La barre supérieure gagne ~90 px ; à la largeur minimale (600 px) elle reste sur une rangée (icône +
  titre + zoom + thème + langue) — à vérifier sur capture dans les deux langues.
- Le test `focus_tests::cocher_format_mule_ecrit_le_fichier` clique à des coordonnées fixes
  (`pos2(300.0, 212.0)`) : la barre n'a pas changé de hauteur (liste déroulante ≈ bouton, 24 px), mais
  les coordonnées seront revérifiées et ajustées si le test casse.
- `tabulation_suit_l_ordre_visuel_de_haut_en_bas` : le sélecteur de langue ajoute un arrêt de tabulation
  dans la barre, au-dessus du corps ; l'ordre visuel doit rester monotone (test existant).

## 7. Fichiers touchés

| Fichier | Nature |
|---|---|
| `i18n/fr.json`, `i18n/en.json` | **nouveaux** — ~110 clés chacun |
| `src/i18n.rs` | **nouveau** — `Language`, `Translator`, `Localizable`, dictionnaires, désérialiseur |
| `src/config.rs` | `language` + v3, `ConfigError`, suppression `AppTheme::label()` |
| `src/crypto.rs` | `CryptoError`, signatures `process`/internes |
| `src/jar.rs` | `Localizable` pour `JarError`, suppression `message()`/`user_message()` |
| `src/engine.rs` | `EngineError`, signatures `process`/`verify` |
| `src/main.rs` | `mod i18n`, `Translator`, sélecteur, `UiError`, tous les textes en clés |
| `src/appearance.rs` | `key_label` paramétré par la langue |
| `src/integration_tests.rs` | assertions sur variantes d'erreur, pas sur textes |
| `specs/langue/design.md`, `tasks.md` | conception et découpage |

Non touchés : `Cargo.toml`, `Cargo.lock`, `README.md`, `documentation/`, captures, workflows.

## 8. Tests

1. **Parité des clés** (`i18n.rs`) : les deux fichiers se parsent, ont exactement le même ensemble de clés,
   aucune valeur vide.
2. **Couverture des clés d'erreur** : un test énumère une instance de chaque variante de `CryptoError`,
   `JarError`, `EngineError`, `ConfigError`, `UiError` et vérifie que `key()` existe dans les deux fichiers.
3. **Repli** : clé absente en anglais → texte français ; clé absente partout → clé rendue telle quelle.
   `t_args` remplace `{param}` et laisse un paramètre inconnu intact.
4. **Configuration** : v2 sans `language` → `Fr` ; aller-retour v3 avec `Language::En` ; `"language": "de"`
   → `Fr` sans avertissement et autres champs conservés ; version 4 → défauts + avertissement.
5. **Erreurs** : `crypto` renvoie les bonnes variantes (clé vide, entrée vide, longueur 5, clé trop courte
   pour IV, Base64 invalide, données trop courtes, échec, UTF-8 invalide) ; `jar` : variante + `detail()`
   inchangés (les tests qui cherchaient `contains("Invalid AES key length")` passent sur
   `JarError::ToolRejected(detail)` et sur le détail) ; `engine` : `NoJarSelected`, `JavaNotVerified`.
6. **Interface sans fenêtre** : l'application s'affiche sans panic dans les deux langues ; le sélecteur
   change la langue et écrit `"language":"en"` dans le fichier (même approche que
   `cocher_format_mule_ecrit_le_fichier`) ; les tests de tabulation existants restent verts.
7. **Qualité** : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
8. **Recette manuelle** : captures aux deux langues en taille minimale ; bascule pendant qu'une erreur est
   affichée (le message se retraduit) ; redémarrage (langue retrouvée).

## 9. Risques et points de vigilance

- **Test UI à coordonnées fixes** (`pos2(300.0, 212.0)`) : à ajuster si la barre se décale.
- **Chaînes oubliées** : le compilateur n'empêche pas un littéral français oublié ; recette par recherche
  (`grep` des littéraux affichés) et revue des captures.
- **Largeur anglaise** : contrôles à 600 px ; textes longs (« Valeur chiffrée (avec ou sans ![...]) »,
  infobulles) à raccourcir côté `en.json` plutôt qu'à faire déborder.
- **Clés d'erreur référencées en dur** (`&'static str`) : test de couverture §8.2 pour qu'une variante
  ajoutée sans clé casse la CI.

## 10. Hors périmètre (rappel de la spec)

Troisième langue, traduction de la documentation/README/captures, messages bruts du JAR, suivi de la
locale système, formatage localisé des nombres/dates. La structure (`Language`, `ALL`, un fichier par
langue) permet d'ajouter une langue sans refonte.
