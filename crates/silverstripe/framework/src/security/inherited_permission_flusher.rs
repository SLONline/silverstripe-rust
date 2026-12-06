//! `SilverStripe\Security\InheritedPermissionFlusher` – an extension of Member and Group (framework
//! `_config/extensions.yml`) that flushes the member permission caches of its `services`
//! (MemberCacheFlusher: InheritedPermissions, CMSMain) for the owner's members, and all of them on
//! `?flush`. The Rust permission checkers keep no cache across requests, so the services list is
//! usually empty.

use std::sync::{Arc, Mutex};

use crate::core::cache::MemberCacheFlusher;
use crate::core::extension::{Extension, Owner};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::group::Group;
use crate::security::Member;

/// PHP class name `SilverStripe\Security\InheritedPermissionFlusher`.
pub const CLASS: &str = "SilverStripe\\Security\\InheritedPermissionFlusher";

/// A MemberCacheFlusher service
pub type FlusherService = Arc<dyn MemberCacheFlusher + Send + Sync>;

#[derive(Default)]
/// `InheritedPermissionFlusher`: an extension that flushes member permission caches.
pub struct InheritedPermissionFlusher {
    /// The extension base.
    pub extension: Extension,
    /// protected $services = []
    services: Mutex<Vec<FlusherService>>,
}

impl InheritedPermissionFlusher {
    /// Creates the extension with no services.
    pub fn new() -> InheritedPermissionFlusher {
        InheritedPermissionFlusher::default()
    }

    /// The singleton (`singleton(__CLASS__)`)
    pub fn singleton() -> &'static InheritedPermissionFlusher {
        static S: std::sync::OnceLock<InheritedPermissionFlusher> = std::sync::OnceLock::new();
        S.get_or_init(InheritedPermissionFlusher::new)
    }


    /// setOwner($owner): only a Member or a Group
    pub fn set_owner(&self, owner: Option<Owner>) -> Result<(), String> {
        let ok = owner.as_ref().is_some_and(|o| o.downcast_ref::<Member>().is_some() || o.downcast_ref::<Group>().is_some());
        if !ok {
            return Err(format!(
                "{CLASS} can only be applied to SilverStripe\\Security\\Member or SilverStripe\\Security\\Group"
            ));
        }
        self.extension.set_owner(owner);
        Ok(())
    }

    /// setServices($services): every service is a MemberCacheFlusher (checked by the type)
    pub fn set_services(&self, services: Vec<FlusherService>) -> &Self {
        *self.services.lock().unwrap() = services;
        self
    }

    /// getServices()
    pub fn get_services(&self) -> Vec<FlusherService> {
        self.services.lock().unwrap().clone()
    }

    /// onFlushCache(): flushMemberCache() of every service with the owner's member IDs
    pub fn on_flush_cache(&self, ds: Option<&DataStore>) {
        let ids = self.get_member_id_list(ds);
        for service in self.get_services() {
            service.flush_member_cache(ids.as_deref());
        }
    }

    /// getMemberIDList(): null without an (existing) owner, the members of a Group and its child
    /// groups (Group::Members()), else the member's ID
    pub fn get_member_id_list(&self, ds: Option<&DataStore>) -> Option<Vec<i64>> {
        let owner = self.extension.get_owner()?;
        if let Some(group) = owner.downcast_ref::<Group>() {
            if group.id <= 0 {
                return None;
            }
            return Some(group_members(ds?, group.id));
        }
        let member = owner.downcast_ref::<Member>()?;
        (member.id > 0).then(|| vec![member.id])
    }
}

/// Group::Members()->column('ID'): the direct members of the group and of its descendant groups
/// (collateFamilyIDs())
fn group_members(ds: &DataStore, group_id: i64) -> Vec<i64> {
    let mut family = vec![group_id];
    let mut frontier = vec![group_id];
    while !frontier.is_empty() {
        let list = frontier.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        let rows = ds.prepared(&format!("SELECT \"ID\" FROM \"Group\" WHERE \"ParentID\" IN ({list})"), &[]).unwrap_or_default();
        frontier = rows.iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).filter(|id| !family.contains(id)).collect();
        family.extend(frontier.iter().copied());
    }
    let list = family.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let rows = ds
        .prepared(
            &format!("SELECT DISTINCT \"Member\".\"ID\" FROM \"Member\" INNER JOIN \"Group_Members\" ON \"Group_Members\".\"MemberID\" = \"Member\".\"ID\" WHERE \"Group_Members\".\"GroupID\" IN ({list})"),
            &[] as &[PhpValue],
        )
        .unwrap_or_default();
    rows.iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect()
}

/// The extension on a Member or Group record (framework _config/extensions.yml): its onFlushCache()
/// runs at the end of every write() and delete() of the owner (DataObject::flushCache())
impl crate::orm::data_object::Extension for InheritedPermissionFlusher {
    /// onFlushCache(): flushMemberCache() of every service with getMemberIDList() of the owner
    fn on_flush_cache(&self, ds: &DataStore, owner: &mut crate::orm::data_object::DataObject) {
        let services = Self::singleton().get_services();
        if services.is_empty() {
            return;
        }
        let id = owner.id();
        let ids = if id <= 0 {
            None
        } else if crate::orm::data_object_schema::DataObjectSchema::ancestry(owner.class()).iter().any(|c| c == crate::security::group::CLASS) {
            Some(group_members(ds, id))
        } else {
            Some(vec![id])
        };
        for service in services {
            service.flush_member_cache(ids.as_deref());
        }
    }
}

impl crate::core::flushable::Flushable for InheritedPermissionFlusher {
    /// flush(): onFlushCache() of the singleton (no owner, so every member)
    fn flush() {
        Self::singleton().on_flush_cache(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder(Mutex<Vec<Option<Vec<i64>>>>);

    impl MemberCacheFlusher for Recorder {
        fn flush_member_cache(&self, member_ids: Option<&[i64]>) {
            self.0.lock().unwrap().push(member_ids.map(|i| i.to_vec()));
        }
    }

    #[test]
    fn owner_must_be_member_or_group() {
        let f = InheritedPermissionFlusher::new();
        let err = f.set_owner(Some(Arc::new("x".to_string()))).unwrap_err();
        assert_eq!(err, "SilverStripe\\Security\\InheritedPermissionFlusher can only be applied to SilverStripe\\Security\\Member or SilverStripe\\Security\\Group");
        assert!(f.set_owner(None).is_err());
        let r = Arc::new(Recorder(Mutex::new(vec![])));
        f.set_services(vec![r.clone()]);
        assert_eq!(f.get_services().len(), 1);
        // no owner: every member (null)
        f.on_flush_cache(None);
        assert_eq!(*r.0.lock().unwrap(), vec![None]);
    }
}
