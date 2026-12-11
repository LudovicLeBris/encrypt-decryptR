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
    // Tu pourras ajouter Blowfish, etc. ici plus tard
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherMode {
    Cbc,
    // Tu pourras ajouter Ecb, Cfb, Ofb ici plus tard
}

pub fn process(
    operation: Operation,
    algorithm: Algorithm,
    mode: CipherMode,
    key: &str,
    input: &str,
    use_random_iv: bool,
) -> Result<String, String> {
    if key.is_empty() {
        return Err("La clé de chiffrement ne peut pas être vide.".into());
    }
    if input.is_empty() {
        return Err("Le texte d'entrée ne peut pas être vide.".into());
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

fn encrypt_aes_cbc(key: &[u8], plaintext: &[u8], use_random_iv: bool) -> Result<String, String> {
    let mut iv = [0u8; 16];
    if use_random_iv {
        rand::thread_rng().fill_bytes(&mut iv);
    } else {
        // Spécificité MuleSoft : sans --use-random-iv, l'IV correspond aux 16 premiers octets de la clé
        if key.len() < 16 {
            return Err("La clé AES doit faire 16, 24 ou 32 octets.".into());
        }
        iv.copy_from_slice(&key[..16]);
    }

    let ciphertext = match key.len() {
        16 => cbc::Encryptor::<Aes128>::new_from_slices(key, &iv)
            .map_err(|e| e.to_string())?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        24 => cbc::Encryptor::<Aes192>::new_from_slices(key, &iv)
            .map_err(|e| e.to_string())?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        32 => cbc::Encryptor::<Aes256>::new_from_slices(key, &iv)
            .map_err(|e| e.to_string())?
            .encrypt_padded_vec_mut::<Pkcs7>(plaintext),
        len => {
            return Err(format!(
                "Longueur de clé invalide pour AES ({} octets). Attendu : 16, 24 ou 32.",
                len
            ))
        }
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

fn decrypt_aes_cbc(key: &[u8], b64_input: &str, use_random_iv: bool) -> Result<String, String> {
    let raw = STANDARD
        .decode(b64_input)
        .map_err(|_| "Entrée Base64 invalide.".to_string())?;

    let (iv, ciphertext) = if use_random_iv {
        if raw.len() < 16 {
            return Err("Données chiffrées trop courtes pour contenir un IV aléatoire.".into());
        }
        raw.split_at(16)
    } else {
        if key.len() < 16 {
            return Err("La clé AES doit faire 16, 24 ou 32 octets.".into());
        }
        (&key[..16], raw.as_slice())
    };

    let decrypted = match key.len() {
        16 => cbc::Decryptor::<Aes128>::new_from_slices(key, iv)
            .map_err(|e| e.to_string())?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        24 => cbc::Decryptor::<Aes192>::new_from_slices(key, iv)
            .map_err(|e| e.to_string())?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        32 => cbc::Decryptor::<Aes256>::new_from_slices(key, iv)
            .map_err(|e| e.to_string())?
            .decrypt_padded_vec_mut::<Pkcs7>(ciphertext),
        len => {
            return Err(format!(
                "Longueur de clé invalide pour AES ({} octets). Attendu : 16, 24 ou 32.",
                len
            ))
        }
    }
    .map_err(|_| "Échec du déchiffrement (vérifiez la clé, le texte ou l'option Random IV).".to_string())?;

    String::from_utf8(decrypted)
        .map_err(|_| "Le résultat déchiffré n'est pas du texte UTF-8 valide.".to_string())
}