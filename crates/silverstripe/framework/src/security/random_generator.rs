//! `SilverStripe\Security\RandomGenerator` – cryptographically secure random tokens.

use crate::control::session::random_hex;

/// `RandomGenerator`: secure random tokens.
pub struct RandomGenerator;

impl RandomGenerator {
    /// random_bytes(64)
    fn random_entropy() -> Vec<u8> {
        let rnd = random_hex(64);
        (0..rnd.len()).step_by(2).map(|i| u8::from_str_radix(&rnd[i..i + 2], 16).unwrap_or(0)).collect()
    }

    /// randomToken($algorithm): `hash($algorithm, random_bytes(64))`; the algorithms of hash() that are
    /// used: sha1, md5, sha256, sha512 (None for another)
    pub fn random_token(algorithm: &str) -> Option<String> {
        super::password_encryptor_php_hash::PasswordEncryptorPHPHash::hash(algorithm, &Self::random_entropy())
    }

    /// randomToken('sha1')
    pub fn random_token_sha1() -> String {
        Self::random_token("sha1").unwrap_or_default()
    }
}
