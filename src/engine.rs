//! Façade commune aux deux moteurs de calcul.
//!
//! L'interface ne connaît que ce module : selon le moteur choisi, l'opération part vers l'implémentation
//! Rust (`crypto.rs`, inchangée) ou vers le JAR officiel (`jar.rs`). Dans les deux cas la valeur rendue est
//! **sans** enrobage Mule ; l'enrobage est appliqué une seule fois, ici, pour ne jamais produire `![[...]]`.

use crate::config::EngineKind;
use crate::crypto::{self, Algorithm, CipherMode, Operation};
use crate::jar::{self, JarCall, JarError};
use std::path::{Path, PathBuf};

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

impl Engine {
    pub fn process(&self, request: &Request) -> Result<String, String> {
        match self.kind {
            EngineKind::Native => crypto::process(
                request.operation,
                request.algorithm,
                request.mode,
                &request.key,
                &request.input,
                request.use_random_iv,
            ),
            EngineKind::Jar => self.process_via_jar(request),
        }
    }

    fn process_via_jar(&self, request: &Request) -> Result<String, String> {
        let jar_path = self.jar_path.as_ref().ok_or_else(|| {
            "Aucun JAR sélectionné : choisissez le fichier secure-properties-tool.jar.".to_string()
        })?;
        if !jar_path.is_file() {
            return Err(JarError::JarNotFound(jar_path.clone()).user_message());
        }
        let java = self.java.as_ref().ok_or_else(|| {
            "Java n'a pas été vérifié : utilisez le bouton « Vérifier » avant de lancer l'opération."
                .to_string()
        })?;

        let call = JarCall {
            jar: jar_path.clone(),
            operation: request.operation,
            algorithm: request.algorithm,
            mode: request.mode,
            key: request.key.clone(),
            value: request.input.clone(),
            use_random_iv: request.use_random_iv,
        };

        jar::execute(java, &call, jar::DEFAULT_TIMEOUT).map_err(|err| err.user_message())
    }

    /// Vérifie la JVM et le JAR ; en cas de succès, mémorise le binaire `java` pour les opérations.
    pub fn verify(&mut self) -> Result<String, String> {
        let jar_path = self
            .jar_path
            .clone()
            .ok_or_else(|| "Aucun JAR sélectionné : choisissez d'abord un fichier.".to_string())?;

        let java = jar::detect_java().ok_or_else(|| JarError::JavaNotFound.user_message())?;
        let version = jar::java_version(&java)
            .ok_or_else(|| "Version de Java illisible : vérifiez l'installation.".to_string())?;

        jar::verify(&java, &jar_path).map_err(|err| err.user_message())?;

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
        assert!(err.contains("Aucun JAR sélectionné"));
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
        assert!(err.contains("Vérifier"));
    }
}
