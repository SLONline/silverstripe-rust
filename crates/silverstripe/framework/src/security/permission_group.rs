//! `SilverStripe\Security\Permission_Group` – a named group of permissions (a category of
//! PermissionProvider::providePermissions()).

#[derive(Clone, Debug, Default, PartialEq)]
/// `Permission_Group`: a named group of permission codes.
pub struct PermissionGroup {
    name: String,
    permissions: Vec<String>,
}

impl PermissionGroup {
    /// `Permission_Group::__construct($name, $permissions)`
    pub fn new(name: &str, permissions: Vec<String>) -> Self {
        PermissionGroup { name: name.to_string(), permissions }
    }

    /// getName()
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// getPermissions()
    pub fn get_permissions(&self) -> &[String] {
        &self.permissions
    }
}
