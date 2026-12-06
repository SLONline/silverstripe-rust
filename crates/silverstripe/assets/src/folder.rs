//! `SilverStripe\Assets\Folder` – the ORM class (no table of its own). Hooks: onBeforeWrite (Title is
//! the Name), onAfterWrite (a draft write is copied to live, then every child is re-written so its
//! file follows the folder), onAfterSkippedWrite (the children), onBeforeDelete (delete the
//! children), onAfterDelete (a draft delete also deletes from live). Names go through
//! FolderNameFilter (file::filter_filename) and updateFilesystem is a no-op (file.rs).
//! Rust difference: onAfterSkippedWrite also runs the extensions' hook (PHP's override skips it).

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::ClassSpec;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

/// The PHP class name of Folder.
pub const CLASS: &str = "SilverStripe\\Assets\\Folder";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: crate::file::CLASS,
    table_name: Some("Folder"),
    db: &[],
    has_one: &[],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The Folder ORM hooks.
pub struct Folder;

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: Folder = Folder;

/// Hierarchy::AllChildren(): the children in the current stage
fn all_children(ds: &DataStore, obj: &DataObject) -> Result<Vec<DataObject>, OrmError> {
    DataList::create(crate::file::CLASS)
        .filter("ParentID", PhpValue::Int(obj.id()))
        .exclude("ID", PhpValue::Int(obj.id()))
        .sort("Name", "ASC")
        .to_vec(ds)
}

/// updateChildFilesystem(): writing each child triggers its updateFilesystem (not on live)
fn update_child_filesystem(ds: &DataStore, obj: &DataObject) -> Result<(), OrmError> {
    if ds.get_stage() == Stage::Live {
        return Ok(());
    }
    for mut child in all_children(ds, obj)? {
        child.write(ds)?;
    }
    Ok(())
}

impl DataObjectHooks for Folder {
    fn on_before_write(&self, _ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let name = obj.get_field("Name");
        obj.set_field("Title", name);
        Ok(())
    }

    fn on_after_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // No publishing UX for folders, so just cascade changes live
        if ds.get_stage() == Stage::Draft {
            versioned::versioned::copy_version_to_stage(ds, obj, Stage::Draft, Stage::Live)?;
        }
        update_child_filesystem(ds, obj)
    }

    fn on_after_skipped_write(&self, ds: &DataStore, obj: &mut DataObject) {
        let _ = update_child_filesystem(ds, obj);
    }

    fn on_before_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        for mut child in all_children(ds, obj)? {
            child.delete(ds)?;
        }
        Ok(())
    }

    fn on_after_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // Cascade deletions to live
        if ds.get_stage() == Stage::Draft {
            versioned::versioned::delete_from_stage(ds, obj, Stage::Live)?;
        }
        Ok(())
    }
}
