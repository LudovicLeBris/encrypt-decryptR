# Conception — Fenêtre « À propos » et vérification de version

> Conception **soumise à validation**, rédigée le 2026-12-23 sur `main` = `c3fdbb9` (PR #20 mergée).
> Aucun code, aucun bump de version avant accord explicite. Les réponses proposées aux questions
> ouvertes de la spec sont marquées **[Choix proposé]** : elles sont réversibles jusqu'à validation.

## 1. Réponses aux questions ouvertes de la spec

| Question | Choix proposé | Raison |
|---|---|---|
| Dépendance HTTP | **`ureq` 3.x** avec son TLS `rustls` par défaut, sans OpenSSL | client synchrone minimal, TLS embarqué, binaire portable ; `reqwest` tire tokio et bien plus |
| Déclencheur | **icône `ⓘ`** dans la barre supérieure (bouton action, infobulle « À propos ») | la barre est déjà chargée à 600 px (titre, zoom, thème, langue) |
| Ouverture des liens | crate **`webbrowser` 1.x** | multiplateforme, sans dépendance système au-delà du navigateur par défaut |
| Timeout | **8 secondes** globaux (connexion + lecture) | suffisant pour `api.github.com`, borné |

Questions résiduelles à valider avec cette conception : ces quatre choix, et l'emplacement de la fenêtre
(centrée, non redimensionnable).

## 2. Modules

| Fichier | Rôle |
|---|---|
| `src/update.rs` (**nouveau**) | `Version`, `ReleaseInfo`, `UpdateOutcome`, `UpdateError`, `check_for_update`, `classify_response`, `compare` |
| `src/about.rs` (**nouveau**) | rendu egui de la fenêtre « À propos » à partir d'un état passé par `MuleApp` (pas d'accès réseau ici) |
| `src/main.rs` | état `about_open` / `update_job` / `update_result`, bouton `ⓘ` dans la barre, `poll_jobs`, fermeture Échap |
| `src/i18n.rs` (+ `i18n/*.json`) | nouvelles clés et couverture de `UpdateError` |
| `src/appearance.rs` | inchangé (réutilise `action`, `muted`, `title`, `pill`) |
| `Cargo.toml`, `Cargo.lock` | `ureq = "3"` (TLS rustls par défaut), `webbrowser = "1"` |

`main.rs` reste le seul propriétaire de l'état ; `update.rs` est pur et testable sans réseau ; `about.rs`
ne fait que dessiner et renvoyer des intentions (bouton cliqué, lien cliqué) pour rester testable sans
fenêtre.

## 3. `src/update.rs`

### 3.1 Version

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: bool, // suffixe -xxx ou +xxx présent
}

impl Version {
    pub fn parse(raw: &str) -> Result<Self, UpdateError>; // « v0.4.0 », « 0.4.0-rc1 », « 0.4.0+build »
    pub fn is_newer_than(&self, current: &Version) -> bool;
}
impl std::fmt::Display for Version { … } // « 0.4.0 »
```

- `parse` : `trim`, retire un `v`/`V` initial, sépare la métadonnée `+…` (ignorée) puis le suffixe
  pré-release `-…` (drapeau `prerelease = true`, contenu ignoré). Le cœur doit être exactement trois
  nombres non signés séparés par des points ; sinon `UpdateError::InvalidTag`.
- Ordre : comparaison numérique de `(major, minor, patch)`, puis **sans suffixe > avec suffixe** pour un
  même cœur — CA-4.2. `is_newer_than` est strictement supérieur : une version distante à suffixe n'est
  jamais « plus récente » que la même version sans suffixe.
- La version courante vient de `env!("CARGO_PKG_VERSION")` (compile-time), jamais du fichier de config.

### 3.2 Release GitHub

```rust
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
    pub html_url: Option<String>,
}

pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/LudovicLeBris/encrypt-decryptR/releases/latest";
pub const RELEASES_TAG_URL: &str =
    "https://github.com/LudovicLeBris/encrypt-decryptR/releases/tag/";
```

- `parse_release(body: &str) -> Result<ReleaseInfo, UpdateError>` : lit le JSON, exige `tag_name` chaîne
  non vide et parsable en `Version` (`MissingTag` / `InvalidTag`), retient `html_url` si c'est une chaîne
  `https://…` non vide. Séparé de l'appel réseau pour être testé sur fixtures.
- Lien affiché pour la nouvelle version : `html_url` s'il existe, sinon `RELEASES_TAG_URL + tag`.

### 3.3 Erreurs (`UpdateError`, `Localizable`)

| Variante | Clé i18n | Paramètres |
|---|---|---|
| `Network(String)` | `error.update.network` | `{detail}` |
| `Timeout(u64)` | `error.update.timeout` | `{secs}` |
| `HttpStatus(u16)` | `error.update.http_status` | `{code}` (un message dédié si `403` : `error.update.rate_limited`, sans code en paramètre utile) |
| `InvalidJson(String)` | `error.update.invalid_json` | `{detail}` |
| `MissingTag` | `error.update.missing_tag` | — |
| `InvalidTag(String)` | `error.update.invalid_tag` | `{tag}` |
| `Interrupted` | `error.update.interrupted` | — (fil de vérification coupé) |

`detail()` porte le détail technique éventuel (message réseau, extrait) quand il aide ; jamais de secret
(la requête n'en contient aucun).

### 3.4 Appel réseau

```rust
pub fn check_for_update(current: &Version) -> Result<UpdateOutcome, UpdateError>;
```

1. Construit un `ureq::Agent` avec `timeout_global(8 s)` (une instance par appel, état non partagé).
2. `GET RELEASES_API_URL` avec :
   - `User-Agent: encrypt-decryptR/<CARGO_PKG_VERSION>` ;
   - `Accept: application/vnd.github+json` ;
   - pas d'authentification, pas de cookie.
3. Erreurs de transport : timeout (`err.is_timeout()`) → `Timeout(8)` ; autre → `Network(detail)`.
4. Statut HTTP : `403` → `HttpStatus(403)` (l'UI affiche le texte « quota GitHub atteint » dédié) ; autre
   statut non 2xx → `HttpStatus(code)`.
5. Corps limité à 256 Kio (au-delà → `InvalidJson` lisible) ; `parse_release`, puis :
   - `release.version.is_newer_than(current)` → `UpdateOutcome::Newer { version, url }` ;
   - sinon → `UpdateOutcome::UpToDate(current.clone())`.

`classify_response(status: u16, body: &str) -> Result<UpdateOutcome, UpdateError>` est une fonction pure
appelée par `check_for_update` : toute la logique de verdict est testable sans réseau.

## 4. État et cycle de vie dans `MuleApp` (`src/main.rs`)

```rust
struct UpdateJob { rx: Receiver<Result<UpdateOutcome, UpdateError>> }

enum UpdateUiState {
    Checking,
    Done(Result<UpdateOutcome, UpdateError>),
}

struct MuleApp {
    // … champs existants …
    about_open: bool,
    update_job: Option<UpdateJob>,
    update_result: Option<UpdateUiState>,
    link_error: Option<&'static str>, // clé i18n si webbrowser::open échoue
}
```

- **Ouverture** : clic sur `ⓘ` → `about_open = true`, `update_result = None`, `link_error = None`
  (état neutre, CA-2.5). Aucune requête réseau (CA-2.1).
- **Vérification** : clic sur « Vérifier les mises à jour » (actif seulement si `update_job.is_none()`)
  → `update_result = Some(UpdateUiState::Checking)`, `std::thread::spawn` appelle `check_for_update`,
  `UpdateJob { rx }`. `poll_jobs` fait `try_recv` comme pour `operation_job` :
  - `Ok(res)` → `update_result = Some(Done(res))`, `update_job = None` ;
  - `Empty` → conserve le job, `request_repaint_after(50 ms)` ;
  - `Disconnected` → `Done(Err(UpdateError::Interrupted))`.
- **Fermeture** (`close_about`) : `about_open = false`, `update_job = None`, `update_result = None`,
  `link_error = None`. Le fil détaché termine et son envoi dans le canal fermé est ignoré en silence
  (CA-2.5) ; rien n'est affiché ensuite.
- **Échap** : dans `update()`, si `about_open` et `Escape` pressé → `close_about()`. Le clic sur la croix
  d'egui (`Window::open`) appelle aussi `close_about`.
- Aucun champ ajouté à `Config` ; aucune persistance de l'état de vérification (CA-2.6).
- La fenêtre s'affiche par-dessus le panneau central : `egui::Window::new(about.title)` ancrée au centre
  (`Align2::CENTER_CENTER`, `[0.0, -40.0]`), `collapsible(false)`, `resizable(false)`, `.open(&mut open)`.

## 5. Fenêtre « À propos » (`src/about.rs`)

Signature : une fonction de rendu pure d'état, qui retourne les actions demandées.

```rust
pub enum AboutAction {
    OpenUrl(String),
}

pub fn show(ctx: &egui::Context, state: &AboutState, translator: &Translator)
    -> (bool /* open */, Option<AboutAction> /* clic lien ou bouton */)
```

Contenu, de haut en bas :

1. Titre de bloc `encrypt-decryptR` (`appearance::title`).
2. `about.version` : « Version 0.4.0 » (`{version}` = `env!("CARGO_PKG_VERSION")`).
3. `about.license` : « Licence : MIT ».
4. Lien dépôt : `ui.hyperlink_to("github.com/LudovicLeBris/encrypt-decryptR", REPO_URL)` → clic =
   `AboutAction::OpenUrl`.
5. Séparateur.
6. Bouton principal : `about.check_updates` (« Vérifier les mises à jour ») ; pendant la vérification,
   texte `about.checking` (« Vérification… ») et bouton non cliquable (via `appearance::action`, pour ne
   pas casser la tabulation).
7. Zone de résultat (`about.result`), selon l'état :
   - `Done(Ok(UpToDate(v)))` → texte atténué `about.up_to_date` avec `{version}` ;
   - `Done(Ok(Newer { version, url }))` → ligne `about.newer` avec `{version}`, puis bouton/lien
     `about.open_release` (« Ouvrir la page de la release ») → `AboutAction::OpenUrl(url)` ;
   - `Done(Err(err))` → cadre d'erreur (même style que les erreurs de calcul) `translator.error(err)`.
8. `link_error` éventuel : texte d'erreur `error.about.open_link`.
9. Pied : bouton `about.close` (« Fermer ») → ferme la fenêtre.

Le clic est traité par `MuleApp` : `webbrowser::open(url)` ; en cas d'échec, `link_error =
Some("error.about.open_link")` (best-effort, aucune panique).

### Nouvelles clés i18n (FR et EN)

`about.title`, `about.tooltip`, `about.version`, `about.license`, `about.repository`,
`about.check_updates`, `about.checking`, `about.up_to_date`, `about.newer`, `about.open_release`,
`about.close`, `error.about.open_link`, `error.update.network`, `error.update.timeout`,
`error.update.http_status`, `error.update.rate_limited`, `error.update.invalid_json`,
`error.update.missing_tag`, `error.update.invalid_tag`, `error.update.interrupted`. Parité et couverture
des clés d'erreur (`UpdateError` ajouté au test existant), plus un test dédié pour les clés `about.*`.

## 6. Dépendances et portabilité

- `ureq = "3"` : features par défaut (rustls, sans OpenSSL), poids modéré ; vérifier `cargo tree` après
  ajout et que la compilation reste sans bibliothèque système (comme aujourd'hui).
- `webbrowser = "1"` : petit crate multi-plateforme (macOS `open`, Linux `xdg-open`, Windows `ShellExecute`).
- `Cargo.lock` commité ; `cargo check --locked`.
- Section « Dépendances » du README mise à jour (deux lignes).

## 7. Tests

1. **Versions** (`update.rs`) : parse `0.4.0`, `v0.4.0`, `0.4.0-rc1`, `0.4.0+build`, rejette ``, `abc`,
   `1.2`, `1.2.3.4`, `v`; ordre : égalité, plus ancien, plus récent, `0.10.0 > 0.9.0`, suffixe ≤ même sans
   suffixe, suffixe vs cœur inférieur.
2. **Verdict** (`classify_response`, fixtures sans réseau) : 200 + release v0.4.1 vs courant 0.4.0 →
   `Newer` avec URL `html_url` ; 200 + v0.4.0 ou v0.3.1 → `UpToDate` ; 200 avec `html_url` absente → URL
   reconstruite ; 403 → `HttpStatus(403)` ; 404 → `HttpStatus(404)` ; 500 → `HttpStatus(500)` ; JSON
   invalide → `InvalidJson` ; `tag_name` absent → `MissingTag` ; `tag_name: "nightly"` → `InvalidTag`.
3. **Erreurs localisées** : `UpdateError` couvert dans le test de couverture i18n ; message avec détail.
4. **Interface sans fenêtre** (`main.rs`) : ouverture de la fenêtre dans les deux langues sans panique ;
   Échap ferme ; `close_about` remet l'état à zéro ; un `update_result` `Done` rendu en FR et EN ;
   rouvrir après fermeture repart neutre ; tests de tabulation existants toujours verts.
5. **`about.rs`** : fonction de rendu exécutée dans un `egui::Context` de test pour les trois états du
   résultat et les deux langues, sans panic.
6. **Aucun test automatisé n'appelle le réseau** (pas de dépendance des tests à GitHub) ; la recette
   manuelle vérifie l'appel réel et le cas hors ligne.
7. **Qualité** : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`,
   `cargo check --locked`.
8. **Recette manuelle** : ouvrir `À propos`, vérifier version affichée = version du binaire, cliquer le
   lien dépôt (navigateur), « Vérifier les mises à jour » en ligne (attendu aujourd'hui : à jour,
   v0.3.1) puis hors ligne (message réseau), fermer pendant une vérification, basculer FR/EN fenêtre
   ouverte.

## 8. Risques et points de vigilance

- **ureq 3** a changé d'API par rapport à ureq 2 (`Agent::config_builder`, `body_mut().read_to_string()`) :
  écrire contre la version verrouillée, pas de souvenir d'API.
- **`webbrowser` sur Linux** : échec si aucun navigateur ou `xdg-open` absent → message `link_error`,
  jamais de panic.
- **Barre supérieure** : l'icône `ⓘ` ajoute ~30 px ; à vérifier à 600 px en FR et EN (espace déjà serré).
- **Fenêtre modale et tabulation** : `egui::Window` crée sa propre couche ; les tests de tabulation
  existants ne l'ouvrent pas, ils doivent rester verts. La fenêtre ouverte ne doit pas casser Échap.
- **Quota GitHub** : 60 requêtes/h par IP ; bouton manuel uniquement, message dédié sur 403.
- **Pas de résultat inventé** : un échec n'affiche jamais « à jour ».
- **Gel** : cette itération ne touche ni `Cargo.toml` version ni tag ; le bump vient après.

## 9. Hors périmètre (rappel)

Téléchargement/installation (palier 3), vérification au démarrage, pré-releases, authentification GitHub,
cache persistant du résultat, changelog intégré, bump de version.
