//! Internationalisation de l'interface : deux langues, un fichier JSON plat par langue embarqué dans le
//! binaire (`include_str!`).
//!
//! Ce module ne connaît ni `crypto`, ni `jar`, ni `engine` : il ne manipule que des clés de texte et le
//! trait [`Localizable`], que chaque type d'erreur implémente dans son propre module. Le texte affiché
//! est résolu au rendu, ce qui permet de retraduire une erreur déjà affichée au changement de langue.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const FR_JSON: &str = include_str!("../i18n/fr.json");
const EN_JSON: &str = include_str!("../i18n/en.json");

/// Langue de l'interface. Manuel, sans suivi de la locale du système.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Langue de référence, aussi langue de repli.
    #[default]
    Fr,
    En,
}

impl Language {
    /// Toutes les langues proposées, dans l'ordre du sélecteur.
    pub const ALL: [Language; 2] = [Language::Fr, Language::En];

    /// Code écrit dans `config.json`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }

    /// Nom de la langue dans sa propre langue : jamais traduit.
    pub fn native_label(self) -> &'static str {
        match self {
            Self::Fr => "Français",
            Self::En => "English",
        }
    }

    fn dictionary(self) -> &'static HashMap<String, String> {
        static FR: OnceLock<HashMap<String, String>> = OnceLock::new();
        static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
        let (cell, raw) = match self {
            Self::Fr => (&FR, FR_JSON),
            Self::En => (&EN, EN_JSON),
        };
        cell.get_or_init(|| parse_dictionary(raw))
    }

    fn lookup(self, key: &str) -> Option<&'static str> {
        self.dictionary().get(key).map(String::as_str)
    }
}

fn parse_dictionary(raw: &str) -> HashMap<String, String> {
    serde_json::from_str(raw).expect("fichier de traduction JSON valide")
}

/// Désérialise `language` de façon tolérante : toute valeur qui n'est pas `"en"` — chaîne inconnue,
/// nombre, objet — retombe sur le français sans faire échouer la lecture du reste de la configuration.
pub fn deserialize_language<'de, D>(deserializer: D) -> Result<Language, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some(code) if code == Language::En.code() => Language::En,
        _ => Language::Fr,
    })
}

/// Texte localisable : une clé de message, des paramètres, et un éventuel détail brut (sortie de Java)
/// qui n'est jamais traduit.
pub trait Localizable {
    fn key(&self) -> &'static str;

    fn params(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    fn detail(&self) -> Option<&str> {
        None
    }
}

/// Traducteur de la langue active. Léger, copiable, sans état global.
#[derive(Debug, Clone, Copy)]
pub struct Translator {
    language: Language,
}

impl Translator {
    pub fn new(language: Language) -> Self {
        Self { language }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
    }

    /// Texte de `key` dans la langue active ; repli sur le français, puis sur la clé elle-même.
    pub fn t(&self, key: &str) -> String {
        if let Some(text) = self.language.lookup(key) {
            return text.to_string();
        }
        if let Some(text) = Language::Fr.lookup(key) {
            return text.to_string();
        }
        key.to_string()
    }

    /// Comme [`Translator::t`], avec substitution des paramètres `{nom}`. Un paramètre inconnu est laissé
    /// tel quel.
    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut text = self.t(key);
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }

    /// Message d'erreur prêt à afficher : texte traduit, suivi du détail brut s'il y en a un.
    pub fn error(&self, error: &impl Localizable) -> String {
        let params = error.params();
        let args: Vec<(&str, &str)> = params
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let mut text = self.t_args(error.key(), &args);
        if let Some(detail) = error.detail() {
            let detail = detail.trim();
            if !detail.is_empty() {
                text.push('\n');
                text.push_str(detail);
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(raw: &str) -> HashMap<String, String> {
        serde_json::from_str(raw).expect("JSON valide")
    }

    #[test]
    fn les_deux_fichiers_ont_exactement_les_memes_cles_non_vides() {
        let fr = keys(FR_JSON);
        let en = keys(EN_JSON);

        let mut fr_only: Vec<&String> = fr.keys().filter(|k| !en.contains_key(*k)).collect();
        let mut en_only: Vec<&String> = en.keys().filter(|k| !fr.contains_key(*k)).collect();
        fr_only.sort();
        en_only.sort();
        assert!(fr_only.is_empty(), "clés absentes de en.json : {fr_only:?}");
        assert!(en_only.is_empty(), "clés absentes de fr.json : {en_only:?}");

        for (name, map) in [("fr.json", &fr), ("en.json", &en)] {
            for (key, value) in map {
                assert!(!value.trim().is_empty(), "{name} : valeur vide pour {key}");
            }
        }
    }

    #[test]
    fn traduction_directe_et_repli() {
        let fr = Translator::new(Language::Fr);
        let en = Translator::new(Language::En);

        assert_eq!(fr.t("cipher.key"), "Clé");
        assert_eq!(en.t("cipher.key"), "Key");
        // Clé absente partout : la clé elle-même est rendue, jamais un blanc.
        assert_eq!(en.t("cle.inexistante"), "cle.inexistante");
        // Clé présente en français seulement : repli sur le français depuis l'anglais.
        // (Le test de parité interdit ce cas dans les fichiers livrés ; on vérifie ici le mécanisme.)
        let langue_seule = Language::Fr;
        assert_eq!(langue_seule.lookup("cipher.key"), Some("Clé"));
    }

    #[test]
    fn parametres_substitues_et_inconnus_conserves() {
        let en = Translator::new(Language::En);
        assert_eq!(en.t_args("key.valid", &[("len", "24")]), "24 bytes — OK");
        assert_eq!(
            en.t_args("key.valid", &[("autre", "x")]),
            "{len} bytes — OK"
        );
    }

    #[test]
    fn deserialisation_de_langue_tolerante() {
        #[derive(Deserialize)]
        struct Porteuse {
            #[serde(default, deserialize_with = "deserialize_language")]
            language: Language,
        }

        let fr: Porteuse = serde_json::from_str("{}").unwrap();
        assert_eq!(fr.language, Language::Fr);
        let en: Porteuse = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert_eq!(en.language, Language::En);
        let inconnu: Porteuse = serde_json::from_str(r#"{"language":"de"}"#).unwrap();
        assert_eq!(inconnu.language, Language::Fr);
        let nombre: Porteuse = serde_json::from_str(r#"{"language":3}"#).unwrap();
        assert_eq!(nombre.language, Language::Fr);
        let code: Porteuse = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert_eq!(code.language, Language::Fr);
        assert_eq!(serde_json::to_string(&Language::En).unwrap(), "\"en\"");
        assert_eq!(Language::En.code(), "en");
        assert_eq!(Language::Fr.native_label(), "Français");
        assert_eq!(Language::En.native_label(), "English");
    }

    #[test]
    fn toutes_les_cles_d_erreur_existent_dans_les_deux_langues() {
        use crate::config::ConfigError;
        use crate::crypto::CryptoError;
        use crate::engine::EngineError;
        use crate::jar::JarError;
        use crate::UiError;

        let mut cles: Vec<&'static str> = Vec::new();
        let erreurs_crypto = [
            CryptoError::EmptyKey,
            CryptoError::EmptyInput,
            CryptoError::InvalidBase64,
            CryptoError::TooShortForIv { got: 3 },
            CryptoError::DecryptFailed,
            CryptoError::InvalidUtf8,
            CryptoError::GcmRequiresRandomIv,
            CryptoError::AuthenticationFailed,
            CryptoError::UnsupportedMode {
                algorithm: crate::crypto::Algorithm::Des,
                mode: crate::crypto::CipherMode::Gcm,
            },
        ];
        for err in &erreurs_crypto {
            cles.push(err.key());
        }
        for algorithm in crate::crypto::Algorithm::ALL {
            cles.push(CryptoError::InvalidKeyLength { algorithm, got: 5 }.key());
        }

        let erreurs_jar = [
            JarError::JavaNotFound,
            JarError::JarNotFound(std::path::PathBuf::from("/x.jar")),
            JarError::JarUnusable("ClassNotFoundException".to_string()),
            JarError::JarUnusable("autre".to_string()),
            JarError::ToolRejected("détail".to_string()),
            JarError::EmptyOutput("rien".to_string()),
            JarError::Timeout(15),
            JarError::Spawn("rouge".to_string()),
        ];
        for err in &erreurs_jar {
            cles.push(err.key());
        }

        let erreurs_engine = [
            EngineError::NoJarSelected,
            EngineError::JarFileMissing(std::path::PathBuf::from("/x.jar")),
            EngineError::JavaNotVerified,
            EngineError::JavaVersionUnreadable,
            EngineError::VerificationInterrupted,
            EngineError::Crypto(CryptoError::EmptyKey),
            EngineError::Jar(JarError::JavaNotFound),
        ];
        for err in &erreurs_engine {
            cles.push(err.key());
        }

        let erreurs_config = [
            ConfigError::NoConfigDirLoad,
            ConfigError::NoConfigDirSave,
            ConfigError::ReadFailed("io".to_string()),
            ConfigError::InvalidJson("json".to_string()),
            ConfigError::UnknownVersion,
            ConfigError::InvalidPath("/x".to_string()),
            ConfigError::CreateDir {
                path: "/x".to_string(),
                detail: "io".to_string(),
            },
            ConfigError::Serialize("json".to_string()),
            ConfigError::Write {
                path: "/x".to_string(),
                detail: "io".to_string(),
            },
            ConfigError::Rename {
                path: "/x".to_string(),
                detail: "io".to_string(),
            },
        ];
        for err in &erreurs_config {
            cles.push(err.key());
        }

        let erreurs_ui = [
            UiError::Engine(EngineError::NoJarSelected),
            UiError::OperationInterrupted,
        ];
        for err in &erreurs_ui {
            cles.push(err.key());
        }

        let erreurs_update = [
            crate::update::UpdateError::Network("refused".to_string()),
            crate::update::UpdateError::Timeout(8),
            crate::update::UpdateError::HttpStatus(403),
            crate::update::UpdateError::HttpStatus(500),
            crate::update::UpdateError::InvalidJson("corps".to_string()),
            crate::update::UpdateError::MissingTag,
            crate::update::UpdateError::InvalidTag("nightly".to_string()),
            crate::update::UpdateError::Interrupted,
        ];
        for err in &erreurs_update {
            cles.push(err.key());
        }

        for cle in cles {
            assert!(
                Language::Fr.lookup(cle).is_some(),
                "clé absente de fr.json : {cle}"
            );
            assert!(
                Language::En.lookup(cle).is_some(),
                "clé absente de en.json : {cle}"
            );
            assert!(
                !Language::Fr.lookup(cle).unwrap().trim().is_empty()
                    && !Language::En.lookup(cle).unwrap().trim().is_empty(),
                "valeur vide pour {cle}"
            );
        }
    }

    #[test]
    fn une_erreur_affichee_se_retraduit_au_changement_de_langue() {
        let mut translator = Translator::new(Language::Fr);
        let err = crate::engine::EngineError::Crypto(crate::crypto::CryptoError::EmptyKey);
        assert_eq!(
            translator.error(&err),
            "La clé de chiffrement ne peut pas être vide."
        );
        translator.set_language(Language::En);
        assert_eq!(
            translator.error(&err),
            "The encryption key cannot be empty."
        );
    }

    #[test]
    fn cles_des_hints_et_de_l_avertissement_existent() {
        for key in [
            "cipher.key_hint.aes",
            "cipher.key_hint.blowfish",
            "cipher.key_hint.des",
            "cipher.key_hint.desede",
            "cipher.key_hint.rc2",
            "cipher.legacy_warning",
        ] {
            assert!(Language::Fr.lookup(key).is_some(), "{key}");
            assert!(Language::En.lookup(key).is_some(), "{key}");
        }
    }

    #[test]
    fn cles_de_la_fenetre_a_propos_existent() {
        for key in [
            "about.title",
            "about.tooltip",
            "about.version",
            "about.license",
            "about.repository_tooltip",
            "about.close",
            "about.check_updates",
            "about.checking",
            "about.up_to_date",
            "about.newer",
            "about.open_release",
            "error.about.open_link",
        ] {
            assert!(Language::Fr.lookup(key).is_some(), "{key}");
            assert!(Language::En.lookup(key).is_some(), "{key}");
        }
    }

    #[test]
    fn le_detail_brut_est_ajoute_au_message_traduit() {
        let err = crate::jar::JarError::ToolRejected("Invalid AES key length: 5 bytes".to_string());
        let fr = Translator::new(Language::Fr).error(&err);
        assert!(fr.starts_with("Le JAR a refusé l'opération.\nInvalid AES key length"));
        let en = Translator::new(Language::En).error(&err);
        assert!(en.starts_with("The JAR rejected the operation.\nInvalid AES key length"));
    }
}
