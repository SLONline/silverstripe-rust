//! SilverStripe\Assets\Shortcodes\FileLink – the join record of FileLinkTracking's `FileTracking`
//! many_many (Parent: any DataObject, Linked: File).

use framework::orm::data_object::DataObjectHooks;
use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};

pub const CLASS: &str = "SilverStripe\\Assets\\Shortcodes\\FileLink";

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
};

pub struct FileLink;

pub static HOOKS: FileLink = FileLink;

impl DataObjectHooks for FileLink {
    fn owns(&self) -> &'static [&'static str] {
        &["Linked"]
    }
    fn owned_by(&self) -> &'static [&'static str] {
        &["Parent"]
    }
}
