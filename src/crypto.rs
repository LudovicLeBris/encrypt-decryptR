//! Moteur de chiffrement interne (Rust). Ne produit aucun texte affichable : les erreurs sont des
//! variantes typées résolues par `i18n` au moment de l'affichage.
//!
//! Les modes `CBC`, `ECB`, `CFB` et `OFB` sont implémentés sur les traits `BlockEncrypt`/`BlockDecrypt`
//! avec un remplissage PKCS#7 systématique, à l'image de la transformation Java
//! `<ALGO>/<MODE>/PKCS5Padding` utilisée par le JAR MuleSoft. `CFB` est à retour par blocs pleins
//! (CFB128 pour AES, CFB64 pour les blocs de 8 octets), défaut JCE du mode `CFB` sans suffixe. `GCM` est
//! délégué à `aes-gcm` (nonce 12 octets, tag 16 octets, format `nonce ‖ chiffré ‖ tag`).

use crate::i18n::Localizable;
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockCipher, BlockDecrypt, BlockEncrypt, BlockSizeUser, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use aes_gcm::aead::consts::U12;
use aes_gcm::aead::{Aead, Nonce};
use aes_gcm::{Aes128Gcm, Aes256Gcm, AesGcm};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use blowfish::Blowfish;
use des::{Des, TdesEde3};
use rand::RngCore;
use rc2::Rc2;

/// AES-192-GCM n'a pas d'alias dans `aes-gcm` 0.10 : on construit le type générique.
type Aes192Gcm = AesGcm<Aes192, U12>;

/// Bloc d'un chiffreur par blocs.
type Block<C> = GenericArray<u8, <C as BlockSizeUser>::BlockSize>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Encrypt,
    Decrypt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Aes,
    Blowfish,
    Des,
    Desede,
    Rc2,
}

impl Algorithm {
    /// Ordre des énumérations du JAR officiel (`EncryptionAlgorithm`).
    pub const ALL: [Algorithm; 5] = [
        Algorithm::Aes,
        Algorithm::Blowfish,
        Algorithm::Des,
        Algorithm::Desede,
        Algorithm::Rc2,
    ];

    /// Nom d'énumération Java attendu par le JAR, aussi utilisé à l'affichage.
    pub fn name(self) -> &'static str {
        match self {
            Self::Aes => "AES",
            Self::Blowfish => "Blowfish",
            Self::Des => "DES",
            Self::Desede => "DESede",
            Self::Rc2 => "RC2",
        }
    }

    /// Longueur de clé acceptée, en octets. Bornes confirmées contre le JAR officiel (recette de
    /// l'itération 4) : Blowfish 4–56, RC2 5–128, DES 8, DESede 24, AES 16/24/32. Le JAR accepte en
    /// plus les clés Blowfish de 1 à 3 octets (provider interne), refusées ici par la bibliothèque
    /// RustCrypto — écart connu, le mode JAR reste disponible pour ces clés.
    pub fn key_length_ok(self, len: usize) -> bool {
        match self {
            Self::Aes => matches!(len, 16 | 24 | 32),
            Self::Blowfish => (4..=56).contains(&len),
            Self::Des => len == 8,
            Self::Desede => len == 24,
            Self::Rc2 => (5..=128).contains(&len),
        }
    }

    /// Clé du message de longueur de clé invalide propre à l'algorithme (l'attendu est dans le texte).
    fn invalid_key_length_key(self) -> &'static str {
        match self {
            Self::Aes => "error.crypto.invalid_key_length.aes",
            Self::Blowfish => "error.crypto.invalid_key_length.blowfish",
            Self::Des => "error.crypto.invalid_key_length.des",
            Self::Desede => "error.crypto.invalid_key_length.desede",
            Self::Rc2 => "error.crypto.invalid_key_length.rc2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherMode {
    Cbc,
    Cfb,
    Ecb,
    Ofb,
    Gcm,
}

impl CipherMode {
    /// Nom d'énumération Java attendu par le JAR, aussi utilisé à l'affichage.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cbc => "CBC",
            Self::Cfb => "CFB",
            Self::Ecb => "ECB",
            Self::Ofb => "OFB",
            Self::Gcm => "GCM",
        }
    }

    /// Modes que le JAR accepte pour cet algorithme : GCM n'existe qu'avec AES.
    pub fn allowed_for(algorithm: Algorithm) -> &'static [CipherMode] {
        const AES: [CipherMode; 5] = [
            CipherMode::Cbc,
            CipherMode::Cfb,
            CipherMode::Ecb,
            CipherMode::Ofb,
            CipherMode::Gcm,
        ];
        const BLOCK_ONLY: [CipherMode; 4] = [
            CipherMode::Cbc,
            CipherMode::Cfb,
            CipherMode::Ecb,
            CipherMode::Ofb,
        ];
        match algorithm {
            Algorithm::Aes => &AES,
            _ => &BLOCK_ONLY,
        }
    }
}

/// Règle unique du Random IV, partagée par l'interface et les deux moteurs : GCM tire toujours un
/// nonce aléatoire (forcément préfixé), ECB n'utilise jamais d'IV, les autres modes suivent le choix
/// de l'utilisateur.
pub fn effective_random_iv(_algorithm: Algorithm, mode: CipherMode, requested: bool) -> bool {
    match mode {
        CipherMode::Gcm => true,
        CipherMode::Ecb => false,
        _ => requested,
    }
}

/// Erreurs du moteur interne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    EmptyKey,
    EmptyInput,
    /// Longueur de clé hors des tailles acceptées par l'algorithme.
    InvalidKeyLength {
        algorithm: Algorithm,
        got: usize,
    },
    InvalidBase64,
    /// Données déchiffrées plus courtes que l'IV/nonce préfixé.
    TooShortForIv {
        got: usize,
    },
    DecryptFailed,
    InvalidUtf8,
    /// GCM exige un nonce aléatoire (`--use-random-iv`).
    GcmRequiresRandomIv,
    /// Tag GCM invalide : valeur altérée, tronquée ou mauvaise clé.
    AuthenticationFailed,
    /// Combinaison refusée (GCM avec un algorithme autre qu'AES).
    UnsupportedMode {
        algorithm: Algorithm,
        mode: CipherMode,
    },
}

impl Localizable for CryptoError {
    fn key(&self) -> &'static str {
        match self {
            Self::EmptyKey => "error.crypto.empty_key",
            Self::EmptyInput => "error.crypto.empty_input",
            Self::InvalidKeyLength { algorithm, .. } => algorithm.invalid_key_length_key(),
            Self::InvalidBase64 => "error.crypto.invalid_base64",
            Self::TooShortForIv { .. } => "error.crypto.too_short_for_iv",
            Self::DecryptFailed => "error.crypto.decrypt_failed",
            Self::InvalidUtf8 => "error.crypto.invalid_utf8",
            Self::GcmRequiresRandomIv => "error.crypto.gcm_requires_random_iv",
            Self::AuthenticationFailed => "error.crypto.gcm_auth_failed",
            Self::UnsupportedMode { .. } => "error.crypto.unsupported_mode",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::InvalidKeyLength { got, .. } | Self::TooShortForIv { got } => {
                vec![("got", got.to_string())]
            }
            Self::UnsupportedMode { algorithm, mode } => vec![
                ("algo", algorithm.name().to_string()),
                ("mode", mode.name().to_string()),
            ],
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
    if mode == CipherMode::Gcm && algorithm != Algorithm::Aes {
        return Err(CryptoError::UnsupportedMode { algorithm, mode });
    }
    if mode == CipherMode::Gcm && !use_random_iv {
        return Err(CryptoError::GcmRequiresRandomIv);
    }

    let key = key.as_bytes();
    if !algorithm.key_length_ok(key.len()) {
        return Err(CryptoError::InvalidKeyLength {
            algorithm,
            got: key.len(),
        });
    }
    let random_iv = effective_random_iv(algorithm, mode, use_random_iv);

    // Retire automatiquement ![...] si l'utilisateur colle directement depuis un YAML Mule
    let cleaned = match operation {
        Operation::Encrypt => input,
        Operation::Decrypt => input
            .trim()
            .strip_prefix("![")
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(input.trim()),
    };

    if mode == CipherMode::Gcm {
        return gcm_process(operation, key, cleaned);
    }

    match algorithm {
        Algorithm::Aes => match key.len() {
            16 => {
                process_block_cipher::<Aes128>(algorithm, operation, mode, key, cleaned, random_iv)
            }
            24 => {
                process_block_cipher::<Aes192>(algorithm, operation, mode, key, cleaned, random_iv)
            }
            32 => {
                process_block_cipher::<Aes256>(algorithm, operation, mode, key, cleaned, random_iv)
            }
            got => Err(CryptoError::InvalidKeyLength { algorithm, got }),
        },
        Algorithm::Blowfish => {
            process_block_cipher::<Blowfish>(algorithm, operation, mode, key, cleaned, random_iv)
        }
        Algorithm::Des => {
            process_block_cipher::<Des>(algorithm, operation, mode, key, cleaned, random_iv)
        }
        Algorithm::Desede => {
            process_block_cipher::<TdesEde3>(algorithm, operation, mode, key, cleaned, random_iv)
        }
        Algorithm::Rc2 => {
            process_block_cipher::<Rc2>(algorithm, operation, mode, key, cleaned, random_iv)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Modes par blocs
// ---------------------------------------------------------------------------------------------

fn process_block_cipher<C>(
    algorithm: Algorithm,
    operation: Operation,
    mode: CipherMode,
    key: &[u8],
    input: &str,
    random_iv: bool,
) -> Result<String, CryptoError>
where
    C: BlockCipher + BlockEncrypt + BlockDecrypt + BlockSizeUser + KeyInit,
{
    let bs = C::block_size();
    let cipher = C::new_from_slice(key).map_err(|_| CryptoError::InvalidKeyLength {
        algorithm,
        got: key.len(),
    })?;

    match operation {
        Operation::Encrypt => {
            let iv = if mode == CipherMode::Ecb {
                Vec::new()
            } else if random_iv {
                random_bytes(bs)
            } else {
                derive_iv(key, bs)
            };
            let padded = pkcs7_pad(input.as_bytes(), bs);
            let ciphertext = match mode {
                CipherMode::Cbc => cbc_encrypt(&cipher, &iv, &padded),
                CipherMode::Ecb => ecb_encrypt(&cipher, &padded),
                CipherMode::Cfb => cfb_encrypt(&cipher, &iv, &padded),
                CipherMode::Ofb => ofb_xor(&cipher, &iv, &padded),
                CipherMode::Gcm => return Err(CryptoError::GcmRequiresRandomIv),
            };
            let combined = if random_iv && mode != CipherMode::Ecb {
                let mut out = iv;
                out.extend_from_slice(&ciphertext);
                out
            } else {
                ciphertext
            };
            Ok(STANDARD.encode(combined))
        }
        Operation::Decrypt => {
            let raw = STANDARD
                .decode(input)
                .map_err(|_| CryptoError::InvalidBase64)?;
            let (iv, ciphertext) = if random_iv && mode != CipherMode::Ecb {
                if raw.len() < bs {
                    return Err(CryptoError::TooShortForIv { got: raw.len() });
                }
                let (iv, ct) = raw.split_at(bs);
                (iv.to_vec(), ct.to_vec())
            } else {
                let iv = if mode == CipherMode::Ecb {
                    Vec::new()
                } else {
                    derive_iv(key, bs)
                };
                (iv, raw)
            };

            if ciphertext.is_empty() || ciphertext.len() % bs != 0 {
                return Err(CryptoError::DecryptFailed);
            }

            let padded = match mode {
                CipherMode::Cbc => cbc_decrypt(&cipher, &iv, &ciphertext),
                CipherMode::Ecb => ecb_decrypt(&cipher, &ciphertext),
                CipherMode::Cfb => cfb_decrypt(&cipher, &iv, &ciphertext),
                CipherMode::Ofb => ofb_xor(&cipher, &iv, &ciphertext),
                CipherMode::Gcm => return Err(CryptoError::GcmRequiresRandomIv),
            };

            let plain = pkcs7_unpad(&padded, bs)?;
            String::from_utf8(plain).map_err(|_| CryptoError::InvalidUtf8)
        }
    }
}

/// IV dérivé de la clé, comme MuleSoft (`Arrays.copyOf(key, blockSize)`) : premiers octets de la
/// clé, complétés par des zéros si la clé est plus courte qu'un bloc.
fn derive_iv(key: &[u8], block_size: usize) -> Vec<u8> {
    let mut iv = vec![0u8; block_size];
    let n = key.len().min(block_size);
    iv[..n].copy_from_slice(&key[..n]);
    iv
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
}

fn xor(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| x ^ y).collect()
}

/// Remplissage PKCS#7 (identique à PKCS#5 en Java pour les blocs de 8 octets) : toujours au moins un
/// octet ajouté, même quand la longueur est déjà un multiple du bloc.
fn pkcs7_pad(data: &[u8], block_size: usize) -> Vec<u8> {
    let pad = block_size - (data.len() % block_size);
    let mut out = Vec::with_capacity(data.len() + pad);
    out.extend_from_slice(data);
    out.extend(std::iter::repeat_n(pad as u8, pad));
    out
}

fn pkcs7_unpad(data: &[u8], block_size: usize) -> Result<Vec<u8>, CryptoError> {
    if data.is_empty() || !data.len().is_multiple_of(block_size) {
        return Err(CryptoError::DecryptFailed);
    }
    let pad = *data.last().expect("données non vides") as usize;
    if pad == 0 || pad > block_size {
        return Err(CryptoError::DecryptFailed);
    }
    if !data[data.len() - pad..]
        .iter()
        .all(|byte| *byte as usize == pad)
    {
        return Err(CryptoError::DecryptFailed);
    }
    Ok(data[..data.len() - pad].to_vec())
}

fn ecb_encrypt<C>(cipher: &C, data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockEncrypt,
{
    data.chunks(C::block_size())
        .flat_map(|chunk| {
            let mut block = Block::<C>::clone_from_slice(chunk);
            cipher.encrypt_block(&mut block);
            block.to_vec()
        })
        .collect()
}

fn ecb_decrypt<C>(cipher: &C, data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockDecrypt,
{
    data.chunks(C::block_size())
        .flat_map(|chunk| {
            let mut block = Block::<C>::clone_from_slice(chunk);
            cipher.decrypt_block(&mut block);
            block.to_vec()
        })
        .collect()
}

fn cbc_encrypt<C>(cipher: &C, iv: &[u8], data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockEncrypt,
{
    let mut previous = iv.to_vec();
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(C::block_size()) {
        let xored = xor(chunk, &previous);
        let mut block = Block::<C>::clone_from_slice(&xored);
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&block);
        previous = block.to_vec();
    }
    out
}

fn cbc_decrypt<C>(cipher: &C, iv: &[u8], data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockDecrypt,
{
    let mut previous = iv.to_vec();
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(C::block_size()) {
        let mut block = Block::<C>::clone_from_slice(chunk);
        cipher.decrypt_block(&mut block);
        out.extend_from_slice(&xor(&block, &previous));
        previous = chunk.to_vec();
    }
    out
}

fn cfb_encrypt<C>(cipher: &C, iv: &[u8], data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockEncrypt,
{
    let mut previous = iv.to_vec();
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(C::block_size()) {
        let mut block = Block::<C>::clone_from_slice(&previous);
        cipher.encrypt_block(&mut block);
        let encrypted = xor(chunk, &block);
        out.extend_from_slice(&encrypted);
        previous = encrypted;
    }
    out
}

fn cfb_decrypt<C>(cipher: &C, iv: &[u8], data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockEncrypt,
{
    let mut previous = iv.to_vec();
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(C::block_size()) {
        let mut block = Block::<C>::clone_from_slice(&previous);
        cipher.encrypt_block(&mut block);
        out.extend_from_slice(&xor(chunk, &block));
        previous = chunk.to_vec();
    }
    out
}

/// OFB est symétrique : le même flot de chiffrement sert au chiffrement et au déchiffrement.
fn ofb_xor<C>(cipher: &C, iv: &[u8], data: &[u8]) -> Vec<u8>
where
    C: BlockCipher + BlockEncrypt,
{
    let mut state = Block::<C>::clone_from_slice(iv);
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(C::block_size()) {
        cipher.encrypt_block(&mut state);
        out.extend_from_slice(&xor(chunk, &state));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// GCM
// ---------------------------------------------------------------------------------------------

fn gcm_process(operation: Operation, key: &[u8], input: &str) -> Result<String, CryptoError> {
    match key.len() {
        16 => gcm_run::<Aes128Gcm>(operation, key, input),
        24 => gcm_run::<Aes192Gcm>(operation, key, input),
        32 => gcm_run::<Aes256Gcm>(operation, key, input),
        got => Err(CryptoError::InvalidKeyLength {
            algorithm: Algorithm::Aes,
            got,
        }),
    }
}

fn gcm_run<C>(operation: Operation, key: &[u8], input: &str) -> Result<String, CryptoError>
where
    C: Aead + KeyInit,
{
    let cipher = C::new_from_slice(key).map_err(|_| CryptoError::InvalidKeyLength {
        algorithm: Algorithm::Aes,
        got: key.len(),
    })?;
    match operation {
        Operation::Encrypt => {
            let nonce_bytes = random_bytes(12);
            let nonce = Nonce::<C>::from_slice(&nonce_bytes);
            let ciphertext = cipher
                .encrypt(nonce, input.as_bytes())
                .map_err(|_| CryptoError::DecryptFailed)?;
            let mut combined = nonce_bytes;
            combined.extend_from_slice(&ciphertext);
            Ok(STANDARD.encode(combined))
        }
        Operation::Decrypt => {
            let raw = STANDARD
                .decode(input)
                .map_err(|_| CryptoError::InvalidBase64)?;
            if raw.len() < 28 {
                return Err(CryptoError::TooShortForIv { got: raw.len() });
            }
            let (nonce_bytes, ciphertext) = raw.split_at(12);
            let nonce = Nonce::<C>::from_slice(nonce_bytes);
            let plain = cipher
                .decrypt(nonce, ciphertext)
                .map_err(|_| CryptoError::AuthenticationFailed)?;
            String::from_utf8(plain).map_err(|_| CryptoError::InvalidUtf8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTE_PAR_DEFAUT: &str = "mule secure properties";

    fn cle(algorithm: Algorithm) -> &'static str {
        match algorithm {
            Algorithm::Aes | Algorithm::Blowfish | Algorithm::Rc2 => "1234567890123456",
            Algorithm::Des => "12345678",
            Algorithm::Desede => "123456789012345678901234",
        }
    }

    /// Vecteurs générés par le JAR officiel (`secure-properties-tool.jar`, JRE 17) :
    /// `string encrypt <ALGO> <MODE> <clé> <texte>` sans `--use-random-iv`.
    const VECTEURS: &[(Algorithm, CipherMode, &str, &str)] = &[
        // Texte multi-blocs « mule secure properties ».
        (
            Algorithm::Aes,
            CipherMode::Cbc,
            "fDRGXXVUfYnR2t96mN5dxGMJT0giUxk3gWZhQ+7UNQU=",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Aes,
            CipherMode::Cfb,
            "GAmhafwv9YmunInWSK9vcL3+mJkk8W4kUImTZa75y30=",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Aes,
            CipherMode::Ecb,
            "ubpVyf3p8sHUZDcWBFkc3R5OsnztuefpqQkKEjcsTRY=",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Aes,
            CipherMode::Ofb,
            "GAmhafwv9YmunInWSK9vcE9phkQ8vXMYv3H9FwDcFLA=",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cbc,
            "rrIZcVH/VwgmGh2kja3NwoWC/73wQ27P",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cfb,
            "DKc7aOaT81GYQDIUifOrboEAKeSuV/A7",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Ecb,
            "TofBBOkw70C9pDFMNx1/PV58yNk/gP6g",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Ofb,
            "DKc7aOaT81Eef7Vr4XiLj9VJuFYaA5Ju",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Des,
            CipherMode::Cbc,
            "ceD+a41xW3kCuJ+3xV5WLuS0qMPbqXE3",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Des,
            CipherMode::Cfb,
            "+6Vu7Vim6epYTyNx/Jb6cmL+kZ0aym2O",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Des,
            CipherMode::Ecb,
            "SRoOJR5TF6pylOa9TaE8c9LEV7/1wemm",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Des,
            CipherMode::Ofb,
            "+6Vu7Vim6eqcB/3/WR192hpv5/zme/Vp",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Desede,
            CipherMode::Cbc,
            "8NgHP5uCu7rLZbkkhBCSC5K6BkrD5yR9",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Desede,
            CipherMode::Cfb,
            "cKBlUJdxbSgcni9c5leeUHN52whblVpX",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Desede,
            CipherMode::Ecb,
            "rRhc5jh7TzBVEclHehG5qUNC2FgSccTn",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Desede,
            CipherMode::Ofb,
            "cKBlUJdxbSh/qiP63ANXI6kSci238PPW",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Rc2,
            CipherMode::Cbc,
            "fuiRIeLyKgnFKFS668V9Tt4ir+KmQRZs",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Rc2,
            CipherMode::Cfb,
            "bjKYr4I1kYnbNj5oRN0qjPtL539/4RKU",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Rc2,
            CipherMode::Ecb,
            "oa3misifh2CfMtJe4dhWsS/hd9GqrJjw",
            TEXTE_PAR_DEFAUT,
        ),
        (
            Algorithm::Rc2,
            CipherMode::Ofb,
            "bjKYr4I1kYnXiYTQs54F1NggvHdKjBv9",
            TEXTE_PAR_DEFAUT,
        ),
        // Texte accentué « éàü € ».
        (
            Algorithm::Aes,
            CipherMode::Cbc,
            "W0GZtb7TDywR4+GLr7dbzQ==",
            "éàü €",
        ),
        (
            Algorithm::Aes,
            CipherMode::Cfb,
            "ttUOrB/gsAhZQurwPtsGBg==",
            "éàü €",
        ),
        (
            Algorithm::Aes,
            CipherMode::Ecb,
            "J+RwhQmqLOWjDVLPllwAnQ==",
            "éàü €",
        ),
        (
            Algorithm::Aes,
            CipherMode::Ofb,
            "ttUOrB/gsAhZQurwPtsGBg==",
            "éàü €",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cbc,
            "vaunTSmEy10clD/Y3viCpw==",
            "éàü €",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cfb,
            "onuUrQVcttCiv0UJnYL88w==",
            "éàü €",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Ecb,
            "XefHBcW7Xg12X+FM6eGvHQ==",
            "éàü €",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Ofb,
            "onuUrQVcttDpodZNlwzi+Q==",
            "éàü €",
        ),
        (
            Algorithm::Des,
            CipherMode::Cbc,
            "XI9I75taLmYJo2e4CYED8w==",
            "éàü €",
        ),
        (
            Algorithm::Des,
            CipherMode::Cfb,
            "VXnBKLtprGujzU04XEoEJw==",
            "éàü €",
        ),
        (
            Algorithm::Des,
            CipherMode::Ecb,
            "lWiKyL0+WWp7gZuLdwmj2Q==",
            "éàü €",
        ),
        (
            Algorithm::Des,
            CipherMode::Ofb,
            "VXnBKLtprGtr2Z7ZL2kUrA==",
            "éàü €",
        ),
        (
            Algorithm::Desede,
            CipherMode::Cbc,
            "xqIXR4TjzHq+yg7oA2Akdg==",
            "éàü €",
        ),
        (
            Algorithm::Desede,
            CipherMode::Cfb,
            "3nzKlXS+KKnSBkarsOL70Q==",
            "éàü €",
        ),
        (
            Algorithm::Desede,
            CipherMode::Ecb,
            "gUZBaIylso+6taT1LIHo5w==",
            "éàü €",
        ),
        (
            Algorithm::Desede,
            CipherMode::Ofb,
            "3nzKlXS+KKmIdEDcqnc+VQ==",
            "éàü €",
        ),
        (
            Algorithm::Rc2,
            CipherMode::Cbc,
            "PGE02YfU+ZOvEchNFRBqqQ==",
            "éàü €",
        ),
        (
            Algorithm::Rc2,
            CipherMode::Cfb,
            "wO43amH61Ai5uZaypiOFCQ==",
            "éàü €",
        ),
        (
            Algorithm::Rc2,
            CipherMode::Ecb,
            "uYqd+jNLwgZ7gFgunr0BWA==",
            "éàü €",
        ),
        (
            Algorithm::Rc2,
            CipherMode::Ofb,
            "wO43amH61AggV+f2xepsog==",
            "éàü €",
        ),
        // Clé RC2 plus courte qu'un bloc : l'IV est la clé complétée par des zéros (Arrays.copyOf).
        (Algorithm::Rc2, CipherMode::Cbc, "rDJ3zCPgvbo=", "secret"),
    ];

    #[test]
    fn vecteurs_de_reference_du_jar() {
        for (algorithm, mode, expected, plain) in VECTEURS {
            let key = if *plain == "secret" {
                "12345"
            } else {
                cle(*algorithm)
            };
            let chiffre = process(Operation::Encrypt, *algorithm, *mode, key, plain, false)
                .unwrap_or_else(|e| panic!("{algorithm:?}/{mode:?} chiffrement : {e:?}"));
            assert_eq!(&chiffre, expected, "{algorithm:?}/{mode:?} clé {key}");
            let dechiffre = process(Operation::Decrypt, *algorithm, *mode, key, &chiffre, false)
                .unwrap_or_else(|e| panic!("{algorithm:?}/{mode:?} déchiffrement : {e:?}"));
            assert_eq!(&dechiffre, plain, "{algorithm:?}/{mode:?} déchiffrement");
        }
    }

    /// Vecteurs `--use-random-iv` produits par le JAR : l'IV est préfixé, le déchiffrement est donc
    /// vérifiable de façon déterministe (le chiffrement, lui, change à chaque appel).
    const VECTEURS_RANDOM_IV: &[(Algorithm, CipherMode, &str)] = &[
        (
            Algorithm::Aes,
            CipherMode::Cbc,
            "U3w3JBM9W9jjJAkcehIvSqW15Hbkg/OyaQiYStr8SdJQWWIxgq9l1OV+mku/4n8J",
        ),
        (
            Algorithm::Aes,
            CipherMode::Cfb,
            "DDfMUfymauYArHlSjNudGlZ5vffA6td1xE+aBhFwU54GZc6cwryPWFQr0R7EUP62",
        ),
        (
            Algorithm::Aes,
            CipherMode::Ofb,
            "UX6RrhK0O7/Ww4iw6y6jZyKGAjrHfbLVTKvXR3HcfHszedqaZabxGEcp+sWjIUJb",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cbc,
            "amNGxRPmhpeSLJyfCHJosa5F59xNe8sfktRVVtanMWM=",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Cfb,
            "KLIybNtz9fQO8egesSbasHtNTlyhHhFD92nGZgwLS/U=",
        ),
        (
            Algorithm::Blowfish,
            CipherMode::Ofb,
            "ovZ/4w9iSvVTmYkMv9pembSMuleocZLr6utB4MQWByA=",
        ),
    ];

    #[test]
    fn vecteurs_random_iv_du_jar() {
        for (algorithm, mode, chiffre) in VECTEURS_RANDOM_IV {
            let dechiffre = process(
                Operation::Decrypt,
                *algorithm,
                *mode,
                cle(*algorithm),
                chiffre,
                true,
            )
            .unwrap_or_else(|e| panic!("{algorithm:?}/{mode:?} : {e:?}"));
            assert_eq!(dechiffre, TEXTE_PAR_DEFAUT);
        }
    }

    #[test]
    fn aller_retour_sur_les_21_combinaisons() {
        for algorithm in Algorithm::ALL {
            for &mode in CipherMode::allowed_for(algorithm) {
                let key = cle(algorithm);
                let random_iv = mode == CipherMode::Gcm;
                for texte in [TEXTE_PAR_DEFAUT, "éàü €", "a"] {
                    let chiffre =
                        process(Operation::Encrypt, algorithm, mode, key, texte, random_iv)
                            .unwrap_or_else(|e| panic!("{algorithm:?}/{mode:?} : {e:?}"));
                    let dechiffre = process(
                        Operation::Decrypt,
                        algorithm,
                        mode,
                        key,
                        &chiffre,
                        random_iv,
                    )
                    .unwrap_or_else(|e| panic!("{algorithm:?}/{mode:?} : {e:?}"));
                    assert_eq!(dechiffre, texte, "{algorithm:?}/{mode:?} « {texte} »");
                }
            }
        }
    }

    #[test]
    fn vecteurs_gcm_du_jar() {
        let vecteurs = [
            (
                "F5orNLJl1AvfWUOjLpkq/c5uJyBtMv4ezAul7MP1nBqazawE2xzmZ535T7CinCrcVR4=",
                16,
                "1234567890123456",
            ),
            (
                "+o9qiiQg/j10o4i0Ljfq6rD/Bq4Q3hzFNdzVU7dAhSWBZ7DUMThzP7kiEg5ZvtX6REE=",
                24,
                "123456789012345678901234",
            ),
            (
                "I6hX+yYuJTy0y0F0EzWlUIPpVWpJU53AmKbXOWWyf8v/2GoBYGwJzoHzgq27KzZTdKU=",
                32,
                "12345678901234567890123456789012",
            ),
        ];
        for (chiffre, taille, key) in vecteurs {
            assert_eq!(key.len(), taille);
            let dechiffre = process(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                key,
                chiffre,
                true,
            )
            .expect("déchiffrement GCM du JAR");
            assert_eq!(dechiffre, TEXTE_PAR_DEFAUT);

            // Une valeur produite par le moteur interne est relue par elle-même (nonce différent à chaque fois).
            let premier = process(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                key,
                TEXTE_PAR_DEFAUT,
                true,
            )
            .unwrap();
            let second = process(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                key,
                TEXTE_PAR_DEFAUT,
                true,
            )
            .unwrap();
            assert_ne!(premier, second);
            let clair = process(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                key,
                &premier,
                true,
            )
            .unwrap();
            assert_eq!(clair, TEXTE_PAR_DEFAUT);
        }
    }

    #[test]
    fn gcm_refuse_sans_random_iv_et_detecte_l_alteration() {
        assert_eq!(
            process(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                "1234567890123456",
                "secret",
                false
            ),
            Err(CryptoError::GcmRequiresRandomIv)
        );
        assert_eq!(
            process(
                Operation::Decrypt,
                Algorithm::Blowfish,
                CipherMode::Gcm,
                "1234567890123456",
                "AAAA",
                true
            ),
            Err(CryptoError::UnsupportedMode {
                algorithm: Algorithm::Blowfish,
                mode: CipherMode::Gcm
            })
        );
        let chiffre = process(
            Operation::Encrypt,
            Algorithm::Aes,
            CipherMode::Gcm,
            "1234567890123456",
            "secret",
            true,
        )
        .unwrap();
        let mut raw = STANDARD.decode(&chiffre).unwrap();
        // Altération du dernier octet (tag) : authentification en échec.
        *raw.last_mut().unwrap() ^= 0x01;
        let altere = STANDARD.encode(&raw);
        assert_eq!(
            process(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                "1234567890123456",
                &altere,
                true
            ),
            Err(CryptoError::AuthenticationFailed)
        );
        // Troncature sous 28 octets.
        let court = STANDARD.encode(&raw[..20]);
        assert_eq!(
            process(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Gcm,
                "1234567890123456",
                &court,
                true
            ),
            Err(CryptoError::TooShortForIv { got: 20 })
        );
    }

    #[test]
    fn longueurs_de_cles_par_algorithme() {
        let cas = [
            (Algorithm::Aes, 15, false),
            (Algorithm::Aes, 16, true),
            (Algorithm::Aes, 24, true),
            (Algorithm::Aes, 32, true),
            (Algorithm::Aes, 20, false),
            (Algorithm::Blowfish, 1, false),
            (Algorithm::Blowfish, 4, true),
            (Algorithm::Blowfish, 56, true),
            (Algorithm::Blowfish, 57, false),
            (Algorithm::Des, 7, false),
            (Algorithm::Des, 8, true),
            (Algorithm::Desede, 16, false),
            (Algorithm::Desede, 24, true),
            (Algorithm::Rc2, 4, false),
            (Algorithm::Rc2, 5, true),
            (Algorithm::Rc2, 128, true),
            (Algorithm::Rc2, 129, false),
        ];
        for (algorithm, len, attendu) in cas {
            assert_eq!(algorithm.key_length_ok(len), attendu, "{algorithm:?} {len}");
        }
        let cle_longue = "x".repeat(57);
        assert_eq!(
            process(
                Operation::Encrypt,
                Algorithm::Blowfish,
                CipherMode::Cbc,
                &cle_longue,
                "secret",
                false
            ),
            Err(CryptoError::InvalidKeyLength {
                algorithm: Algorithm::Blowfish,
                got: 57
            })
        );
        let cle_longue = "x".repeat(20);
        assert_eq!(
            process(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                &cle_longue,
                "secret",
                false
            ),
            Err(CryptoError::InvalidKeyLength {
                algorithm: Algorithm::Aes,
                got: 20
            })
        );
    }

    #[test]
    fn regle_du_random_iv() {
        assert!(effective_random_iv(Algorithm::Aes, CipherMode::Gcm, false));
        assert!(effective_random_iv(Algorithm::Aes, CipherMode::Gcm, true));
        assert!(!effective_random_iv(Algorithm::Aes, CipherMode::Ecb, true));
        assert!(!effective_random_iv(Algorithm::Des, CipherMode::Ecb, true));
        assert!(effective_random_iv(Algorithm::Des, CipherMode::Cbc, true));
        assert!(!effective_random_iv(Algorithm::Des, CipherMode::Cbc, false));
        // ECB ignore la demande Random IV jusque dans le moteur.
        let avec = process(
            Operation::Encrypt,
            Algorithm::Aes,
            CipherMode::Ecb,
            "1234567890123456",
            "secret",
            true,
        )
        .unwrap();
        let sans = process(
            Operation::Encrypt,
            Algorithm::Aes,
            CipherMode::Ecb,
            "1234567890123456",
            "secret",
            false,
        )
        .unwrap();
        assert_eq!(avec, sans);
    }

    #[test]
    fn erreurs_du_moteur_interne() {
        let demande = |operation, algorithm, mode, key, input, random_iv| {
            process(operation, algorithm, mode, key, input, random_iv)
        };
        assert_eq!(
            demande(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                "",
                "secret",
                false
            ),
            Err(CryptoError::EmptyKey)
        );
        assert_eq!(
            demande(
                Operation::Encrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                "1234567890123456",
                "",
                false
            ),
            Err(CryptoError::EmptyInput)
        );
        assert_eq!(
            demande(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                "1234567890123456",
                "!!",
                false
            ),
            Err(CryptoError::InvalidBase64)
        );
        assert_eq!(
            demande(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                "1234567890123456",
                "AAAA",
                true
            ),
            Err(CryptoError::TooShortForIv { got: 3 })
        );
        assert_eq!(
            demande(
                Operation::Decrypt,
                Algorithm::Aes,
                CipherMode::Cbc,
                "1234567890123456",
                "AAAA",
                false
            ),
            Err(CryptoError::DecryptFailed)
        );
    }
}
