//! SilverStripe\Security\PermissionRoleCode – a permission code of a role (validate()).

use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::data_object::{DataObject, DataObjectHooks};
use crate::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use crate::orm::DataStore;
use crate::security::permission::privileged_permissions;

/// PHP class name `SilverStripe\Security\PermissionRoleCode`.
pub const CLASS: &str = "SilverStripe\\Security\\PermissionRoleCode";

/// ORM schema of PermissionRoleCode.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("PermissionRoleCode"),
    db: &[("Code", "Varchar")],
    has_one: &[("Role", super::permission_role::CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `PermissionRoleCode`: the DataObjectHooks of a permission code assigned to a role.
pub struct PermissionRoleCode;

impl DataObjectHooks for PermissionRoleCode {
    fn indexes(&self) -> &'static [(&'static str, crate::orm::data_object_schema::IndexConfig)] {
        use crate::orm::data_object_schema::IndexConfig;
        &[("Code_RoleID", IndexConfig::Columns(&["Code", "RoleID"]))]
    }

    /// PermissionRoleCode::validate(): a new code doesn't increase privileges, unless an admin is editing
    fn validate(&self, ds: &DataStore, obj: &DataObject, result: &mut ValidationResult) {
        let code = obj.get_str("Code");
        let is_admin = ds.viewer.as_ref().is_some_and(|m| m.check(&["ADMIN"]));
        if !code.is_empty() && privileged_permissions().iter().any(|p| p == code.as_str()) && !is_admin {
            result.add_error(&format!("Can't assign code \"{code}\" with privileged permissions (requires ADMIN access)"), TYPE_ERROR);
        }
    }
}
