//! canEdit() / canDelete() / canPublish() / canUnpublish() of a versioned record as ChangeSetItem asks them.
//! The modules that override them (SiteTree, File) register their class here; any other class gets the
//! DataObject / Versioned defaults. The current user (`DataStore::viewer`) is the member checked.

use std::sync::RwLock;

use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::DataStore;

/// The permission methods of a versioned class.
pub trait ObjectPermissions: Sync {
    /// canEdit()
    fn can_edit(&self, ds: &DataStore, obj: &DataObject) -> bool;
    /// canDelete()
    fn can_delete(&self, ds: &DataStore, obj: &DataObject) -> bool;
    /// Versioned::canPublish(): ADMIN, else canEdit()
    fn can_publish(&self, ds: &DataStore, obj: &DataObject) -> bool {
        is_admin(ds) || self.can_edit(ds, obj)
    }
    /// Versioned::canUnpublish(): ADMIN, else canPublish()
    fn can_unpublish(&self, ds: &DataStore, obj: &DataObject) -> bool {
        is_admin(ds) || self.can_publish(ds, obj)
    }
    /// `extendedCan('canViewNonLive')`: None when no extension decides
    fn can_view_non_live(&self, _ds: &DataStore, _obj: &DataObject) -> Option<bool> {
        None
    }
    /// the class's `non_live_permissions` config
    fn non_live_permissions(&self) -> &'static [&'static str] {
        crate::versioned::NON_LIVE_PERMISSIONS
    }
}

/// Permission::check('ADMIN') of the current user
pub fn is_admin(ds: &DataStore) -> bool {
    ds.viewer.as_deref().is_some_and(|m| m.has_permission(&["ADMIN"]))
}

/// DataObject::canEdit() / canDelete(): Permission::check('ADMIN')
struct Defaults;

impl ObjectPermissions for Defaults {
    fn can_edit(&self, ds: &DataStore, _obj: &DataObject) -> bool {
        is_admin(ds)
    }
    fn can_delete(&self, ds: &DataStore, _obj: &DataObject) -> bool {
        is_admin(ds)
    }
}

static DEFAULTS: Defaults = Defaults;
static REGISTRY: RwLock<Vec<(&'static str, &'static dyn ObjectPermissions)>> = RwLock::new(Vec::new());

/// register the permission methods of a class (and its subclasses)
pub fn register(class: &'static str, methods: &'static dyn ObjectPermissions) {
    REGISTRY.write().unwrap().push((class, methods));
}

/// the permission methods of a class: the nearest registered ancestor, else the defaults
pub fn of(class: &str) -> &'static dyn ObjectPermissions {
    let ancestry = DataObjectSchema::ancestry(class);
    let r = REGISTRY.read().unwrap();
    ancestry.iter().rev().find_map(|c| r.iter().find(|(k, _)| k == c).map(|(_, m)| *m)).unwrap_or(&DEFAULTS)
}
