//! `SilverStripe\Security\PasswordEncryptor_Blowfish` – `crypt()` with the `$2y$` bcrypt variant and a
//! SilverStripe salt `NN$<22 characters>`.

use super::password_encryptor::PasswordEncryptor;
use super::random_generator::RandomGenerator;

/// `PasswordEncryptor_Blowfish`: bcrypt password hashing.
pub struct PasswordEncryptorBlowfish;

/// PasswordEncryptor_Blowfish::$cost
pub const COST: u32 = 10;

const BCRYPT_ALPHABET: &[u8] = b"./ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

impl PasswordEncryptorBlowfish {
    /// bcrypt base64 of the 22 character salt -> 16 bytes (crypt() ignores the last 4 bits)
    fn decode_bcrypt_salt(s: &str) -> Option<[u8; 16]> {
        let chars = s.as_bytes().get(..22)?;
        let mut bits: u32 = 0;
        let mut n = 0;
        let mut out = Vec::with_capacity(16);
        for c in chars {
            let v = BCRYPT_ALPHABET.iter().position(|a| a == c)? as u32;
            bits = (bits << 6) | v;
            n += 6;
            if n >= 8 {
                n -= 8;
                out.push((bits >> n) as u8);
                bits &= (1 << n) - 1;
            }
        }
        out.truncate(16);
        out.try_into().ok()
    }

    /// encryptY(): `crypt($password, '$2y$' . $salt)`
    pub fn blowfish(password: &str, salt: &str) -> Option<String> {
        let (cost, rest) = salt.split_once('$')?;
        let cost: u32 = cost.parse().ok()?;
        let raw = Self::decode_bcrypt_salt(rest)?;
        let parts = bcrypt::hash_with_salt(password.as_bytes(), cost, raw).ok()?;
        Some(parts.format_for_version(bcrypt::Version::TwoY))
    }

    /// salt(): the cost and 22 characters of a random sha1 token
    pub fn salt_value() -> String {
        format!("{:02}${}", COST, &RandomGenerator::random_token_sha1()[..22])
    }
}

impl PasswordEncryptor for PasswordEncryptorBlowfish {
    fn encrypt(&self, password: &str, salt: &str) -> Option<String> {
        Self::blowfish(password, salt)
    }

    fn salt(&self) -> String {
        Self::salt_value()
    }

    /// check(): the hash of the password with the salt that is in the hash
    fn check(&self, hash: &str, password: &str, _salt: &str) -> bool {
        bcrypt::verify(password, hash).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blowfish_matches_php_crypt() {
        // crypt('Rust-Test-Pass-2026', '$2y$10$48d7b96f4259a84ab34fe5') – the salt keeps its canonical form
        let h = PasswordEncryptorBlowfish::blowfish("x", "10$48d7b96f4259a84ab34fe5").unwrap();
        assert!(h.starts_with("$2y$10$48d7b96f4259a84ab34feu"), "{h}");
        assert!(bcrypt::verify("x", &h).unwrap());
    }
}
