//! Réglages persistants de l'application.
//!
//! Le fichier ne contient que des préférences d'affichage et le moteur de calcul : aucune clé, aucun texte
//! saisi par l'utilisateur, aucun résultat n'y est jamais écrit.

use crate::i18n::{self, Language, Localizable};
use crate::jar;
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Version du schéma écrite sur disque.
pub const CONFIG_VERSION: u32 = 3;

/// Bornes du facteur de zoom de l'interface.
pub const MIN_ZOOM: f32 = 0.2;
pub const MAX_ZOOM: f32 = 5.0;

/// Bornes acceptées pour une géométrie de fenêtre mémorisée.
const MIN_WINDOW_WIDTH: f32 = 560.0;
const MAX_WINDOW_WIDTH: f32 = 4000.0;
const MIN_WINDOW_HEIGHT: f32 = 480.0;
const MAX_WINDOW_HEIGHT: f32 = 4000.0;
const MAX_ABS_COORD: f32 = 32_000.0;

/// Moteur de calcul utilisé pour chiffrer et déchiffrer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    /// Implémentation Rust embarquée (`crypto.rs`).
    #[default]
    Native,
    /// JAR officiel MuleSoft exécuté par une JVM locale.
    Jar,
}

/// Thème de l'interface. Choix manuel, sans suivi du thème système.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppTheme {
    /// Texte clair sur fond sombre : le thème de départ.
    #[default]
    Dark,
    /// Texte sombre sur fond clair.
    Light,
}

impl AppTheme {
    /// Thème vers lequel bascule le bouton de la barre supérieure.
    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Taille et position de la fenêtre, en points egui.
///
/// La position est facultative : sous Wayland, le compositeur ne la communique pas (et l'ignore à la
/// restauration), seule la taille y est réellement mémorisable.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub x: Option<f32>,
    #[serde(default)]
    pub y: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    pub engine: EngineKind,
    #[serde(default)]
    pub jar_path: Option<PathBuf>,
    #[serde(default)]
    pub theme: AppTheme,
    #[serde(default = "default_zoom")]
    pub zoom: f32,
    #[serde(default)]
    pub window: Option<WindowGeometry>,
    /// Enrobage `![...]` du résultat au chiffrement. Coché par défaut, comme le format attendu par Mule.
    #[serde(default = "default_true")]
    pub wrap_mule_syntax: bool,
    /// IV aléatoire (`--use-random-iv`). Décoché par défaut : le comportement Mule standard dérive l'IV
    /// de la clé.
    #[serde(default)]
    pub use_random_iv: bool,
    /// Langue de l'interface. Absente d'un fichier v2 ou d'une valeur inconnue → français.
    #[serde(default, deserialize_with = "i18n::deserialize_language")]
    pub language: Language,
}

fn default_zoom() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            engine: EngineKind::Native,
            jar_path: None,
            theme: AppTheme::Dark,
            zoom: 1.0,
            window: None,
            wrap_mule_syntax: true,
            use_random_iv: false,
            language: Language::Fr,
        }
    }
}

/// Convertit une dimension exprimée en points d'interface (déjà divisée par le facteur de zoom d'egui) en
/// points logiques, unité attendue par le gestionnaire de fenêtres.
///
/// Mémoriser la valeur brute faisait rétrécir la fenêtre à chaque lancement dès que le zoom dépassait
/// 100 % : 780 points logiques étaient relus comme 780 points d'interface, soit 1014 physiques.
pub fn to_logical_points(ui_points: f32, zoom: f32) -> f32 {
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    ui_points * zoom
}

/// Ramène un facteur de zoom dans les bornes utilisables, arrondi au dixième.
///
/// Une valeur non finie (JSON contenant `NaN`) retombe sur 100 %.
pub fn sanitize_zoom(zoom: f32) -> f32 {
    if !zoom.is_finite() {
        return 1.0;
    }
    let clamped = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    (clamped * 10.0).round() / 10.0
}

/// Refuse une géométrie aberrante plutôt que de la corriger en silence.
///
/// Une fenêtre hors écran est ramenée par le gestionnaire de fenêtres du système ; on ne devine pas la
/// topologie des moniteurs et on ne garde donc que les valeurs manifestement utilisables.
pub fn sanitize_geometry(geometry: Option<WindowGeometry>) -> Option<WindowGeometry> {
    let geometry = geometry?;
    let size_ok = geometry.width.is_finite()
        && geometry.height.is_finite()
        && (MIN_WINDOW_WIDTH..=MAX_WINDOW_WIDTH).contains(&geometry.width)
        && (MIN_WINDOW_HEIGHT..=MAX_WINDOW_HEIGHT).contains(&geometry.height);
    if !size_ok {
        return None;
    }

    // La position est facultative : une coordonnée non finie est simplement oubliée, la taille — elle —
    // reste mémorisable.
    let position_ok = |value: f32| value.is_finite() && value.abs() <= MAX_ABS_COORD;

    Some(WindowGeometry {
        width: geometry.width,
        height: geometry.height,
        x: geometry.x.filter(|v| position_ok(*v)),
        y: geometry.y.filter(|v| position_ok(*v)),
    })
}

/// Erreurs de lecture et d'enregistrement de la configuration. Utilisées comme avertissement au
/// chargement et comme erreur d'écriture, avec les mêmes messages localisés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    NoConfigDirLoad,
    NoConfigDirSave,
    ReadFailed(String),
    InvalidJson(String),
    UnknownVersion,
    InvalidPath(String),
    CreateDir { path: String, detail: String },
    Serialize(String),
    Write { path: String, detail: String },
    Rename { path: String, detail: String },
}

impl Localizable for ConfigError {
    fn key(&self) -> &'static str {
        match self {
            Self::NoConfigDirLoad => "error.config.no_config_dir_load",
            Self::NoConfigDirSave => "error.config.no_config_dir_save",
            Self::ReadFailed(_) => "error.config.read_failed",
            Self::InvalidJson(_) => "error.config.invalid_json",
            Self::UnknownVersion => "error.config.unknown_version",
            Self::InvalidPath(_) => "error.config.invalid_path",
            Self::CreateDir { .. } => "error.config.create_dir",
            Self::Serialize(_) => "error.config.serialize",
            Self::Write { .. } => "error.config.write",
            Self::Rename { .. } => "error.config.rename",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::ReadFailed(detail) | Self::InvalidJson(detail) | Self::Serialize(detail) => {
                vec![("detail", detail.clone())]
            }
            Self::InvalidPath(path) => vec![("path", path.clone())],
            Self::CreateDir { path, detail }
            | Self::Write { path, detail }
            | Self::Rename { path, detail } => {
                vec![("path", path.clone()), ("detail", detail.clone())]
            }
            _ => Vec::new(),
        }
    }
}

/// Emplacement du fichier de configuration pour la plateforme courante.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("encrypt-decryptR").join("config.json"))
}

/// Charge la configuration sans jamais échouer : en cas de fichier absent, illisible ou invalide, les
/// valeurs par défaut sont retournées avec un avertissement destiné à l'interface.
pub fn load() -> (Config, Option<ConfigError>) {
    match config_path() {
        Some(path) => load_from(&path),
        None => (Config::default(), Some(ConfigError::NoConfigDirLoad)),
    }
}

pub fn load_from(path: &Path) -> (Config, Option<ConfigError>) {
    if !path.exists() {
        return (Config::default(), None);
    }

    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) => {
            return (
                Config::default(),
                Some(ConfigError::ReadFailed(err.to_string())),
            )
        }
    };

    match serde_json::from_str::<Config>(&raw) {
        // Un fichier de version 1 ou 2 ne contient pas tous les champs : les valeurs par défaut prennent
        // le relais, sans perte du moteur, du chemin du JAR, du thème ou des cases.
        Ok(mut config)
            if config.version == 1 || config.version == 2 || config.version == CONFIG_VERSION =>
        {
            config.version = CONFIG_VERSION;
            config.zoom = sanitize_zoom(config.zoom);
            config.window = sanitize_geometry(config.window);
            // Un chemin enregistré par une version antérieure peut porter un préfixe verbeux Windows.
            config.jar_path = config.jar_path.as_deref().map(jar::normalize_jar_path);
            (config, None)
        }
        Ok(_) => (Config::default(), Some(ConfigError::UnknownVersion)),
        Err(err) => (
            Config::default(),
            Some(ConfigError::InvalidJson(err.to_string())),
        ),
    }
}

/// Enregistre la configuration de façon atomique : écriture dans un fichier temporaire du même dossier,
/// puis renommage. Un arrêt brutal laisse donc toujours un fichier complet.
pub fn save(config: &Config) -> Result<(), ConfigError> {
    let path = config_path().ok_or(ConfigError::NoConfigDirSave)?;
    save_to(config, &path)
}

pub fn save_to(config: &Config, path: &Path) -> Result<(), ConfigError> {
    let dir = path
        .parent()
        .ok_or_else(|| ConfigError::InvalidPath(path.display().to_string()))?;
    std::fs::create_dir_all(dir).map_err(|err| ConfigError::CreateDir {
        path: dir.display().to_string(),
        detail: err.to_string(),
    })?;

    let json = serde_json::to_string_pretty(config)
        .map_err(|err| ConfigError::Serialize(err.to_string()))?;

    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp).map_err(|err| ConfigError::Write {
            path: tmp.display().to_string(),
            detail: err.to_string(),
        })?;
        file.write_all(json.as_bytes())
            .map_err(|err| ConfigError::Write {
                path: tmp.display().to_string(),
                detail: err.to_string(),
            })?;
        file.sync_all().ok();
    }
    std::fs::rename(&tmp, path).map_err(|err| ConfigError::Rename {
        path: path.display().to_string(),
        detail: err.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("encrypt-decryptR-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn geometry(width: f32, height: f32, x: f32, y: f32) -> WindowGeometry {
        WindowGeometry {
            width,
            height,
            x: Some(x),
            y: Some(y),
        }
    }

    #[test]
    fn aller_retour_complet() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.json");
        let config = Config {
            engine: EngineKind::Jar,
            jar_path: Some(PathBuf::from("/outils/secure-properties-tool.jar")),
            theme: AppTheme::Light,
            zoom: 1.3,
            window: Some(geometry(800.0, 700.0, 120.0, 80.0)),
            wrap_mule_syntax: false,
            use_random_iv: true,
            language: Language::En,
            ..Config::default()
        };

        save_to(&config, &path).unwrap();
        let (loaded, warning) = load_from(&path);

        assert_eq!(warning, None);
        assert_eq!(loaded, config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fichier_absent_donne_les_defauts() {
        let dir = temp_dir("absent");
        let (config, warning) = load_from(&dir.join("config.json"));
        assert_eq!(config, Config::default());
        assert_eq!(warning, None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_corrompu_donne_les_defauts_avec_avertissement() {
        let dir = temp_dir("corrompu");
        let path = dir.join("config.json");
        std::fs::write(&path, "{ ceci n'est pas du json").unwrap();

        let (config, warning) = load_from(&path);
        assert_eq!(config, Config::default());
        assert!(warning.is_some(), "un avertissement doit être remonté");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fichier_v1_lu_sans_perte_et_complete() {
        let dir = temp_dir("v1");
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"version":1,"engine":"jar","jar_path":"/tmp/x.jar"}"#,
        )
        .unwrap();

        let (config, warning) = load_from(&path);

        assert_eq!(warning, None);
        assert_eq!(config.engine, EngineKind::Jar);
        assert_eq!(config.jar_path, Some(PathBuf::from("/tmp/x.jar")));
        assert_eq!(config.theme, AppTheme::Dark);
        assert_eq!(config.zoom, 1.0);
        assert_eq!(config.window, None);
        // Absents d'un fichier v1 : valeurs de comportement par défaut.
        assert!(config.wrap_mule_syntax);
        assert!(!config.use_random_iv);
        assert_eq!(config.version, CONFIG_VERSION);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fichier_v2_sans_preferences_de_format() {
        let dir = temp_dir("v2-sans-options");
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"version":2,"engine":"native","theme":"light","zoom":1.0}"#,
        )
        .unwrap();

        let (config, warning) = load_from(&path);
        assert_eq!(warning, None);
        assert_eq!(config.theme, AppTheme::Light);
        assert!(config.wrap_mule_syntax, "Format Mule coché par défaut");
        assert!(!config.use_random_iv, "Random IV décoché par défaut");
        assert_eq!(config.language, Language::Fr, "langue par défaut");
        assert_eq!(config.version, CONFIG_VERSION);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aller_retour_v3_conserve_la_langue() {
        let dir = temp_dir("v3-langue");
        let path = dir.join("config.json");
        let config = Config {
            language: Language::En,
            ..Config::default()
        };
        save_to(&config, &path).unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"language\": \"en\""), "{written}");

        let (loaded, warning) = load_from(&path);
        assert_eq!(warning, None);
        assert_eq!(loaded.language, Language::En);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn langue_inconnue_retombe_sur_francais_sans_perte() {
        let dir = temp_dir("langue-inconnue");
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"version":3,"engine":"jar","jar_path":"/tmp/x.jar","theme":"light","zoom":1.2,"language":"de"}"#,
        )
        .unwrap();

        let (config, warning) = load_from(&path);
        assert_eq!(warning, None, "aucune erreur pour une langue inconnue");
        assert_eq!(config.language, Language::Fr);
        assert_eq!(config.engine, EngineKind::Jar);
        assert_eq!(config.jar_path, Some(PathBuf::from("/tmp/x.jar")));
        assert_eq!(config.theme, AppTheme::Light);
        assert_eq!(config.zoom, 1.2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn fichier_v1_et_v2_restent_lisibles_avec_le_theme_et_la_langue() {
        let dir = temp_dir("v1-v2");
        for raw in [
            r#"{"version":1,"engine":"jar","jar_path":"/tmp/x.jar"}"#,
            r#"{"version":2,"engine":"jar","jar_path":"/tmp/x.jar","theme":"light","wrap_mule_syntax":false}"#,
        ] {
            let path = dir.join("config.json");
            std::fs::write(&path, raw).unwrap();
            let (config, warning) = load_from(&path);
            assert_eq!(warning, None, "{raw}");
            assert_eq!(config.version, CONFIG_VERSION);
            assert_eq!(config.language, Language::Fr);
            assert_eq!(config.engine, EngineKind::Jar);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn version_inconnue_donne_les_defauts() {
        let dir = temp_dir("v99");
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"version":99,"engine":"jar"}"#).unwrap();

        let (config, warning) = load_from(&path);
        assert_eq!(config, Config::default());
        assert!(warning.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn taille_logique_independante_du_zoom() {
        assert_eq!(to_logical_points(780.0, 1.0), 780.0);
        assert_eq!(to_logical_points(600.0, 1.3), 780.0);
        assert_eq!(to_logical_points(156.0, 5.0), 780.0);
        assert_eq!(to_logical_points(780.0, f32::NAN), 780.0);
    }

    #[test]
    fn zoom_assaini_a_la_lecture() {
        assert_eq!(sanitize_zoom(0.05), MIN_ZOOM);
        assert_eq!(sanitize_zoom(12.0), MAX_ZOOM);
        assert_eq!(sanitize_zoom(1.04), 1.0);
        assert_eq!(sanitize_zoom(f32::NAN), 1.0);
        assert_eq!(sanitize_zoom(1.34), 1.3);
    }

    #[test]
    fn geometrie_aberrante_refusee() {
        assert_eq!(sanitize_geometry(None), None);
        assert_eq!(
            sanitize_geometry(Some(geometry(0.0, 0.0, 10.0, 10.0))),
            None
        );
        assert_eq!(
            sanitize_geometry(Some(geometry(-10.0, 700.0, 10.0, 10.0))),
            None
        );
        assert_eq!(
            sanitize_geometry(Some(geometry(300.0, 200.0, 10.0, 10.0))),
            None
        );
        // Coordonnée non finie : la position est oubliée, la taille conservée.
        assert_eq!(
            sanitize_geometry(Some(geometry(720.0, 680.0, f32::NAN, 10.0))),
            Some(WindowGeometry {
                width: 720.0,
                height: 680.0,
                x: None,
                y: Some(10.0),
            })
        );
        assert_eq!(
            sanitize_geometry(Some(geometry(720.0, 680.0, f32::INFINITY, 10.0))),
            Some(WindowGeometry {
                width: 720.0,
                height: 680.0,
                x: None,
                y: Some(10.0),
            })
        );
        // Taille seule (Wayland) : conservée, position absente.
        assert_eq!(
            sanitize_geometry(Some(WindowGeometry {
                width: 720.0,
                height: 680.0,
                x: None,
                y: None,
            })),
            Some(WindowGeometry {
                width: 720.0,
                height: 680.0,
                x: None,
                y: None,
            })
        );
        assert_eq!(
            sanitize_geometry(Some(geometry(720.0, 680.0, 120.0, 80.0))),
            Some(geometry(720.0, 680.0, 120.0, 80.0))
        );
    }

    #[test]
    fn theme_bascule_et_se_serialise() {
        assert_eq!(AppTheme::Dark.toggled(), AppTheme::Light);
        assert_eq!(AppTheme::Light.toggled(), AppTheme::Dark);
        assert_eq!(AppTheme::default(), AppTheme::Dark);
        let json = serde_json::to_string(&AppTheme::Light).unwrap();
        assert_eq!(json, "\"light\"");
        assert_eq!(Config::default().theme, AppTheme::Dark);
    }

    #[test]
    fn champs_inconnus_ignores_et_aucune_donnee_sensible() {
        let dir = temp_dir("sensible");
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            r#"{"version":1,"engine":"jar","jar_path":"/tmp/x.jar","cle":"interdite"}"#,
        )
        .unwrap();

        let (config, warning) = load_from(&path);
        assert_eq!(warning, None);
        assert_eq!(config.engine, EngineKind::Jar);

        save_to(&config, &path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("cle"));
        assert!(!written.contains("interdite"));
        assert!(written.contains("jar_path"));
        assert!(written.contains("\"theme\""));
        assert!(written.contains("\"zoom\""));
        assert!(written.contains("\"language\": \"fr\""));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ecriture_atomique_ne_laisse_pas_de_temporaire() {
        let dir = temp_dir("atomique");
        let path = dir.join("config.json");
        save_to(&Config::default(), &path).unwrap();

        let restes: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(restes.is_empty(), "temporaires restants : {restes:?}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
