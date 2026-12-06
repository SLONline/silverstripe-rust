//! `SilverStripe\Security\PermissionCheckable` (interface) – an object with a PermissionChecker
//! (InheritedPermissionsExtension owners such as SiteTree and File).

use super::permission_checker::PermissionChecker;

/// `PermissionCheckable`: a class that provides its PermissionChecker.
pub trait PermissionCheckable {
    /// getPermissionChecker(): PermissionChecker
    fn get_permission_checker(&self) -> &dyn PermissionChecker;
}
