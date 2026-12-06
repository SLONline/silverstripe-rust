//! `SilverStripe\Security\PasswordEncryptor_EncryptionFailed` – an encryptor could not hash a password
//! (Member::encryptPassword() turns a None of PasswordEncryptor::encrypt() into it).

#[derive(Debug, Clone)]
/// `PasswordEncryptor_EncryptionFailed` exception with its message.
pub struct PasswordEncryptorEncryptionFailed(pub String);

impl std::fmt::Display for PasswordEncryptorEncryptionFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
