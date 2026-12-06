//! `SilverStripe\Security\PasswordEncryptorPBKDF2` – `hash_pbkdf2($algorithm, $password, $salt,
//! $iterations)` (hex, full length of the hash).

use super::password_encryptor::PasswordEncryptor;

/// `PasswordEncryptor_PBKDF2`: PBKDF2 password hashing.
pub struct PasswordEncryptorPBKDF2 {
    algorithm: String,
    iterations: u32,
}

impl PasswordEncryptorPBKDF2 {
    /// __construct($algorithm, $iterations = null): one of hash_hmac_algos() (here: sha1, sha256,
    /// sha512), 30000 iterations by default
    pub fn new(algorithm: &str, iterations: Option<u32>) -> Result<PasswordEncryptorPBKDF2, String> {
        if !matches!(algorithm, "sha1" | "sha256" | "sha512") {
            return Err(format!("Hash algorithm \"{algorithm}\" not found in hash_hmac_algos()"));
        }
        Ok(PasswordEncryptorPBKDF2 { algorithm: algorithm.to_string(), iterations: iterations.unwrap_or(30000) })
    }

    /// `getAlgorithm()`
    pub fn get_algorithm(&self) -> &str {
        &self.algorithm
    }

    /// `getIterations()`
    pub fn get_iterations(&self) -> u32 {
        self.iterations
    }

    /// HMAC of the hash function (block size, digest)
    fn hmac(&self, key: &[u8], data: &[u8]) -> Vec<u8> {
        let (block, digest): (usize, fn(&[u8]) -> Vec<u8>) = match self.algorithm.as_str() {
            "sha1" => (64, |d| {
                use sha1::{Digest, Sha1};
                Sha1::digest(d).to_vec()
            }),
            "sha256" => (64, |d| {
                use sha2::{Digest, Sha256};
                Sha256::digest(d).to_vec()
            }),
            _ => (128, |d| {
                use sha2::{Digest, Sha512};
                Sha512::digest(d).to_vec()
            }),
        };
        let mut k = if key.len() > block { digest(key) } else { key.to_vec() };
        k.resize(block, 0);
        let inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).chain(data.iter().copied()).collect();
        let outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).chain(digest(&inner)).collect();
        digest(&outer)
    }
}

impl PasswordEncryptor for PasswordEncryptorPBKDF2 {
    /// hash_pbkdf2() with length 0: the derived key of the hash's length, as hex
    fn encrypt(&self, password: &str, salt: &str) -> Option<String> {
        let mut block = salt.as_bytes().to_vec();
        block.extend_from_slice(&1u32.to_be_bytes());
        let mut u = self.hmac(password.as_bytes(), &block);
        let mut t = u.clone();
        for _ in 1..self.iterations {
            u = self.hmac(password.as_bytes(), &u);
            for (a, b) in t.iter_mut().zip(&u) {
                *a ^= b;
            }
        }
        Some(t.iter().map(|b| format!("{b:02x}")).collect())
    }
}
