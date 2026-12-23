//! Vérification manuelle des mises à jour : comparaison de versions et lecture de la dernière release
//! publiée sur GitHub. Module pur (aucun accès à l'interface) ; l'appel réseau n'a lieu que sur clic
//! explicite de l'utilisateur.

use crate::i18n::Localizable;
use std::fmt;
use std::time::Duration;

/// Dernière release stable du dépôt public (API GitHub, sans authentification).
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/LudovicLeBris/encrypt-decryptR/releases/latest";
/// Base des pages de release, pour reconstruire un lien quand l'API n'en fournit pas.
pub const RELEASES_TAG_URL: &str =
    "https://github.com/LudovicLeBris/encrypt-decryptR/releases/tag/";
/// Dépôt public affiché dans la fenêtre « À propos ».
pub const REPO_URL: &str = "https://github.com/LudovicLeBris/encrypt-decryptR";
/// Délai global de la requête de vérification.
pub const TIMEOUT_SECS: u64 = 8;
/// Taille maximale du corps de réponse accepté (la réponse réelle fait quelques kilo-octets).
const MAX_BODY_BYTES: u64 = 256 * 1024;

/// Erreurs de la vérification de version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// Réseau indisponible ou erreur de transport (détail technique).
    Network(String),
    /// Délai dépassé, en secondes.
    Timeout(u64),
    /// Réponse HTTP non exploitable (`403` a son propre message : quota GitHub).
    HttpStatus(u16),
    /// Corps non JSON ou illisible.
    InvalidJson(String),
    /// Réponse JSON sans `tag_name`.
    MissingTag,
    /// `tag_name` qui n'est pas une version `X.Y.Z`.
    InvalidTag(String),
    /// Le fil de vérification s'est arrêté sans rendre de résultat.
    Interrupted,
}

impl Localizable for UpdateError {
    fn key(&self) -> &'static str {
        match self {
            Self::Network(_) => "error.update.network",
            Self::Timeout(_) => "error.update.timeout",
            Self::HttpStatus(403) => "error.update.rate_limited",
            Self::HttpStatus(_) => "error.update.http_status",
            Self::InvalidJson(_) => "error.update.invalid_json",
            Self::MissingTag => "error.update.missing_tag",
            Self::InvalidTag(_) => "error.update.invalid_tag",
            Self::Interrupted => "error.update.interrupted",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Network(detail) | Self::InvalidJson(detail) => {
                vec![("detail", detail.clone())]
            }
            Self::Timeout(secs) => vec![("secs", secs.to_string())],
            Self::HttpStatus(code) => vec![("code", code.to_string())],
            Self::InvalidTag(tag) => vec![("tag", tag.clone())],
            Self::MissingTag | Self::Interrupted => Vec::new(),
        }
    }
}

/// Version `MAJEUR.MINEUR.CORRECTIF`, avec drapeau pré-release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: bool,
}

impl Version {
    /// Lit `0.4.0`, `v0.4.0`, `0.4.0-rc1`, `0.4.0+build`. La métadonnée `+…` est ignorée, le suffixe
    /// pré-release `-…` rend la version antérieure à la même version sans suffixe. Tout le reste est
    /// refusé (`InvalidTag`).
    pub fn parse(raw: &str) -> Result<Self, UpdateError> {
        let trimmed = raw.trim();
        let invalid = || UpdateError::InvalidTag(trimmed.to_string());
        let without_v = trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed);
        let without_build = match without_v.split_once('+') {
            Some((core, build)) if !build.is_empty() => core,
            Some(_) => return Err(invalid()),
            None => without_v,
        };
        let (core, prerelease) = match without_build.split_once('-') {
            Some((core, suffix)) if !suffix.is_empty() => (core, true),
            Some(_) => return Err(invalid()),
            None => (without_build, false),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(invalid());
        }
        let mut numbers = [0u64; 3];
        for (slot, part) in numbers.iter_mut().zip(&parts) {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            *slot = part.parse::<u64>().map_err(|_| invalid())?;
        }
        Ok(Self {
            major: numbers[0],
            minor: numbers[1],
            patch: numbers[2],
            prerelease,
        })
    }

    /// Strictement plus récente que `other` : comparaison numérique, puis une version sans suffixe
    /// l'emporte sur la même version avec suffixe.
    pub fn is_newer_than(&self, other: &Self) -> bool {
        (self.major, self.minor, self.patch, !self.prerelease)
            > (other.major, other.minor, other.patch, !other.prerelease)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Release lue dans la réponse de l'API GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
    pub html_url: Option<String>,
}

/// Verdict de la vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    UpToDate(Version),
    Newer { version: Version, url: String },
}

/// Lit la réponse JSON de l'API GitHub. Séparé de l'appel réseau pour être testé sur fixtures.
pub fn parse_release(body: &str) -> Result<ReleaseInfo, UpdateError> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|err| UpdateError::InvalidJson(err.to_string()))?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .ok_or(UpdateError::MissingTag)?
        .to_string();
    let version = Version::parse(&tag)?;
    let html_url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_string);
    Ok(ReleaseInfo {
        version,
        tag,
        html_url,
    })
}

/// Interprète une réponse HTTP de l'API : pure, testable sans réseau.
pub fn classify_response(
    current: &Version,
    status: u16,
    body: &str,
) -> Result<UpdateOutcome, UpdateError> {
    if status != 200 {
        return Err(UpdateError::HttpStatus(status));
    }
    let release = parse_release(body)?;
    if release.version.is_newer_than(current) {
        let url = release
            .html_url
            .unwrap_or_else(|| format!("{RELEASES_TAG_URL}{}", release.tag));
        Ok(UpdateOutcome::Newer {
            version: release.version,
            url,
        })
    } else {
        Ok(UpdateOutcome::UpToDate(current.clone()))
    }
}

fn transport_error(err: ureq::Error) -> UpdateError {
    match err {
        ureq::Error::Timeout(_) => UpdateError::Timeout(TIMEOUT_SECS),
        ureq::Error::StatusCode(code) => UpdateError::HttpStatus(code),
        other => UpdateError::Network(other.to_string()),
    }
}

/// Interroge l'API GitHub et rend le verdict par rapport à `current`. À appeler dans un fil de travail.
pub fn check_for_update(current: &Version) -> Result<UpdateOutcome, UpdateError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(TIMEOUT_SECS)))
        .build()
        .into();

    let user_agent = format!("encrypt-decryptR/{}", env!("CARGO_PKG_VERSION"));
    let response = agent
        .get(RELEASES_API_URL)
        .header("User-Agent", &user_agent)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(transport_error)?;

    let status = response.status().as_u16();
    let mut response = response;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY_BYTES)
        .read_to_string()
        .map_err(|err| match err {
            ureq::Error::Timeout(_) => UpdateError::Timeout(TIMEOUT_SECS),
            other => UpdateError::InvalidJson(other.to_string()),
        })?;
    classify_response(current, status, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(raw: &str) -> Version {
        Version::parse(raw).expect("version valide")
    }

    #[test]
    fn analyse_des_versions() {
        assert_eq!(v("0.4.0").to_string(), "0.4.0");
        assert_eq!(v("v0.4.0").to_string(), "0.4.0");
        assert_eq!(v("V1.2.3").to_string(), "1.2.3");
        assert_eq!(v(" 0.4.0 ").to_string(), "0.4.0");
        assert_eq!(v("0.4.0-rc1").to_string(), "0.4.0");
        assert_eq!(v("0.4.10+build.7").to_string(), "0.4.10");
        for mauvais in [
            "", "abc", "1.2", "1.2.3.4", "v", "1..3", "1.2.x", "0.4.0-", "0.4.0+",
        ] {
            assert!(
                matches!(Version::parse(mauvais), Err(UpdateError::InvalidTag(_))),
                "« {mauvais} » aurait dû être refusé"
            );
        }
    }

    #[test]
    fn comparaison_numerique_et_precedence_du_suffixe() {
        assert!(!v("0.4.0").is_newer_than(&v("0.4.0")));
        assert!(v("0.4.1").is_newer_than(&v("0.4.0")));
        assert!(!v("0.3.9").is_newer_than(&v("0.4.0")));
        assert!(v("0.10.0").is_newer_than(&v("0.9.0")));
        assert!(v("1.0.0").is_newer_than(&v("0.99.99")));
        // Une pré-release n'est jamais plus récente que la version nue équivalente.
        assert!(!v("0.4.0-rc1").is_newer_than(&v("0.4.0")));
        assert!(v("0.4.0").is_newer_than(&v("0.4.0-rc1")));
        // Mais une pré-release d'une version supérieure reste plus récente.
        assert!(v("0.5.0-rc1").is_newer_than(&v("0.4.0")));
    }

    #[test]
    fn lecture_d_une_release() {
        let corps = r#"{"tag_name":"v0.4.1","html_url":"https://github.com/x/y/releases/tag/v0.4.1","name":"0.4.1"}"#;
        let release = parse_release(corps).unwrap();
        assert_eq!(release.version, v("0.4.1"));
        assert_eq!(release.tag, "v0.4.1");
        assert_eq!(
            release.html_url.as_deref(),
            Some("https://github.com/x/y/releases/tag/v0.4.1")
        );

        // html_url absente ou non https : ignorée, le lien sera reconstruit.
        let sans_url = parse_release(r#"{"tag_name":"v0.4.1"}"#).unwrap();
        assert_eq!(sans_url.html_url, None);
        let url_http =
            parse_release(r#"{"tag_name":"v0.4.1","html_url":"http://insecure"}"#).unwrap();
        assert_eq!(url_http.html_url, None);

        assert_eq!(parse_release("{}"), Err(UpdateError::MissingTag));
        assert_eq!(
            parse_release(r#"{"tag_name":""}"#),
            Err(UpdateError::MissingTag)
        );
        assert_eq!(
            parse_release(r#"{"tag_name":null}"#),
            Err(UpdateError::MissingTag)
        );
        assert_eq!(
            parse_release(r#"{"tag_name":"nightly"}"#),
            Err(UpdateError::InvalidTag("nightly".to_string()))
        );
        assert!(matches!(
            parse_release("pas du json"),
            Err(UpdateError::InvalidJson(_))
        ));
    }

    #[test]
    fn verdicts_without_reseau() {
        let current = v("0.4.0");
        let nouvelle = r#"{"tag_name":"v0.4.1","html_url":"https://github.com/LudovicLeBris/encrypt-decryptR/releases/tag/v0.4.1"}"#;
        assert_eq!(
            classify_response(&current, 200, nouvelle),
            Ok(UpdateOutcome::Newer {
                version: v("0.4.1"),
                url: "https://github.com/LudovicLeBris/encrypt-decryptR/releases/tag/v0.4.1"
                    .to_string()
            })
        );

        // Sans html_url : lien reconstruit depuis le tag.
        let sans_url = r#"{"tag_name":"v0.4.2"}"#;
        assert_eq!(
            classify_response(&current, 200, sans_url),
            Ok(UpdateOutcome::Newer {
                version: v("0.4.2"),
                url: format!("{RELEASES_TAG_URL}v0.4.2")
            })
        );

        // Même version ou plus ancienne : à jour.
        assert_eq!(
            classify_response(&current, 200, r#"{"tag_name":"v0.4.0"}"#),
            Ok(UpdateOutcome::UpToDate(current.clone()))
        );
        assert_eq!(
            classify_response(&current, 200, r#"{"tag_name":"v0.3.9"}"#),
            Ok(UpdateOutcome::UpToDate(current.clone()))
        );
        // Version courante en pré-release face à la version finale : la finale est proposée.
        assert!(matches!(
            classify_response(&v("0.4.0-rc1"), 200, r#"{"tag_name":"v0.4.0"}"#),
            Ok(UpdateOutcome::Newer { .. })
        ));
        // Une release distante avec suffixe n'est jamais plus récente que la même version nue.
        assert_eq!(
            classify_response(&v("0.4.0"), 200, r#"{"tag_name":"v0.4.0-rc1"}"#),
            Ok(UpdateOutcome::UpToDate(v("0.4.0")))
        );

        assert_eq!(
            classify_response(&current, 403, ""),
            Err(UpdateError::HttpStatus(403))
        );
        assert_eq!(
            classify_response(&current, 404, ""),
            Err(UpdateError::HttpStatus(404))
        );
        assert_eq!(
            classify_response(&current, 500, ""),
            Err(UpdateError::HttpStatus(500))
        );
        // Le statut 403 a son message dédié (quota).
        assert_eq!(
            UpdateError::HttpStatus(403).key(),
            "error.update.rate_limited"
        );
        assert_eq!(
            UpdateError::HttpStatus(500).key(),
            "error.update.http_status"
        );
    }

    #[test]
    fn parametres_des_erreurs() {
        assert_eq!(
            UpdateError::Timeout(8).params(),
            vec![("secs", "8".to_string())]
        );
        assert_eq!(
            UpdateError::InvalidTag("nightly".to_string()).params(),
            vec![("tag", "nightly".to_string())]
        );
        assert_eq!(
            UpdateError::HttpStatus(404).params(),
            vec![("code", "404".to_string())]
        );
        assert!(UpdateError::MissingTag.params().is_empty());
    }

    /// Recette réelle (réseau) : `cargo test verification_reelle -- --ignored --nocapture`.
    #[test]
    #[ignore = "appel réseau réel vers api.github.com"]
    fn verification_reelle_api_github() {
        let courant = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let resultat = check_for_update(&courant);
        println!("verdict pour {courant} : {resultat:?}");
        assert!(resultat.is_ok(), "{resultat:?}");
    }
}
