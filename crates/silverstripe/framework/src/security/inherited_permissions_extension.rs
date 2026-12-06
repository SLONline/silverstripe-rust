//! SilverStripe\Security\InheritedPermissionsExtension – the CanViewType / CanEditType fields
//! (and their defaults) and the many_many ViewerGroups, EditorGroups, ViewerMembers and EditorMembers
//! relations it adds to the class it is applied to.

use crate::orm::data_object::Extension;
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Security\InheritedPermissionsExtension`.
pub const CLASS: &str = "SilverStripe\\Security\\InheritedPermissionsExtension";

/// InheritedPermissions::INHERIT
pub const INHERIT: &str = "Inherit";

/// `InheritedPermissionsExtension`: adds the inherited-permission fields and relations.
pub struct InheritedPermissionsExtension;

impl Extension for InheritedPermissionsExtension {
    fn extra_db(&self, _class: &str) -> Vec<(String, String)> {
        vec![
            ("CanViewType".into(), "Enum('Anyone, LoggedInUsers, OnlyTheseUsers, OnlyTheseMembers, Inherit', 'Inherit')".into()),
            ("CanEditType".into(), "Enum('LoggedInUsers, OnlyTheseUsers, OnlyTheseMembers, Inherit', 'Inherit')".into()),
        ]
    }

    fn extra_many_many(&self, _class: &str) -> Vec<(String, String)> {
        vec![
            ("ViewerGroups".into(), crate::security::group::CLASS.into()),
            ("EditorGroups".into(), crate::security::group::CLASS.into()),
            ("ViewerMembers".into(), crate::security::MEMBER_CLASS.into()),
            ("EditorMembers".into(), crate::security::MEMBER_CLASS.into()),
        ]
    }

    fn extra_defaults(&self, _class: &str) -> Vec<(String, PhpValue)> {
        vec![("CanViewType".into(), PhpValue::Str(INHERIT.into())), ("CanEditType".into(), PhpValue::Str(INHERIT.into()))]
    }
}
