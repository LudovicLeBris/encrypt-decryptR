//! Réglages persistants de l'application.
//!
//! Le fichier ne contient que le moteur choisi et le chemin du JAR : aucune clé, aucun texte saisi par
//! l'utilisateur n'y est jamais écrit.

use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    pub engine: EngineKind,
    #[serde(default)]
    pub jar_path: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            engine: EngineKind::Native,
            jar_path: None,
        }
    }
}

/// Emplacement du fichier de configuration pour la plateforme courante.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("encrypt-decryptR").join("config.json"))
}

/// Charge la configuration sans jamais échouer : en cas de fichier absent, illisible ou invalide, les
/// valeurs par défaut sont retournées avec un avertissement destiné à l'interface.
pub fn load() -> (Config, Option<String>) {
    match config_path() {
        Some(path) => load_from(&path),
        None => (
            Config::default(),
            Some("Dossier de configuration introuvable : réglages non mémorisés.".to_string()),
        ),
    }
}

pub fn load_from(path: &Path) -> (Config, Option<String>) {
    if !path.exists() {
        return (Config::default(), None);
    }

    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) => {
            return (
                Config::default(),
                Some(format!(
                    "Configuration illisible ({err}) : réglages par défaut."
                )),
            )
        }
    };

    match serde_json::from_str::<Config>(&raw) {
        Ok(config) if config.version == 1 => (config, None),
        Ok(_) => (
            Config::default(),
            Some("Configuration d'une version inconnue : réglages par défaut.".to_string()),
        ),
        Err(err) => (
            Config::default(),
            Some(format!(
                "Configuration invalide ({err}) : réglages par défaut."
            )),
        ),
    }
}

/// Enregistre la configuration de façon atomique : écriture dans un fichier temporaire du même dossier,
/// puis renommage. Un arrêt brutal laisse donc toujours un fichier complet.
pub fn save(config: &Config) -> Result<(), String> {
    let path = config_path().ok_or_else(|| {
        "Dossier de configuration introuvable : réglage non enregistré.".to_string()
    })?;
    save_to(config, &path)
}

pub fn save_to(config: &Config, path: &Path) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| format!("Chemin de configuration invalide : {}", path.display()))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Impossible de créer {dir:?} : {e}"))?;

    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Sérialisation des réglages impossible : {e}"))?;

    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp)
            .map_err(|e| format!("Impossible d'écrire {tmp:?} : {e}"))?;
        file.write_all(json.as_bytes())
            .map_err(|e| format!("Impossible d'écrire {tmp:?} : {e}"))?;
        file.sync_all().ok();
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("Impossible de remplacer {path:?} : {e}"))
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

    #[test]
    fn aller_retour_complet() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.json");
        let config = Config {
            version: 1,
            engine: EngineKind::Jar,
            jar_path: Some(PathBuf::from("/outils/secure-properties-tool.jar")),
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
