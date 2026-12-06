//! `SilverStripe\Security\DefaultPermissionChecker` (interface) – the permissions of the root of a
//! hierarchy (records without a parent inherit from it): FileDefaultPermissions,
//! SiteConfigPagePermissions.

use crate::security::Member;

/// `DefaultPermissionChecker`: the fallback permission checks of InheritedPermissions.
pub trait DefaultPermissionChecker {
    /// canEdit(?Member $member = null)
    fn can_edit(&self, member: Option<&Member>) -> bool;
    /// canView(?Member $member = null)
    fn can_view(&self, member: Option<&Member>) -> bool;
    /// canDelete(?Member $member = null)
    fn can_delete(&self, member: Option<&Member>) -> bool;
    /// canCreate(?Member $member = null)
    fn can_create(&self, member: Option<&Member>) -> bool;
}
