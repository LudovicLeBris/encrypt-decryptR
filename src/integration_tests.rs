//! Tests d'intégration du moteur JAR, exécutés contre le `secure-properties-tool.jar` réel.
//!
//! Ils ne s'exécutent que si la variable `MULESOFT_JAR` pointe vers un fichier existant **et** qu'un
//! binaire `java` est trouvé dans le PATH. Sinon le test s'annonce `SKIP` et réussit : la suite reste
//! verte sur une machine sans JVM, sans masquer un échec réel quand l'environnement est présent.
//!
//! ```bash
//! PATH=/home/llb/.hermes/tools/jre-17/bin:$PATH \
//! MULESOFT_JAR=/home/llb/projets/secure-properties-tool.jar \
//! cargo test integration -- --nocapture
//! ```

use crate::config::EngineKind;
use crate::crypto::{Algorithm, CipherMode, Operation};
use crate::engine::{Engine, EngineError, Request};
use crate::jar::JarError;
use std::path::PathBuf;

/// Environnement de test, ou `None` quand la machine ne permet pas de l'exécuter.
fn setup(test_name: &str) -> Option<(PathBuf, PathBuf)> {
    let jar = match std::env::var_os("MULESOFT_JAR") {
        Some(jar) => PathBuf::from(jar),
        None => {
            eprintln!("SKIP {test_name} : MULESOFT_JAR non défini");
            return None;
        }
    };

    if !jar.is_file() {
        eprintln!("SKIP {test_name} : JAR introuvable ({})", jar.display());
        return None;
    }

    match crate::jar::detect_java() {
        Some(java) => Some((java, jar)),
        None => {
            eprintln!("SKIP {test_name} : aucun java dans le PATH");
            None
        }
    }
}

fn jar_engine(java: PathBuf, jar: PathBuf) -> Engine {
    Engine {
        kind: EngineKind::Jar,
        jar_path: Some(jar),
        java: Some(java),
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

const VECTEURS: [(&str, &str, &str); 3] = [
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

/// CA-7.1 : les trois vecteurs de référence sortent identiques via le JAR.
#[test]
fn vecteurs_de_reference_identiques_a_l_implementation_interne() {
    let Some((java, jar)) = setup("vecteurs_de_reference") else {
        return;
    };
    let via_jar = jar_engine(java, jar);
    let interne = Engine {
        kind: EngineKind::Native,
        ..Default::default()
    };

    for (key, plain, expected) in VECTEURS {
        let chiffre_jar = via_jar
            .process(&request(Operation::Encrypt, key, plain, false))
            .expect("chiffrement via JAR");
        let chiffre_interne = interne
            .process(&request(Operation::Encrypt, key, plain, false))
            .expect("chiffrement interne");

        assert_eq!(chiffre_jar, expected, "vecteur JAR pour la clé {key}");
        assert_eq!(
            chiffre_jar, chiffre_interne,
            "équivalence pour la clé {key}"
        );
    }
}

/// CA-7.2 : le déchiffrement JAR restitue le texte d'origine, avec ou sans enrobage.
#[test]
fn dechiffrement_jar_restitue_le_texte() {
    let Some((java, jar)) = setup("dechiffrement_jar") else {
        return;
    };
    let via_jar = jar_engine(java, jar);

    for (key, plain, chiffre) in VECTEURS {
        let direct = via_jar
            .process(&request(Operation::Decrypt, key, chiffre, false))
            .expect("déchiffrement nu");
        assert_eq!(direct, plain);

        let enveloppe = format!("![{chiffre}]");
        let via_enrobage = via_jar
            .process(&request(Operation::Decrypt, key, &enveloppe, false))
            .expect("déchiffrement avec enrobage");
        assert_eq!(via_enrobage, plain);
    }
}

/// CA-7.3 : round-trip avec et sans IV aléatoire, y compris texte accentué.
#[test]
fn round_trip_avec_et_sans_iv_aleatoire() {
    let Some((java, jar)) = setup("round_trip") else {
        return;
    };
    let via_jar = jar_engine(java, jar);
    let clair = "propriété secrète : éàü € — 100 %";

    for random_iv in [false, true] {
        let chiffre = via_jar
            .process(&request(
                Operation::Encrypt,
                "1234567890123456",
                clair,
                random_iv,
            ))
            .expect("chiffrement");
        let dechiffre = via_jar
            .process(&request(
                Operation::Decrypt,
                "1234567890123456",
                &chiffre,
                random_iv,
            ))
            .expect("déchiffrement");
        assert_eq!(dechiffre, clair, "round-trip (random_iv = {random_iv})");
    }

    let premier = via_jar
        .process(&request(
            Operation::Encrypt,
            "1234567890123456",
            clair,
            true,
        ))
        .unwrap();
    let second = via_jar
        .process(&request(
            Operation::Encrypt,
            "1234567890123456",
            clair,
            true,
        ))
        .unwrap();
    assert_ne!(
        premier, second,
        "IV aléatoire : sorties distinctes attendues"
    );
}

/// CA-7.1 (suite) : équivalence stricte des deux moteurs sur un jeu varié.
#[test]
fn equivalence_des_deux_moteurs_sur_un_jeu_varie() {
    let Some((java, jar)) = setup("equivalence") else {
        return;
    };
    let via_jar = jar_engine(java, jar);
    let interne = Engine::default();

    let cles = [
        "1234567890123456",
        "123456789012345678901234",
        "12345678901234567890123456789012",
    ];
    let textes = [
        "secret",
        "a",
        "mule secure properties",
        "éàü €",
        "avec espaces et ! et $ et \"guillemets\"",
    ];

    for cle in cles {
        for texte in textes {
            let a = via_jar
                .process(&request(Operation::Encrypt, cle, texte, false))
                .expect("JAR");
            let b = interne
                .process(&request(Operation::Encrypt, cle, texte, false))
                .expect("interne");
            assert_eq!(a, b, "clé {cle} / texte {texte}");
        }
    }
}

/// Les erreurs du JAR sont remontées en clair, sans résultat partiel.
#[test]
fn erreurs_du_jar_remontees_en_clair() {
    let Some((java, jar)) = setup("erreurs") else {
        return;
    };
    let via_jar = jar_engine(java, jar);

    let cle_courte = via_jar
        .process(&request(Operation::Encrypt, "court", "secret", false))
        .unwrap_err();
    match &cle_courte {
        EngineError::Jar(JarError::ToolRejected(detail)) => {
            assert!(
                detail.contains("Invalid AES key length"),
                "détail : {detail}"
            );
        }
        other => panic!("attendu ToolRejected, obtenu {other:?}"),
    }

    let mauvaise_cle = via_jar
        .process(&request(
            Operation::Decrypt,
            "1234567890123457",
            "gmhxU9Ir4kk8AGO/NHD3cQ==",
            false,
        ))
        .unwrap_err();
    assert!(
        matches!(mauvaise_cle, EngineError::Jar(JarError::ToolRejected(_))),
        "message : {mauvaise_cle:?}"
    );
}

/// Un chemin de JAR absent est signalé avant tout lancement de JVM.
#[test]
fn jar_absent_signale() {
    let jar = PathBuf::from("/introuvable/secure-properties-tool.jar");
    let engine = Engine {
        kind: EngineKind::Jar,
        jar_path: Some(jar.clone()),
        java: crate::jar::detect_java(),
    };

    let err = engine
        .process(&request(
            Operation::Encrypt,
            "1234567890123456",
            "secret",
            false,
        ))
        .unwrap_err();
    assert_eq!(err, EngineError::JarFileMissing(jar));
}
