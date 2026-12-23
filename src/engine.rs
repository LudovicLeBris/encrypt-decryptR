//! Façade commune aux deux moteurs de calcul.
//!
//! L'interface ne connaît que ce module : selon le moteur choisi, l'opération part vers l'implémentation
//! Rust (`crypto.rs`, inchangée) ou vers le JAR officiel (`jar.rs`). Dans les deux cas la valeur rendue est
//! **sans** enrobage Mule ; l'enrobage est appliqué une seule fois, ici, pour ne jamais produire `![[...]]`.

use crate::config::EngineKind;
use crate::crypto::{self, Algorithm, CipherMode, CryptoError, Operation};
use crate::i18n::Localizable;
use crate::jar::{self, JarCall, JarError};
use std::path::{Path, PathBuf};

/// Erreurs de la façade des moteurs : erreurs propres au mode JAR et erreurs des modules sous-jacents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    NoJarSelected,
    JarFileMissing(PathBuf),
    JavaNotVerified,
    JavaVersionUnreadable,
    /// Le fil de vérification s'est arrêté sans rendre de résultat.
    VerificationInterrupted,
    Crypto(CryptoError),
    Jar(JarError),
}

impl From<CryptoError> for EngineError {
    fn from(error: CryptoError) -> Self {
        Self::Crypto(error)
    }
}

impl From<JarError> for EngineError {
    fn from(error: JarError) -> Self {
        Self::Jar(error)
    }
}

impl Localizable for EngineError {
    fn key(&self) -> &'static str {
        match self {
            Self::NoJarSelected => "error.engine.no_jar_selected",
            Self::JarFileMissing(_) => "error.engine.jar_file_missing",
            Self::JavaNotVerified => "error.engine.java_not_verified",
            Self::JavaVersionUnreadable => "error.engine.java_version_unreadable",
            Self::VerificationInterrupted => "error.ui.verification_interrupted",
            Self::Crypto(error) => error.key(),
            Self::Jar(error) => error.key(),
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::JarFileMissing(path) => vec![("path", path.display().to_string())],
            Self::Crypto(error) => error.params(),
            Self::Jar(error) => error.params(),
            _ => Vec::new(),
        }
    }

    fn detail(&self) -> Option<&str> {
        match self {
            Self::Crypto(error) => error.detail(),
            Self::Jar(error) => error.detail(),
            _ => None,
        }
    }
}

/// Paramètres d'une opération, indépendants du moteur.
#[derive(Debug, Clone)]
pub struct Request {
    pub operation: Operation,
    pub algorithm: Algorithm,
    pub mode: CipherMode,
    pub key: String,
    pub input: String,
    pub use_random_iv: bool,
}

/// Moteur sélectionné et les éléments dont il dépend.
#[derive(Debug, Clone, Default)]
pub struct Engine {
    pub kind: EngineKind,
    pub jar_path: Option<PathBuf>,
    /// Binaire `java` résolu lors de la vérification ; absent tant que la vérification n'a pas réussi.
    pub java: Option<PathBuf>,
}

/// Applique la règle du Random IV (GCM toujours aléatoire, ECB jamais) à une requête, une fois pour
/// les deux moteurs, sans toucher au réglage mémorisé par l'utilisateur.
fn normalized_request(request: &Request) -> Request {
    Request {
        use_random_iv: crypto::effective_random_iv(
            request.algorithm,
            request.mode,
            request.use_random_iv,
        ),
        ..request.clone()
    }
}

impl Engine {
    pub fn process(&self, request: &Request) -> Result<String, EngineError> {
        let request = normalized_request(request);
        match self.kind {
            EngineKind::Native => crypto::process(
                request.operation,
                request.algorithm,
                request.mode,
                &request.key,
                &request.input,
                request.use_random_iv,
            )
            .map_err(EngineError::from),
            EngineKind::Jar => self.process_via_jar(&request),
        }
    }

    fn process_via_jar(&self, request: &Request) -> Result<String, EngineError> {
        let jar_path = self.jar_path.as_ref().ok_or(EngineError::NoJarSelected)?;
        if !jar_path.is_file() {
            return Err(EngineError::JarFileMissing(jar_path.clone()));
        }
        let java = self.java.as_ref().ok_or(EngineError::JavaNotVerified)?;

        let call = JarCall {
            jar: jar_path.clone(),
            operation: request.operation,
            algorithm: request.algorithm,
            mode: request.mode,
            key: request.key.clone(),
            value: request.input.clone(),
            use_random_iv: request.use_random_iv,
        };

        jar::execute(java, &call, jar::DEFAULT_TIMEOUT).map_err(EngineError::from)
    }

    /// Vérifie la JVM et le JAR ; en cas de succès, mémorise le binaire `java` pour les opérations.
    pub fn verify(&mut self) -> Result<String, EngineError> {
        let jar_path = self.jar_path.clone().ok_or(EngineError::NoJarSelected)?;

        let java = jar::detect_java().ok_or(JarError::JavaNotFound)?;
        let version = jar::java_version(&java).ok_or(EngineError::JavaVersionUnreadable)?;

        jar::verify(&java, &jar_path)?;

        self.java = Some(java);
        Ok(version)
    }
}

/// Applique l'enrobage Mule au résultat, au plus une fois.
pub fn wrap_for_display(operation: Operation, wrap: bool, value: &str) -> String {
    if operation == Operation::Encrypt && wrap {
        format!("![{}]", jar::strip_wrapping(value))
    } else {
        value.to_string()
    }
}

/// Chemin de JAR utilisable : le fichier doit exister.
pub fn jar_is_usable(path: Option<&Path>) -> bool {
    path.map(Path::is_file).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn native_engine() -> Engine {
        Engine {
            kind: EngineKind::Native,
            jar_path: None,
            java: None,
        }
    }

    fn request(operation: Operation, key: &str, input: &str, random_iv: bool) -> Request {
        Request {
            operation,
            algorithm: Algorithm::Aes,
            mode: CipherMode::Cbc,
            key: key.to_string(),
            input: input.to_string(),
            use_random_iv: random_iv,
        }
    }

    #[test]
    fn moteur_interne_non_regresse_sur_les_vecteurs_de_reference() {
        let engine = native_engine();
        let vecteurs = [
            ("1234567890123456", "secret", "gmhxU9Ir4kk8AGO/NHD3cQ=="),
            (
                "123456789012345678901234",
                "mule secure properties",
                "Lz2HW7Xxxioes6WJRbcY6Sa6m5Q5qUDpsA3iQwn48aY=",
            ),
            (
                "12345678901234567890123456789012",
                "mule secure properties",
                "ZPt8wxFAJAjc/Mu+IIpwGBfG27DdqbPTyopCq7Chcls=",
            ),
        ];

        for (key, plain, expected) in vecteurs {
            let chiffre = engine
                .process(&request(Operation::Encrypt, key, plain, false))
                .expect("chiffrement");
            assert_eq!(chiffre, expected);

            let dechiffre = engine
                .process(&request(Operation::Decrypt, key, &chiffre, false))
                .expect("déchiffrement");
            assert_eq!(dechiffre, plain);
        }
    }

    #[test]
    fn enrobage_applique_au_plus_une_fois() {
        assert_eq!(
            wrap_for_display(Operation::Encrypt, true, "abc="),
            "![abc=]"
        );
        assert_eq!(
            wrap_for_display(Operation::Encrypt, true, "![abc=]"),
            "![abc=]"
        );
        assert_eq!(
            wrap_for_display(Operation::Encrypt, false, "![abc=]"),
            "![abc=]"
        );
        assert_eq!(wrap_for_display(Operation::Decrypt, true, "clair"), "clair");
    }

    #[test]
    fn mode_jar_sans_jar_selectionne_refuse_l_operation() {
        let engine = Engine {
            kind: EngineKind::Jar,
            jar_path: None,
            java: None,
        };
        let err = engine
            .process(&request(
                Operation::Encrypt,
                "1234567890123456",
                "secret",
                false,
            ))
            .unwrap_err();
        assert_eq!(err, EngineError::NoJarSelected);
    }

    #[test]
    fn random_iv_normalise_avant_les_deux_moteurs() {
        let avec = Request {
            operation: Operation::Encrypt,
            algorithm: Algorithm::Aes,
            mode: CipherMode::Gcm,
            key: "1234567890123456".to_string(),
            input: "secret".to_string(),
            use_random_iv: false,
        };
        assert!(normalized_request(&avec).use_random_iv);

        let ecb = Request {
            mode: CipherMode::Ecb,
            use_random_iv: true,
            ..avec.clone()
        };
        assert!(!normalized_request(&ecb).use_random_iv);

        let cbc = Request {
            mode: CipherMode::Cbc,
            use_random_iv: true,
            ..avec.clone()
        };
        assert!(normalized_request(&cbc).use_random_iv);

        let cbc_sans = Request {
            mode: CipherMode::Cbc,
            use_random_iv: false,
            ..avec
        };
        assert!(!normalized_request(&cbc_sans).use_random_iv);
    }

    #[test]
    fn mode_jar_sans_verification_refuse_l_operation() {
        // Un fichier existant mais non vérifié : c'est l'état « Java pas encore vérifié » qui doit parler.
        let existant = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let engine = Engine {
            kind: EngineKind::Jar,
            jar_path: Some(existant),
            java: None,
        };
        let err = engine
            .process(&request(
                Operation::Encrypt,
                "1234567890123456",
                "secret",
                false,
            ))
            .unwrap_err();
        assert_eq!(err, EngineError::JavaNotVerified);
    }
}
