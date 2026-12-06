//! `SilverStripe\Assets\Shortcodes\FileLink` – the join record of FileLinkTracking's `FileTracking`
//! many_many (Parent: any DataObject, Linked: File).

use framework::orm::data_object::DataObjectHooks;
use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};

/// The PHP class name of FileLink.
pub const CLASS: &str = "SilverStripe\\Assets\\Shortcodes\\FileLink";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("FileLink"),
    db: &[],
    has_one: &[("Parent", DATA_OBJECT), ("Linked", "SilverStripe\\Assets\\File")],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The FileLink ORM hooks.
pub struct FileLink;

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: FileLink = FileLink;

impl DataObjectHooks for FileLink {
    fn owns(&self) -> &'static [&'static str] {
        &["Linked"]
    }
    fn owned_by(&self) -> &'static [&'static str] {
        &["Parent"]
    }
}
