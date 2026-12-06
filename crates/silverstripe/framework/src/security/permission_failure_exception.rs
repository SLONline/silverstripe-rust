//! `SilverStripe\Security\PermissionFailureException` – thrown when a permission check fails; the
//! controller turns it into Security::permissionFailure().

#[derive(Clone, Debug, Default, PartialEq)]
/// `PermissionFailureException` with its message.
pub struct PermissionFailureException {
    /// The exception message.
    pub message: String,
}

impl PermissionFailureException {
    /// Creates the exception with a message.
    pub fn new(message: &str) -> Self {
        PermissionFailureException { message: message.to_string() }
    }
}

impl std::fmt::Display for PermissionFailureException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PermissionFailureException {}
