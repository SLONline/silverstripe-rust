//! `SilverStripe\CMS\Model\SiteTreeLink` – the join record of SiteTreeLinkTracking's `LinkTracking`
//! many_many (Parent: any DataObject, Linked: SiteTree).

use framework::orm::data_object::NoHooks;
use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};

/// The PHP class name of SiteTreeLink.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTreeLink";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("SiteTreeLink"),
    db: &[],
    has_one: &[("Parent", DATA_OBJECT), ("Linked", super::site_tree::CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: NoHooks = NoHooks;
