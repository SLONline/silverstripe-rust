//! `SilverStripe\Security\PermissionFailureException` – thrown when a permission check fails; the
//! controller turns it into Security::permissionFailure().

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PermissionFailureException {
    pub message: String,
}

impl PermissionFailureException {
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
