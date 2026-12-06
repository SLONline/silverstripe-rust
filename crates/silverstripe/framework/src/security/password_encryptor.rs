//! `SilverStripe\Security\PasswordEncryptor` – the encryptors of PasswordEncryptor.encryptors
//! (framework/_config/encryptors.yml) and the "none" algorithm of members without an encryption.

use super::password_encryptor_blowfish::PasswordEncryptorBlowfish;
use super::password_encryptor_not_found_exception::PasswordEncryptorNotFoundException;
use super::password_encryptor_pbkdf2::PasswordEncryptorPBKDF2;
use super::password_encryptor_php_hash::PasswordEncryptorPHPHash;
use super::random_generator::RandomGenerator;

/// `PasswordEncryptor`: hashes and checks passwords.
pub trait PasswordEncryptor {
    /// encrypt($password, $salt): None when the hash cannot be made
    fn encrypt(&self, password: &str, salt: &str) -> Option<String>;

    /// salt(): 50 characters of a random sha1 token
    fn salt(&self) -> String {
        RandomGenerator::random_token_sha1().chars().take(50).collect()
    }

    /// check($hash, $password, $salt): hash_equals()
    fn check(&self, hash: &str, password: &str, salt: &str) -> bool {
        self.encrypt(password, salt).is_some_and(|h| h == hash)
    }
}

/// "none": the password as it is (members with PasswordEncryption = 'none' of older installs)
struct PasswordEncryptorNone;

impl PasswordEncryptor for PasswordEncryptorNone {
    fn encrypt(&self, password: &str, _salt: &str) -> Option<String> {
        Some(password.to_string())
    }
}

/// get_encryptors(): algorithm -> (class, constructor argument)
pub const ENCRYPTORS: &[(&str, &str, &str)] = &[
    ("md5", "SilverStripe\\Security\\PasswordEncryptor_PHPHash", "md5"),
    ("sha1", "SilverStripe\\Security\\PasswordEncryptor_PHPHash", "sha1"),
    ("md5_v2.4", "SilverStripe\\Security\\PasswordEncryptor_PHPHash", "md5"),
    ("sha1_v2.4", "SilverStripe\\Security\\PasswordEncryptor_PHPHash", "sha1"),
    ("pbkdf2_sha512", "SilverStripe\\Security\\PasswordEncryptorPBKDF2", "sha512"),
    ("blowfish", "SilverStripe\\Security\\PasswordEncryptor_Blowfish", ""),
];

/// create_for_algorithm($algorithm)
pub fn create_for_algorithm(algorithm: &str) -> Result<Box<dyn PasswordEncryptor>, PasswordEncryptorNotFoundException> {
    if algorithm == "none" {
        return Ok(Box::new(PasswordEncryptorNone));
    }
    let Some((_, class, arg)) = ENCRYPTORS.iter().find(|(a, _, _)| *a == algorithm) else {
        return Err(PasswordEncryptorNotFoundException(format!("No implementation found for \"{algorithm}\"")));
    };
    let not_found = |e: String| PasswordEncryptorNotFoundException(e);
    Ok(match *class {
        "SilverStripe\\Security\\PasswordEncryptor_PHPHash" => Box::new(PasswordEncryptorPHPHash::new(arg).map_err(not_found)?),
        "SilverStripe\\Security\\PasswordEncryptorPBKDF2" => Box::new(PasswordEncryptorPBKDF2::new(arg, None).map_err(not_found)?),
        _ => Box::new(PasswordEncryptorBlowfish),
    })
}

/// `PasswordEncryptor::create_for_algorithm($algorithm)->encrypt($string, $salt)` (None for an unknown
/// algorithm)
pub fn encrypt(algorithm: &str, string: &str, salt: &str) -> Option<String> {
    create_for_algorithm(algorithm).ok()?.encrypt(string, salt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_hash_and_pbkdf2() {
        // hash('sha1', 'ab') / hash('md5', 'ab')
        assert_eq!(encrypt("sha1", "a", "b").unwrap(), "da23614e02469a0d7c7bd1bdab5c9c474b1904dc");
        assert_eq!(encrypt("md5", "a", "b").unwrap(), "187ef4436122d1cc2f40dc2b92f0eba0");
        // hash_pbkdf2('sha1', 'password', 'salt', 2) (RFC 6070), full sha1 length
        let e = PasswordEncryptorPBKDF2::new("sha1", Some(2)).unwrap();
        assert_eq!(e.encrypt("password", "salt").unwrap(), "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
    }
}
