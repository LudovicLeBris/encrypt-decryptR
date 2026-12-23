//! Appel du JAR officiel MuleSoft (`secure-properties-tool.jar`) via une JVM locale.
//!
//! Grammaire réelle, relevée sur le fichier livré :
//!
//! ```text
//! java -cp <jar> com.mulesoft.tools.SecurePropertiesTool \
//!      string <encrypt|decrypt> <ALGORITHME> <MODE> <clé> <valeur> [--use-random-iv]
//! ```
//!
//! L'algorithme et le mode sont des noms d'énumération Java, sensibles à la casse (`AES`, `CBC`) : un
//! libellé d'interface en minuscules est refusé par le JAR. Le chiffrement rend un base64 nu ; le
//! déchiffrement n'accepte pas l'enrobage `![...]`, qui doit donc être retiré avant l'appel.

use crate::crypto::{Algorithm, CipherMode, Operation};
use crate::i18n::Localizable;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Classe principale du JAR officiel.
pub const MAIN_CLASS: &str = "com.mulesoft.tools.SecurePropertiesTool";

/// Délai au-delà duquel une JVM est considérée comme bloquée et interrompue.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

/// Retire le préfixe « verbeux » que Windows ajoute aux chemins canoniques (`\\?\C:\…`,
/// `\\?\UNC\serveur\partage`).
///
/// Java ne sait pas lire ces chemins dans un classpath : le JAR n'est alors pas chargé et la JVM répond
/// « Could not find or load main class … ClassNotFoundException », ce qui laisse croire à un fichier
/// invalide alors qu'il est parfaitement utilisable.
pub fn normalize_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    trimmed.to_string()
}

/// Même normalisation, pour un chemin déjà typé.
pub fn normalize_jar_path(path: &Path) -> PathBuf {
    PathBuf::from(normalize_path(&path.to_string_lossy()))
}

/// Une invocation du JAR, décrite indépendamment de son exécution (donc testable sans JVM).
#[derive(Debug, Clone)]
pub struct JarCall {
    pub jar: PathBuf,
    pub operation: Operation,
    pub algorithm: Algorithm,
    pub mode: CipherMode,
    pub key: String,
    pub value: String,
    pub use_random_iv: bool,
}

/// Erreurs d'exécution du moteur JAR. Chaque variante porte une clé de message (voir
/// [`Localizable`]) ; `detail()` rend la sortie brute de Java pour l'affichage, sans jamais inclure la
/// clé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JarError {
    JavaNotFound,
    JarNotFound(PathBuf),
    JarUnusable(String),
    ToolRejected(String),
    EmptyOutput(String),
    Timeout(u64),
    Spawn(String),
}

impl JarError {
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::JarUnusable(detail) | Self::ToolRejected(detail) | Self::EmptyOutput(detail) => {
                let detail = detail.trim();
                (!detail.is_empty()).then_some(detail)
            }
            Self::Spawn(detail) => Some(detail.as_str()),
            _ => None,
        }
    }
}

impl Localizable for JarError {
    fn key(&self) -> &'static str {
        match self {
            Self::JavaNotFound => "error.jar.java_not_found",
            Self::JarNotFound(_) => "error.jar.not_found",
            Self::JarUnusable(detail) => {
                if detail.contains("ClassNotFoundException")
                    || detail.contains("Could not find or load main class")
                {
                    "error.jar.unusable_class"
                } else {
                    "error.jar.unusable_generic"
                }
            }
            Self::ToolRejected(_) => "error.jar.rejected",
            Self::EmptyOutput(_) => "error.jar.empty_output",
            Self::Timeout(_) => "error.jar.timeout",
            Self::Spawn(_) => "error.jar.spawn",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::JarNotFound(path) => vec![("path", path.display().to_string())],
            Self::Timeout(secs) => vec![("secs", secs.to_string())],
            _ => Vec::new(),
        }
    }

    fn detail(&self) -> Option<&str> {
        JarError::detail(self)
    }
}

/// Nom d'énumération Java attendu par le JAR pour un algorithme d'interface.
pub fn algorithm_name(algorithm: Algorithm) -> &'static str {
    algorithm.name()
}

/// Nom d'énumération Java attendu par le JAR pour un mode d'interface.
pub fn mode_name(mode: CipherMode) -> &'static str {
    mode.name()
}

pub fn operation_name(operation: Operation) -> &'static str {
    match operation {
        Operation::Encrypt => "encrypt",
        Operation::Decrypt => "decrypt",
    }
}

/// Retire `trim()` puis l'enrobage Mule `![...]`. Le JAR refuse l'enrobage au déchiffrement.
pub fn strip_wrapping(value: &str) -> &str {
    let trimmed = value.trim();
    match trimmed
        .strip_prefix("![")
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some(inner) => inner.trim(),
        None => trimmed,
    }
}

/// Arguments complets passés à `java` (tout ce qui suit le binaire).
pub fn build_args(call: &JarCall) -> Vec<OsString> {
    let value = match call.operation {
        Operation::Encrypt => call.value.clone(),
        Operation::Decrypt => strip_wrapping(&call.value).to_string(),
    };

    let mut args: Vec<OsString> = vec![
        "-cp".into(),
        call.jar.clone().into_os_string(),
        MAIN_CLASS.into(),
        "string".into(),
        operation_name(call.operation).into(),
        algorithm_name(call.algorithm).into(),
        mode_name(call.mode).into(),
        call.key.clone().into(),
        value.into(),
    ];

    if call.use_random_iv {
        args.push("--use-random-iv".into());
    }

    args
}

/// Extrait la valeur utile de stdout : dernière ligne non vide, sans enrobage éventuel.
pub fn normalize_stdout(raw: &str) -> Option<String> {
    raw.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| strip_wrapping(line).to_string())
        .filter(|line| !line.is_empty())
}

/// Exécute le JAR et rend la valeur produite (sans enrobage).
pub fn execute(java: &Path, call: &JarCall, timeout: Duration) -> Result<String, JarError> {
    if !call.jar.is_file() {
        return Err(JarError::JarNotFound(call.jar.clone()));
    }

    let mut command = Command::new(java);
    command
        .args(build_args(call))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Sous Windows, une application graphique lancerait sinon une console noire par appel.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }

    let mut child = command
        .spawn()
        .map_err(|err| JarError::Spawn(err.to_string()))?;

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(JarError::Timeout(timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(JarError::Spawn(err.to_string())),
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|err| JarError::Spawn(err.to_string()))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    classify(output.status.success(), &stdout, &stderr)
}

/// Interprète le résultat d'une exécution. Séparée de `execute` pour être testable sans JVM.
pub fn classify(success: bool, stdout: &str, stderr: &str) -> Result<String, JarError> {
    if success {
        return normalize_stdout(stdout)
            .ok_or_else(|| JarError::EmptyOutput(format!("stdout : {stdout}\nstderr : {stderr}")));
    }

    let detail = format!("stdout : {}\nstderr : {}", stdout.trim(), stderr.trim());

    if stderr.contains("ClassNotFoundException")
        || stderr.contains("Could not find or load main class")
    {
        return Err(JarError::JarUnusable(detail));
    }

    Err(JarError::ToolRejected(detail))
}

// ---------------------------------------------------------------------------------------------
// Détection de la JVM et vérification du JAR
// ---------------------------------------------------------------------------------------------

fn java_executables() -> [&'static str; 2] {
    if cfg!(windows) {
        ["java.exe", "java"]
    } else {
        ["java", "java.exe"]
    }
}

/// Cherche un `java` exécutable : d'abord dans le `PATH`, puis dans `JAVA_HOME`.
pub fn detect_java() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in java_executables() {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }

    if let Some(home) = std::env::var_os("JAVA_HOME") {
        for name in java_executables() {
            let candidate = PathBuf::from(&home).join("bin").join(name);
            if candidate.is_file() {
                candidates.push(candidate);
            }
        }
    }

    candidates
        .into_iter()
        .find(|candidate| java_version(candidate).is_some())
}

/// Version de la JVM, lue sur la première ligne de `java -version` (émise sur stderr).
pub fn java_version(java: &Path) -> Option<String> {
    let output = Command::new(java)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_java_version(&stderr)
}

/// Extrait `17.0.21.1` de `openjdk version "17.0.21.1" 2026-11-17`.
pub fn parse_java_version(raw: &str) -> Option<String> {
    let first_line = raw.lines().next()?;
    let start = first_line.find('"')? + 1;
    let end = first_line[start..].find('"')? + start;
    let version = &first_line[start..end];
    (!version.is_empty()).then(|| version.to_string())
}

/// Vérifie que le JAR est exploitable : un appel sans argument doit produire l'aide du JAR.
pub fn verify(java: &Path, jar: &Path) -> Result<(), JarError> {
    let jar = &normalize_jar_path(jar);
    if !jar.is_file() {
        return Err(JarError::JarNotFound(jar.to_path_buf()));
    }

    let mut command = Command::new(java);
    command
        .arg("-cp")
        .arg(jar)
        .arg(MAIN_CLASS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }

    let output = command
        .spawn()
        .and_then(|child| child.wait_with_output())
        .map_err(|err| JarError::Spawn(err.to_string()))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if stdout.contains("Usage:") || stderr.contains("Usage:") {
        return Ok(());
    }

    Err(JarError::JarUnusable(format!(
        "stdout : {}\nstderr : {}",
        stdout.trim(),
        stderr.trim()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Translator;

    fn call(operation: Operation, value: &str, random_iv: bool) -> JarCall {
        JarCall {
            jar: PathBuf::from("/outils/secure properties tool.jar"),
            operation,
            algorithm: Algorithm::Aes,
            mode: CipherMode::Cbc,
            key: "1234567890123456".to_string(),
            value: value.to_string(),
            use_random_iv: random_iv,
        }
    }

    fn args_as_strings(call: &JarCall) -> Vec<String> {
        build_args(call)
            .into_iter()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect()
    }

    #[test]
    fn arguments_dans_l_ordre_attendu_par_le_jar() {
        let args = args_as_strings(&call(Operation::Encrypt, "secret", false));
        assert_eq!(
            args,
            vec![
                "-cp",
                "/outils/secure properties tool.jar",
                MAIN_CLASS,
                "string",
                "encrypt",
                "AES",
                "CBC",
                "1234567890123456",
                "secret",
            ]
        );
    }

    #[test]
    fn algorithme_en_majuscules_car_le_jar_refuse_les_minuscules() {
        let args = args_as_strings(&call(Operation::Decrypt, "ZGVjaWZmaQ==", false));
        assert_eq!(args[5], "AES");
        assert_eq!(args[6], "CBC");
    }

    #[test]
    fn random_iv_ajoute_en_derniere_position() {
        let args = args_as_strings(&call(Operation::Encrypt, "secret", true));
        assert_eq!(args.last().unwrap(), "--use-random-iv");
        assert_eq!(args.len(), 10);

        let sans = args_as_strings(&call(Operation::Encrypt, "secret", false));
        assert_eq!(sans.len(), 9);
    }

    #[test]
    fn enrobage_retire_avant_dechiffrement_car_le_jar_le_refuse() {
        let args = args_as_strings(&call(Operation::Decrypt, "  ![ZGVjaWZmaQ==]  ", false));
        assert_eq!(args.last().unwrap(), "ZGVjaWZmaQ==");
    }

    #[test]
    fn enrobage_conserve_au_chiffrement_qui_n_en_produit_jamais() {
        let args = args_as_strings(&call(Operation::Encrypt, "![abc]", false));
        assert_eq!(args.last().unwrap(), "![abc]");
    }

    #[test]
    fn valeurs_hostiles_transmises_intactes() {
        let hostile = "mot de passe: éàü ! $HOME \" ' ; | & > <";
        let args = args_as_strings(&call(Operation::Encrypt, hostile, false));
        assert_eq!(args.last().unwrap(), hostile);
        // Aucun argument n'est interprété : la liste reste de taille fixe, pas de découpage.
        assert_eq!(args.len(), 9);
    }

    #[test]
    fn prefixe_verbeux_windows_retire() {
        assert_eq!(
            normalize_path(r"\\?\C:\Users\cocol\Downloads\secure-properties-tool.jar"),
            r"C:\Users\cocol\Downloads\secure-properties-tool.jar"
        );
        assert_eq!(
            normalize_path(r"\\?\UNC\serveur\partage\outils\secure-properties-tool.jar"),
            r"\\serveur\partage\outils\secure-properties-tool.jar"
        );
        // Chemin sans préfixe : inchangé, y compris les espaces encadrants.
        assert_eq!(
            normalize_path("  /outils/secure properties tool.jar "),
            "/outils/secure properties tool.jar"
        );
        assert_eq!(normalize_path(r"C:\outils\tool.jar"), r"C:\outils\tool.jar");
    }

    #[test]
    fn normalisation_sortie_nue() {
        assert_eq!(
            normalize_stdout("gmhxU9Ir4kk8AGO/NHD3cQ==\n"),
            Some("gmhxU9Ir4kk8AGO/NHD3cQ==".to_string())
        );
    }

    #[test]
    fn normalisation_sortie_entouree_et_bruitee() {
        assert_eq!(
            normalize_stdout("Picked up JAVA_TOOL_OPTIONS\n\n  ![abc=]  \n"),
            Some("abc=".to_string())
        );
    }

    #[test]
    fn normalisation_sortie_vide() {
        assert_eq!(normalize_stdout("  \n\n "), None);
        assert_eq!(normalize_stdout(""), None);
    }

    #[test]
    fn erreur_metier_remontee_avec_sa_sortie_brute() {
        let result = classify(false, "", "Invalid AES key length: 5 bytes\n");
        match result {
            Err(JarError::ToolRejected(detail)) => {
                assert!(detail.contains("Invalid AES key length"));
            }
            other => panic!("attendu ToolRejected, obtenu {other:?}"),
        }
    }

    #[test]
    fn jar_invalide_distingue_de_l_erreur_metier() {
        let stderr = "Error: Could not find or load main class com.mulesoft.tools.SecurePropertiesTool\nCaused by: java.lang.ClassNotFoundException: com.mulesoft.tools.SecurePropertiesTool";
        let result = classify(false, "", stderr);
        assert!(matches!(result, Err(JarError::JarUnusable(_))));

        let err = result.unwrap_err();
        assert_eq!(err.key(), "error.jar.unusable_class");
        let message = Translator::new(crate::i18n::Language::Fr).error(&err);
        assert!(message.contains("SecurePropertiesTool"));
        assert!(message.contains("secure-properties-tool.jar"));
    }

    #[test]
    fn succes_sans_valeur_signale_une_sortie_vide() {
        let result = classify(true, "   \n", "");
        assert!(matches!(result, Err(JarError::EmptyOutput(_))));
    }

    #[test]
    fn message_utilisateur_contient_traduction_et_detail() {
        let err = JarError::ToolRejected("Invalid AES key length: 5 bytes".to_string());
        let message = Translator::new(crate::i18n::Language::Fr).error(&err);
        assert!(message.starts_with("Le JAR a refusé l'opération."));
        assert!(message.contains("Invalid AES key length: 5 bytes"));
        let message_en = Translator::new(crate::i18n::Language::En).error(&err);
        assert!(message_en.starts_with("The JAR rejected the operation."));
    }

    #[test]
    fn noms_java_des_algorithmes_et_des_modes() {
        for algorithm in Algorithm::ALL {
            let nom = algorithm_name(algorithm);
            assert!(
                matches!(nom, "AES" | "Blowfish" | "DES" | "DESede" | "RC2"),
                "{nom}"
            );
        }
        for mode in [
            CipherMode::Cbc,
            CipherMode::Cfb,
            CipherMode::Ecb,
            CipherMode::Ofb,
            CipherMode::Gcm,
        ] {
            let nom = mode_name(mode);
            assert!(
                matches!(nom, "CBC" | "CFB" | "ECB" | "OFB" | "GCM"),
                "{nom}"
            );
        }
        assert_eq!(algorithm_name(Algorithm::Desede), "DESede");
        assert_eq!(mode_name(CipherMode::Ofb), "OFB");
    }

    #[test]
    fn arguments_avec_les_nouveaux_algorithmes_et_modes() {
        let mut appel = call(Operation::Encrypt, "secret", false);
        appel.algorithm = Algorithm::Blowfish;
        appel.mode = CipherMode::Cfb;
        let args = build_args(&appel);
        let texte: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        assert!(texte.contains(&"Blowfish".to_string()));
        assert!(texte.contains(&"CFB".to_string()));

        appel.algorithm = Algorithm::Aes;
        appel.mode = CipherMode::Gcm;
        appel.use_random_iv = true;
        let args = build_args(&appel);
        assert!(args.iter().any(|a| a == "--use-random-iv"));
    }

    #[test]
    fn version_java_extraite_de_la_premiere_ligne() {
        let raw = "openjdk version \"17.0.21.1\" 2026-11-17\nOpenJDK Runtime Environment";
        assert_eq!(parse_java_version(raw), Some("17.0.21.1".to_string()));
        assert_eq!(parse_java_version("bruit sans guillemets"), None);
    }

    #[test]
    fn jar_absent_detecte_avant_tout_lancement() {
        let java = PathBuf::from("/usr/bin/java");
        let result = execute(
            &java,
            &call(Operation::Encrypt, "secret", false),
            DEFAULT_TIMEOUT,
        );
        assert!(matches!(result, Err(JarError::JarNotFound(_))));
    }
}
