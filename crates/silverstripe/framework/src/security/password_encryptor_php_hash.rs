//! `SilverStripe\Security\PasswordEncryptor_PHPHash` – `hash($algorithm, $password . $salt)`.

use super::password_encryptor::PasswordEncryptor;

/// `PasswordEncryptor_PHPHash`: plain `hash($algorithm, ...)` password hashing.
pub struct PasswordEncryptorPHPHash {
    algorithm: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl PasswordEncryptorPHPHash {
    /// __construct($algorithm): the algorithm must be one of hash_algos() (here: md5, sha1, sha256,
    /// sha512)
    pub fn new(algorithm: &str) -> Result<PasswordEncryptorPHPHash, String> {
        if Self::hash(algorithm, b"").is_none() {
            return Err(format!("Hash algorithm \"{algorithm}\" not found in hash_algos()"));
        }
        Ok(PasswordEncryptorPHPHash { algorithm: algorithm.to_string() })
    }

    /// `getAlgorithm()`
    pub fn get_algorithm(&self) -> &str {
        &self.algorithm
    }

    /// PHP hash($algorithm, $data) as lowercase hex
    pub fn hash(algorithm: &str, data: &[u8]) -> Option<String> {
        Some(match algorithm {
            "md5" => {
                use md5::{Digest, Md5};
                hex(&Md5::digest(data))
            }
            "sha1" => {
                use sha1::{Digest, Sha1};
                hex(&Sha1::digest(data))
            }
            "sha256" => {
                use sha2::{Digest, Sha256};
                hex(&Sha256::digest(data))
            }
            "sha512" => {
                use sha2::{Digest, Sha512};
                hex(&Sha512::digest(data))
            }
            _ => return None,
        })
    }
}

impl PasswordEncryptor for PasswordEncryptorPHPHash {
    fn encrypt(&self, password: &str, salt: &str) -> Option<String> {
        Self::hash(&self.algorithm, format!("{password}{salt}").as_bytes())
    }
}
