//! `SilverStripe\Security\InheritedPermissions` – view/edit/delete checks for a hierarchy with CanViewType /
//! CanEditType fields, `<Base>_ViewerGroups` / `_EditorGroups` / `_ViewerMembers` / `_EditorMembers` joins and
//! inheritance from the parent record, checked in batches of IDs and cached per type and member.
//!
//! The base class is given by its base table and whether it is versioned with stages (then the draft
//! table is checked first, the `_Live` table for the IDs not on draft). The local cache lives as long as
//! the checker; `cache_service` is the persistent cache (CacheInterface.InheritedPermissions) written on
//! drop (__destruct()) and flushed by flushMemberCache().

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::core::cache::{CacheInterface, MemberCacheFlusher};
use crate::orm::DataStore;
use crate::php_serialize::{Key, PhpValue};
use crate::security::Member;

/// `InheritedPermissions::DELETE` permission type.
pub const DELETE: &str = "delete";
/// `InheritedPermissions::VIEW` permission type.
pub const VIEW: &str = "view";
/// `InheritedPermissions::EDIT` permission type.
pub const EDIT: &str = "edit";
/// `InheritedPermissions::ANYONE`: anyone may access.
pub const ANYONE: &str = "Anyone";
/// `InheritedPermissions::LOGGED_IN_USERS`: any logged-in member may access.
pub const LOGGED_IN_USERS: &str = "LoggedInUsers";
/// `InheritedPermissions::ONLY_THESE_USERS`: only members of the listed groups.
pub const ONLY_THESE_USERS: &str = "OnlyTheseUsers";
/// `InheritedPermissions::ONLY_THESE_MEMBERS`: only the listed members.
pub const ONLY_THESE_MEMBERS: &str = "OnlyTheseMembers";
/// `InheritedPermissions::INHERIT`: use the parent's permission.
pub const INHERIT: &str = "Inherit";

#[derive(Clone, Copy, PartialEq, Debug)]
/// The permission type checked (PHP passes the `view` / `edit` / `delete` strings).
pub enum PermissionType {
    /// `view`
    View,
    /// `edit`
    Edit,
    /// `delete`
    Delete,
}

impl PermissionType {
    /// the type constant (VIEW, EDIT, DELETE)
    pub fn name(self) -> &'static str {
        match self {
            PermissionType::View => VIEW,
            PermissionType::Edit => EDIT,
            PermissionType::Delete => DELETE,
        }
    }

    /// a type constant; None for any other string ("Invalid permission type")
    pub fn from_name(name: &str) -> Option<PermissionType> {
        match name {
            VIEW => Some(PermissionType::View),
            EDIT => Some(PermissionType::Edit),
            DELETE => Some(PermissionType::Delete),
            _ => None,
        }
    }
}

pub use super::default_permission_checker::DefaultPermissionChecker;

/// ID => permission, as the PHP result arrays
pub type Permissions = BTreeMap<i64, bool>;

/// `InheritedPermissions`: view / edit / delete checks of a hierarchy with inherited permissions.
pub struct InheritedPermissions<'a> {
    /// $baseClass
    pub base_class: &'static str,
    /// the base data table of the base class (`File`, `SiteTree`)
    pub base_table: &'static str,
    /// isVersioned(): the base class has the Versioned extension with stages
    pub versioned: bool,
    /// `$globalEditPermissions`
    pub global_edit_permissions: &'static [&'static str],
    /// `$defaultPermissions`
    pub default_permissions: Option<&'a dyn DefaultPermissionChecker>,
    /// $cacheService
    pub cache_service: Option<Arc<dyn CacheInterface + Send + Sync>>,
    /// $cachePermissions
    cache_permissions: RefCell<BTreeMap<String, Permissions>>,
}

fn id_list(ids: &[i64]) -> String {
    ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")
}

fn ids_of(rows: Vec<Vec<(String, PhpValue)>>) -> Vec<i64> {
    rows.iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect()
}

/// `$a + $b` of two ID-keyed arrays: the keys of `a` win
fn plus(a: Permissions, mut b: Permissions) -> Permissions {
    b.extend(a);
    b
}

impl<'a> InheritedPermissions<'a> {
    /// __construct($baseClass, $cache)
    pub fn new(base_class: &'static str, base_table: &'static str, versioned: bool) -> InheritedPermissions<'a> {
        InheritedPermissions {
            base_class,
            base_table,
            versioned,
            global_edit_permissions: &[],
            default_permissions: None,
            cache_service: None,
            cache_permissions: RefCell::new(BTreeMap::new()),
        }
    }

    /// setDefaultPermissions(DefaultPermissionChecker $callback)
    pub fn set_default_permissions(mut self, callback: &'a dyn DefaultPermissionChecker) -> Self {
        self.default_permissions = Some(callback);
        self
    }

    /// setGlobalEditPermissions($permissions)
    pub fn set_global_edit_permissions(mut self, permissions: &'static [&'static str]) -> Self {
        self.global_edit_permissions = permissions;
        self
    }

    /// the persistent cache (the constructor's $cache)
    pub fn set_cache_service(mut self, cache: Option<Arc<dyn CacheInterface + Send + Sync>>) -> Self {
        self.cache_service = cache;
        self
    }

    /// getGlobalEditPermissions()
    pub fn get_global_edit_permissions(&self) -> &'static [&'static str] {
        self.global_edit_permissions
    }

    /// getDefaultPermissions()
    pub fn get_default_permissions(&self) -> Option<&'a dyn DefaultPermissionChecker> {
        self.default_permissions
    }

    /// getBaseClass()
    pub fn get_base_class(&self) -> &'static str {
        self.base_class
    }

    /// prePopulatePermissionCache($permission, $ids) for the current user
    pub fn pre_populate_permission_cache(&self, ds: &DataStore, permission: &str, ids: &[i64]) -> Result<(), String> {
        let member = ds.viewer.as_deref();
        match PermissionType::from_name(permission) {
            Some(PermissionType::Edit) => {
                self.can_edit_multiple(ds, ids, member, false);
            }
            Some(PermissionType::View) => {
                self.can_view_multiple(ds, ids, member, false);
            }
            Some(PermissionType::Delete) => {
                self.can_delete_multiple(ds, ids, member, false);
            }
            None => return Err(format!("Invalid permission type {permission}")),
        }
        Ok(())
    }

    /// batchPermissionCheck($type, $ids, $member, $globalPermission, $useCached)
    fn batch_permission_check(&self, ds: &DataStore, t: PermissionType, ids: &[i64], member: Option<&Member>, global: &[&str], use_cached: bool) -> Permissions {
        if ids.is_empty() {
            return Permissions::new();
        }
        // Default result: nothing editable
        let result: Permissions = ids.iter().map(|i| (*i, false)).collect();

        // Validate member permission
        // Only VIEW allows anonymous (Anyone) permissions
        let member_id = member.map(|m| m.id).unwrap_or(0);
        if member_id == 0 && t != PermissionType::View {
            return result;
        }

        // Look in the cache for values
        let cache_key = self.generate_cache_key(t, member_id);
        let cache_permissions = self.get_cache_permissions(&cache_key);
        if let Some(cached) = cache_permissions.filter(|c| use_cached && !c.is_empty()) {
            let cached_values: Permissions = cached.iter().filter(|(k, _)| result.contains_key(k)).map(|(k, v)| (*k, *v)).collect();
            // If we can't find everything in the cache, then look up the remainder separately
            let uncached_ids: Vec<i64> = result.keys().filter(|k| !cached.contains_key(k)).copied().collect();
            if !uncached_ids.is_empty() {
                let uncached_values = self.batch_permission_check(ds, t, &uncached_ids, member, global, false);
                return plus(cached_values, uncached_values);
            }
            return cached_values;
        }

        // If a member doesn't have a certain permission then they can't edit anything
        if !global.is_empty() && !member.is_some_and(|m| m.check(global)) {
            return result;
        }

        // Get the groups that the given member belongs to
        let group_ids_sql_list = match member.filter(|m| m.id > 0) {
            Some(m) if !m.group_ids.is_empty() => id_list(&m.group_ids),
            _ => "0".to_string(),
        };

        let combined_stage_result = if self.versioned {
            // Check all records for each stage and merge
            let mut combined = Permissions::new();
            for suffix in ["", "_Live"] {
                // Exclude previously calculated records from later stage calculations
                let exclude: Vec<i64> = combined.keys().copied().collect();
                let stage_result = self.batch_permission_check_for_stage(ds, t, global, suffix, ids, &exclude, &group_ids_sql_list, member);
                // Note: Draft stage takes precedence over live, but only if draft exists
                combined = plus(combined, stage_result);
            }
            combined
        } else {
            // Unstaged result
            self.batch_permission_check_for_stage(ds, t, global, "", ids, &[], &group_ids_sql_list, member)
        };

        // Cache the results
        let mut cache = self.cache_permissions.borrow_mut();
        let entry = cache.entry(cache_key).or_default();
        if !combined_stage_result.is_empty() {
            *entry = plus(combined_stage_result.clone(), std::mem::take(entry));
        }
        combined_stage_result
    }

    /// batchPermissionCheckForStage(): the records of the stage table with the IDs (less `exclude`)
    #[allow(clippy::too_many_arguments)]
    fn batch_permission_check_for_stage(&self, ds: &DataStore, t: PermissionType, global: &[&str], suffix: &str, ids: &[i64], exclude: &[i64], group_ids_sql_list: &str, member: Option<&Member>) -> Permissions {
        let table = format!("{}{suffix}", self.base_table);
        let base_table = self.base_table;
        let mut stage_where = format!("\"{table}\".\"ID\" IN ({})", id_list(ids));
        if !exclude.is_empty() {
            stage_where += &format!(" AND \"{table}\".\"ID\" NOT IN ({})", id_list(exclude));
        }
        // Initialise all IDs to false
        let mut result: Permissions = ids_of(ds.prepared(&format!("SELECT \"{table}\".\"ID\" FROM \"{table}\" WHERE {stage_where}"), &[]).unwrap_or_default()).into_iter().map(|i| (i, false)).collect();

        // Get the uninherited permissions
        let type_field = Self::get_permission_field(t);
        let uninherited_permissions: Vec<i64> = match member.filter(|m| m.id > 0) {
            Some(m) if !m.has_permission(&["ADMIN"]) => {
                // Determine if this member matches any of the group or other rules
                // (the join tables have no stages)
                let group_join_table = self.get_group_join_table(t);
                let member_join_table = self.get_member_join_table(t);
                let sql = format!(
                    "SELECT \"{table}\".\"ID\" FROM \"{table}\" LEFT JOIN \"{group_join_table}\" ON \"{group_join_table}\".\"{base_table}ID\" = \"{table}\".\"ID\" AND \"{group_join_table}\".\"GroupID\" IN ({group_ids_sql_list}) LEFT JOIN \"{member_join_table}\" ON \"{member_join_table}\".\"{base_table}ID\" = \"{table}\".\"ID\" AND \"{member_join_table}\".\"MemberID\" = {} WHERE ({stage_where}) AND ((\"{type_field}\" IN (?, ?) OR (\"{type_field}\" = ? AND \"{group_join_table}\".\"{base_table}ID\" IS NOT NULL) OR (\"{type_field}\" = ? AND \"{member_join_table}\".\"{base_table}ID\" IS NOT NULL)))",
                    m.id
                );
                ids_of(ds.prepared(&sql, &[PhpValue::str(ANYONE), PhpValue::str(LOGGED_IN_USERS), PhpValue::str(ONLY_THESE_USERS), PhpValue::str(ONLY_THESE_MEMBERS)]).unwrap_or_default())
            }
            Some(_) => result.keys().copied().collect(),
            // Only view pages with ViewType = Anyone if not logged in
            None => ids_of(ds.prepared(&format!("SELECT \"{table}\".\"ID\" FROM \"{table}\" WHERE ({stage_where}) AND \"{table}\".\"{type_field}\" = ?"), &[PhpValue::str(ANYONE)]).unwrap_or_default()),
        };
        for id in uninherited_permissions {
            // Set all the relevant items in $result to true
            result.insert(id, true);
        }

        // This looks for any of our subjects who has their permission set to "inherited" in the CMS.
        // We group these and run a batch permission check on all parents.
        let mut grouped_by_parent: Vec<(i64, Vec<i64>)> = vec![];
        let potentially_inherited = ds
            .prepared(&format!("SELECT \"{table}\".\"ID\", \"{table}\".\"ParentID\" FROM \"{table}\" WHERE ({stage_where}) AND \"{table}\".\"{type_field}\" = ? ORDER BY \"{table}\".\"ID\""), &[PhpValue::str(INHERIT)])
            .unwrap_or_default();
        for item in potentially_inherited {
            let id = item.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            let parent_id = item.get(1).map(|(_, v)| v.to_int()).unwrap_or(0);
            if parent_id != 0 {
                match grouped_by_parent.iter_mut().find(|(p, _)| *p == parent_id) {
                    Some((_, l)) => l.push(id),
                    None => grouped_by_parent.push((parent_id, vec![id])),
                }
            } else {
                // Fail over to default permission check for Inherit and ParentID = 0
                result.insert(id, self.check_default_permissions(t, member));
            }
        }

        // Copy permissions from parent to child
        if !grouped_by_parent.is_empty() {
            let parents: Vec<i64> = grouped_by_parent.iter().map(|(p, _)| *p).collect();
            let actually_inherited = self.batch_permission_check(ds, t, &parents, member, global, true);
            for (parent_id, _) in actually_inherited.iter().filter(|(_, v)| **v) {
                if let Some((_, children)) = grouped_by_parent.iter().find(|(p, _)| p == parent_id) {
                    for c in children {
                        result.insert(*c, true);
                    }
                }
            }
        }
        result
    }

    /// canEditMultiple($ids, $member, $useCached)
    pub fn can_edit_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> Permissions {
        self.batch_permission_check(ds, PermissionType::Edit, ids, member, self.get_global_edit_permissions(), use_cached)
    }

    /// canViewMultiple($ids, $member, $useCached)
    pub fn can_view_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> Permissions {
        self.batch_permission_check(ds, PermissionType::View, ids, member, &[], use_cached)
    }

    /// canDeleteMultiple($ids, $member, $useCached)
    pub fn can_delete_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> Permissions {
        if ids.is_empty() {
            return Permissions::new();
        }
        let result: Permissions = ids.iter().map(|i| (*i, false)).collect();

        // Validate member permission
        let Some(member) = member.filter(|m| m.id > 0) else { return result };
        let mut deletable: Vec<i64> = vec![];

        // Look in the cache for values (the cached array is indexed by the key again, as PHP does)
        let cache_key = format!("delete-{}", member.id);
        let cache_permissions = self.get_cache_permissions(&cache_key);
        if let Some(cached) = cache_permissions.filter(|c| use_cached && !c.is_empty()) {
            // $cachePermissions[$cacheKey] of a list keyed by IDs: nothing
            let _ = cached;
            let cached_values = Permissions::new();
            let uncached_ids: Vec<i64> = result.keys().copied().collect();
            if !uncached_ids.is_empty() {
                let uncached_values = self.can_delete_multiple(ds, &uncached_ids, Some(member), false);
                return plus(cached_values, uncached_values);
            }
            return cached_values;
        }

        // You can only delete pages that you can edit
        let editable_ids: Vec<i64> = self.can_edit_multiple(ds, ids, Some(member), true).into_iter().filter(|(_, v)| *v).map(|(k, _)| k).collect();
        if !editable_ids.is_empty() {
            // You can only delete pages whose children you can delete (DataObject::get(): the current stage)
            let table = format!("{}{}", self.base_table, if self.versioned { ds.stage.suffix() } else { "" });
            let children: Vec<(i64, i64)> = ds
                .prepared(&format!("SELECT \"{table}\".\"ID\", \"{table}\".\"ParentID\" FROM \"{table}\" WHERE \"{table}\".\"ParentID\" IN ({})", id_list(&editable_ids)), &[])
                .unwrap_or_default()
                .iter()
                .map(|r| (r[0].1.to_int(), r[1].1.to_int()))
                .collect();
            let child_ids: Vec<i64> = children.iter().map(|(c, _)| *c).collect();
            if !child_ids.is_empty() {
                let deletable_children = self.can_delete_multiple(ds, &child_ids, Some(member), true);
                // Get a list of all the parents that have no undeletable children
                let mut deletable_parents: Vec<i64> = editable_ids.clone();
                for (id, can_delete) in deletable_children {
                    if !can_delete {
                        if let Some((_, parent)) = children.iter().find(|(c, _)| *c == id) {
                            deletable_parents.retain(|p| p != parent);
                        }
                    }
                }
                // Also get the $ids that don't have children
                let parents: Vec<i64> = children.iter().map(|(_, p)| *p).collect();
                let deletable_leaf_nodes = editable_ids.iter().filter(|e| !parents.contains(e)).copied();
                // Combine the two
                deletable = deletable_parents.into_iter().chain(deletable_leaf_nodes).collect();
            } else {
                deletable = editable_ids;
            }
        }

        // Convert the array of deletable IDs into a map of the original IDs with true/false as the value
        let mut out: Permissions = ids.iter().map(|i| (*i, false)).collect();
        for d in deletable {
            out.insert(d, true);
        }
        out
    }

    /// canDelete($id, $member)
    pub fn can_delete(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        // No ID: Check default permission
        if id == 0 {
            return self.check_default_permissions(PermissionType::Delete, member);
        }
        // Regular canEdit logic is handled by canEditMultiple
        self.can_delete_multiple(ds, &[id], member, true).get(&id).copied().unwrap_or(false)
    }

    /// canEdit($id, $member)
    pub fn can_edit(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        // No ID: Check default permission
        if id == 0 {
            return self.check_default_permissions(PermissionType::Edit, member);
        }
        // Regular canEdit logic is handled by canEditMultiple
        self.can_edit_multiple(ds, &[id], member, true).get(&id).copied().unwrap_or(false)
    }

    /// canView($id, $member)
    pub fn can_view(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        // No ID: Check default permission
        if id == 0 {
            return self.check_default_permissions(PermissionType::View, member);
        }
        // Regular canView logic is handled by canViewMultiple
        self.can_view_multiple(ds, &[id], member, true).get(&id).copied().unwrap_or(false)
    }

    /// getPermissionField($type)
    fn get_permission_field(t: PermissionType) -> &'static str {
        match t {
            // Delete uses edit type
            PermissionType::Delete | PermissionType::Edit => "CanEditType",
            PermissionType::View => "CanViewType",
        }
    }

    /// getGroupJoinTable($type)
    fn get_group_join_table(&self, t: PermissionType) -> String {
        match t {
            PermissionType::Delete | PermissionType::Edit => self.get_editor_groups_table(),
            PermissionType::View => self.get_viewer_groups_table(),
        }
    }

    /// getMemberJoinTable($type)
    fn get_member_join_table(&self, t: PermissionType) -> String {
        match t {
            PermissionType::Delete | PermissionType::Edit => self.get_editor_members_table(),
            PermissionType::View => self.get_viewer_members_table(),
        }
    }

    /// checkDefaultPermissions($type, $member)
    fn check_default_permissions(&self, t: PermissionType, member: Option<&Member>) -> bool {
        let Some(d) = self.get_default_permissions() else { return false };
        match t {
            PermissionType::View => d.can_view(member),
            PermissionType::Edit => d.can_edit(member),
            PermissionType::Delete => d.can_delete(member),
        }
    }

    /// isVersioned()
    pub fn is_versioned(&self) -> bool {
        self.versioned
    }

    /// clearCache()
    pub fn clear_cache(&self) -> &Self {
        self.cache_permissions.borrow_mut().clear();
        self
    }

    /// getEditorGroupsTable()
    fn get_editor_groups_table(&self) -> String {
        format!("{}_EditorGroups", self.base_table)
    }

    /// getViewerGroupsTable()
    fn get_viewer_groups_table(&self) -> String {
        format!("{}_ViewerGroups", self.base_table)
    }

    /// getEditorMembersTable()
    fn get_editor_members_table(&self) -> String {
        format!("{}_EditorMembers", self.base_table)
    }

    /// getViewerMembersTable()
    fn get_viewer_members_table(&self) -> String {
        format!("{}_ViewerMembers", self.base_table)
    }

    /// getCachePermissions($cacheKey): the local cache, else the persistent one (warming the local)
    fn get_cache_permissions(&self, cache_key: &str) -> Option<Permissions> {
        // Check local cache
        if let Some(p) = self.cache_permissions.borrow().get(cache_key) {
            return Some(p.clone());
        }
        // Check persistent cache
        if let Some(cache) = &self.cache_service {
            if let PhpValue::Array(items) = cache.get(cache_key, PhpValue::Null) {
                let result: Permissions = items
                    .iter()
                    .filter_map(|(k, v)| match k {
                        Key::Int(i) => Some((*i, v.truthy())),
                        Key::Str(s) => s.parse().ok().map(|i| (i, v.truthy())),
                    })
                    .collect();
                // Warm local cache
                if !result.is_empty() {
                    self.cache_permissions.borrow_mut().insert(cache_key.to_string(), result.clone());
                    return Some(result);
                }
            }
        }
        None
    }

    /// generateCacheKey($type, $memberID)
    fn generate_cache_key(&self, t: PermissionType, member_id: i64) -> String {
        format!("{}-{}-{member_id}", t.name(), self.base_class.replace('\\', "-"))
    }
}

impl Drop for InheritedPermissions<'_> {
    /// __destruct(): the local cache written to the persistent one
    fn drop(&mut self) {
        let Some(cache) = &self.cache_service else { return };
        let mut local = self.cache_permissions.borrow_mut();
        if local.is_empty() {
            return;
        }
        for (key, permissions) in local.iter() {
            let value = PhpValue::Array(permissions.iter().map(|(k, v)| (Key::Int(*k), PhpValue::Bool(*v))).collect());
            cache.set(key, value, None);
        }
        // Prevent double-destruct
        local.clear();
    }
}

impl MemberCacheFlusher for InheritedPermissions<'_> {
    /// flushMemberCache($memberIDs)
    fn flush_member_cache(&self, member_ids: Option<&[i64]>) {
        let Some(cache) = &self.cache_service else { return };
        let member_ids = member_ids.filter(|m| !m.is_empty());
        // Hard flush, e.g. flush=1
        let Some(member_ids) = member_ids else {
            cache.clear();
            return;
        };
        for t in [PermissionType::View, PermissionType::Edit, PermissionType::Delete] {
            for member_id in member_ids {
                cache.delete(&self.generate_cache_key(t, *member_id));
            }
        }
    }
}

impl crate::security::permission_checker::PermissionChecker for InheritedPermissions<'_> {
    fn can_edit_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool> {
        InheritedPermissions::can_edit_multiple(self, ds, ids, member, use_cached)
    }
    fn can_view_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool> {
        InheritedPermissions::can_view_multiple(self, ds, ids, member, use_cached)
    }
    fn can_delete_multiple(&self, ds: &DataStore, ids: &[i64], member: Option<&Member>, use_cached: bool) -> BTreeMap<i64, bool> {
        InheritedPermissions::can_delete_multiple(self, ds, ids, member, use_cached)
    }
    fn can_delete(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        InheritedPermissions::can_delete(self, ds, id, member)
    }
    fn can_edit(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        InheritedPermissions::can_edit(self, ds, id, member)
    }
    fn can_view(&self, ds: &DataStore, id: i64, member: Option<&Member>) -> bool {
        InheritedPermissions::can_view(self, ds, id, member)
    }
}
