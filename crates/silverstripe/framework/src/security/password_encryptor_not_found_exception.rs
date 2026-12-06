//! `SilverStripe\Security\PasswordEncryptor_NotFoundException` – no encryptor for an algorithm.

#[derive(Debug, Clone)]
/// `PasswordEncryptor_NotFoundException` with its message.
pub struct PasswordEncryptorNotFoundException(pub String);

impl std::fmt::Display for PasswordEncryptorNotFoundException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
