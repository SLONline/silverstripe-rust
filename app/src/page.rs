//! Page (app/src/Page.php): the project's page class – no fields of its own.

use framework::orm::data_object::NoHooks;
use framework::orm::data_object_schema::ClassSpec;

pub const CLASS: &str = "Page";

pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: cms::model::site_tree::CLASS,
    table_name: None,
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

pub static HOOKS: NoHooks = NoHooks;

/// Register the DataObject classes with the ORM (module order: cms, the project's Page, page types)
pub fn register_orm() {
    session_manager::register_orm();
    cms::register_orm();
    framework::orm::data_object_schema::register_class(&SPEC, &HOOKS);
    errorpage::register_orm();
    cms::register_orm_pages();
}
