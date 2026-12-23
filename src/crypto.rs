//! Moteur de chiffrement interne (Rust). Ne produit aucun texte affichable : les erreurs sont des
//! variantes typées résolues par `i18n` au moment de l'affichage.

use crate::i18n::Localizable;
use aes::{Aes128, Aes192, Aes256};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use rand::RngCore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Encrypt,
    Decrypt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Aes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherMode {
    Cbc,
}

/// Erreurs du moteur interne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    EmptyKey,
    EmptyInput,
    /// Longueur de clé hors des tailles acceptées par l'algorithme.
    InvalidKeyLength {
        got: usize,
    },
    /// Clé trop courte pour dériver l'IV depuis ses premiers octets.
    KeyTooShortForIv {
        got: usize,
    },
    InvalidBase64,
    /// Données déchiffrées plus courtes que l'IV aléatoire préfixé.
    TooShortForIv {
        got: usize,
    },
    DecryptFailed,
    InvalidUtf8,
}

impl Localizable for CryptoError {
    fn key(&self) -> &'static str {
        match self {
            Self::EmptyKey => "error.crypto.empty_key",
            Self::EmptyInput => "error.crypto.empty_input",
            Self::InvalidKeyLength { .. } => "error.crypto.invalid_key_length",
            Self::KeyTooShortForIv { .. } => "error.crypto.key_too_short_for_iv",
            Self::InvalidBase64 => "error.crypto.invalid_base64",
            Self::TooShortForIv { .. } => "error.crypto.too_short_for_iv",
            Self::DecryptFailed => "error.crypto.decrypt_failed",
            Self::InvalidUtf8 => "error.crypto.invalid_utf8",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::InvalidKeyLength { got }
            | Self::KeyTooShortForIv { got }
            | Self::TooShortForIv { got } => vec![("got", got.to_string())],
            _ => Vec::new(),
        }
    }
}

pub fn process(
    operation: Operation,
    algorithm: Algorithm,
    mode: CipherMode,
    key: &str,
    input: &str,
    use_random_iv: bool,
) -> Result<String, CryptoError> {
    if key.is_empty() {
        return Err(CryptoError::EmptyKey);
    }
    if input.is_empty() {
        return Err(CryptoError::EmptyInput);
    }

    match (algorithm, mode, operation) {
        (Algorithm::Aes, CipherMode::Cbc, Operation::Encrypt) => {
            encrypt_aes_cbc(key.as_bytes(), input.as_bytes(), use_random_iv)
        }
        (Algorithm::Aes, CipherMode::Cbc, Operation::Decrypt) => {
            // Retire automatiquement ![...] si l'utilisateur colle directement depuis un YAML Mule
            let cleaned = input
                .trim()
                .strip_prefix("![")
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(input.trim());
            decrypt_aes_cbc(key.as_bytes(), cleaned, use_random_iv)
        }
    }
}

/// Valide la clé pour AES (16, 24 ou 32 octets) et, quand l'IV est dérivé de la clé, qu'elle en contient
/// au moins un bloc (16 octets).
fn check_key(key: &[u8], derived_iv: bool) -> Result<(), CryptoError> {
    if derived_iv && key.len() < 16 {
        return Err(CryptoError::KeyTooShortForIv { got: key.len() });
    }
    match key.len() {
        16 | 24 | 32 => Ok(()),
        got => Err(CryptoError::InvalidKeyLength { got }),
    }
}

fn encrypt_aes_cbc(
    key: &[u8],
    plaintext: &[u8],
    use_random_iv: bool,
) -> Result<String, CryptoError> {
    check_key(key, !use_random_iv)?;

    let mut iv = [0u8; 16];
    if use_random_iv {
        rand::thread_rng().fill_bytes(&mut iv);
    } else {
        // Spécificité MuleSoft : sans --use-random-iv, l'IV correspond aux 16 premiers octets de la clé
        iv.copy_from_slice(&key[..16]);
    }

    let ciphertext = match key.len() {
        16 => cbc::Encryptor::<Aes128>::new_from_slices(key, &iv)
            .map_err(|_| CryptoError::InvalidKeyLength { got: key.len() })?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        24 => cbc::Encryptor::<Aes192>::new_from_slices(key, &iv)
            .map_err(|_| CryptoError::InvalidKeyLength { got: key.len() })?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        32 => cbc::Encryptor::<Aes256>::new_from_slices(key, &iv)
            .map_err(|_| CryptoError::InvalidKeyLength { got: key.len() })?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        len => return Err(CryptoError::InvalidKeyLength { got: len }),
    };

    if use_random_iv {
        // Avec --use-random-iv, MuleSoft préfixe les 16 octets de l'IV au texte chiffré
        let mut combined = Vec::with_capacity(16 + ciphertext.len());
        combined.extend_from_slice(&iv);
        combined.extend_from_slice(&ciphertext);
        Ok(STANDARD.encode(combined))
    } else {
        Ok(STANDARD.encode(ciphertext))
    }
}

fn decrypt_aes_cbc(
    key: &[u8],
    b64_input: &str,
    use_random_iv: bool,
) -> Result<String, CryptoError> {
    check_key(key, !use_random_iv)?;

    let raw = STANDARD
        .decode(b64_input)
        .map_err(|_| CryptoError::InvalidBase64)?;

    let (iv, ciphertext) = if use_random_iv {
        if raw.len() < 16 {
            return Err(CryptoError::TooShortForIv { got: raw.len() });
        }
        raw.split_at(16)
    } else {
        (&key[..16], raw.as_slice())
    };

    let decrypted = match key.len() {
        16 => cbc::Decryptor::<Aes128>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::DecryptFailed)?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        24 => cbc::Decryptor::<Aes192>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::DecryptFailed)?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        32 => cbc::Decryptor::<Aes256>::new_from_slices(key, iv)
            .map_err(|_| CryptoError::DecryptFailed)?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        len => return Err(CryptoError::InvalidKeyLength { got: len }),
    }
    .map_err(|_| CryptoError::DecryptFailed)?;

    String::from_utf8(decrypted).map_err(|_| CryptoError::InvalidUtf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demande(
        operation: Operation,
        key: &str,
        input: &str,
        random_iv: bool,
    ) -> Result<String, CryptoError> {
        process(
            operation,
            Algorithm::Aes,
            CipherMode::Cbc,
            key,
            input,
            random_iv,
        )
    }

    #[test]
    fn variantes_d_erreur_du_moteur_interne() {
        assert_eq!(
            demande(Operation::Encrypt, "", "secret", false),
            Err(CryptoError::EmptyKey)
        );
        assert_eq!(
            demande(Operation::Encrypt, "1234567890123456", "", false),
            Err(CryptoError::EmptyInput)
        );
        assert_eq!(
            demande(Operation::Encrypt, "court", "secret", false),
            Err(CryptoError::KeyTooShortForIv { got: 5 })
        );
        assert_eq!(
            demande(Operation::Encrypt, "court", "secret", true),
            Err(CryptoError::InvalidKeyLength { got: 5 })
        );
        assert_eq!(
            demande(Operation::Encrypt, "12345678901234567890", "secret", false),
            Err(CryptoError::InvalidKeyLength { got: 20 })
        );
        assert_eq!(
            demande(
                Operation::Decrypt,
                "1234567890123456",
                "!!pas-du-base64!!",
                false
            ),
            Err(CryptoError::InvalidBase64)
        );
        assert_eq!(
            demande(Operation::Decrypt, "1234567890123456", "AAAA", true),
            Err(CryptoError::TooShortForIv { got: 3 })
        );
        assert_eq!(
            demande(Operation::Decrypt, "1234567890123456", "AAAA", false),
            Err(CryptoError::DecryptFailed)
        );
    }

    #[test]
    fn les_cles_portent_leurs_parametres() {
        let err = CryptoError::InvalidKeyLength { got: 20 };
        assert_eq!(err.params(), vec![("got", "20".to_string())]);
    }
}
