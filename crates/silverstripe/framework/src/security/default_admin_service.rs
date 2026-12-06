//! SilverStripe\Security\DefaultAdminService – the default admin of SS_DEFAULT_ADMIN_USERNAME /
//! SS_DEFAULT_ADMIN_PASSWORD: its credentials and the admin member / group it finds or creates

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::many_many_list::ManyManyList;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::group::{self, Group};
use crate::security::permission::Permission;

/// SS_DEFAULT_ADMIN_USERNAME / SS_DEFAULT_ADMIN_PASSWORD (set once at startup)
pub static DEFAULT_ADMIN: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();

/// `DefaultAdminService`: finds or creates the default admin member and group.
pub struct DefaultAdminService;

impl DefaultAdminService {
    /// getDefaultAdminUsername() / getDefaultAdminPassword()
    pub fn credentials() -> Option<&'static (String, String)> {
        DEFAULT_ADMIN.get()
    }

    /// hasDefaultAdmin()
    pub fn has_default_admin() -> bool {
        DEFAULT_ADMIN.get().is_some_and(|(u, p)| !u.is_empty() && !p.is_empty())
    }

    /// findOrCreateDefaultAdmin()
    pub fn find_or_create_default_admin(ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        // Check if we have default admins
        if !Self::has_default_admin() {
            return Ok(None);
        }
        let username = DEFAULT_ADMIN.get().map(|(u, _)| u.clone()).unwrap_or_default();
        // Create admin with default admin username
        Self::find_or_create_admin(ds, &username, Some("Default Admin")).map(Some)
    }

    /// findOrCreateAdmin()
    pub fn find_or_create_admin(ds: &DataStore, email: &str, name: Option<&str>) -> Result<DataObject, OrmError> {
        // Find member
        let admin = DataList::create(super::MEMBER_CLASS).filter("Email", PhpValue::str(email)).first(ds)?;
        // Find or create admin group
        let admin_group = Self::find_or_create_admin_group(ds)?;
        let (admin, in_group) = match admin {
            Some(a) => {
                let in_group = Self::in_group(ds, &a, &admin_group)?;
                (a, in_group)
            }
            None => {
                // Note: This user won't be able to login until a password is set
                // Set 'Email' to identify this as the default admin
                let mut a = DataObject::create(ds, super::MEMBER_CLASS);
                a.set(ds, "FirstName", PhpValue::str(name.filter(|n| !n.is_empty()).unwrap_or(email)));
                a.set(ds, "Email", PhpValue::str(email));
                a.set(ds, "PasswordEncryption", PhpValue::str(super::member::password_encryption_algorithm()));
                a.write(ds)?;
                (a, false)
            }
        };
        // Ensure this user is in an admin group
        if !in_group {
            // Add member to group instead of adding group to member
            if let Some(list) = ManyManyList::for_relation(&admin_group, "Members") {
                list.add(ds, admin.id())?;
            }
        }
        Ok(admin)
    }

    /// Member::inGroup(): the member is in the group or one of its child groups
    fn in_group(ds: &DataStore, member: &DataObject, group: &DataObject) -> Result<bool, OrmError> {
        let rows = ds.prepared(
            "SELECT \"GroupID\" FROM \"Group_Members\" WHERE \"MemberID\" = ?",
            &[PhpValue::Int(member.id())],
        )?;
        let mut ids: Vec<i64> = rows.iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect();
        // Member::Groups() also holds the parents of the direct groups
        let mut i = 0;
        while i < ids.len() {
            if let Some(g) = DataObject::get_by_id(ds, group::CLASS, ids[i])? {
                let parent = g.get_field("ParentID").to_int();
                if parent > 0 && !ids.contains(&parent) {
                    ids.push(parent);
                }
            }
            i += 1;
        }
        Ok(ids.contains(&group.id()))
    }

    /// findOrCreateAdminGroup()
    fn find_or_create_admin_group(ds: &DataStore) -> Result<DataObject, OrmError> {
        let first = |ds: &DataStore| -> Result<Option<DataObject>, OrmError> {
            match Permission::get_groups_by_permission(ds, "ADMIN").first() {
                Some(id) => DataObject::get_by_id(ds, group::CLASS, *id),
                None => Ok(None),
            }
        };
        // Check pre-existing group
        if let Some(g) = first(ds)? {
            return Ok(g);
        }
        // Check if default records create the group
        DataObject::require_default_records(ds, group::CLASS)?;
        if let Some(g) = first(ds)? {
            return Ok(g);
        }
        // Create new admin group directly
        Group::create_admin_group(ds)
    }
}
