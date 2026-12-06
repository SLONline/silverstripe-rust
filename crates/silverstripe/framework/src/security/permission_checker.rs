//! `SilverStripe\Security\PermissionChecker` (interface) – permission checks of records by ID,
//! one at a time or in batches (InheritedPermissions). The DataStore is the PHP global DB.

use std::collections::BTreeMap;

use crate::orm::DataStore;
use crate::security::Member;

/// `PermissionChecker`: batch permission checks on record IDs.
pub trait PermissionChecker {
    /// canEditMultiple($ids, ?Member $member = null, $useCached = true): ID => can edit
    fn can_edit_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool>;
    /// canViewMultiple($ids, ?Member $member = null, $useCached = true): ID => can view
    fn can_view_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool>;
    /// canDeleteMultiple($ids, ?Member $member = null, $useCached = true): ID => can delete
    fn can_delete_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool>;
    /// canDelete($id, ?Member $member = null)
    fn can_delete(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool;
    /// canEdit($id, ?Member $member = null)
    fn can_edit(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool;
    /// canView($id, ?Member $member = null)
    fn can_view(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool;
}
