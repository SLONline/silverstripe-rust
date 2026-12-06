//! ORM comparison fixtures (ss-php/app/orm-test, TestOnly): registered only with ORM_TEST_CLASSES=1, the
//! same switch tools/orm-php.php reads, so neither the reference site nor the Rust site sees them.

use framework::orm::data_object::{DataObjectHooks, NoHooks};
use framework::orm::data_object_schema::{register_class, ClassSpec, ThroughSpec, DATA_OBJECT};

pub const OWNER: &str = "App\\OrmTest\\ThroughTestOwner";
pub const ITEM: &str = "App\\OrmTest\\ThroughTestItem";
pub const LINK: &str = "App\\OrmTest\\ThroughTestLink";

/// ThroughTestOwner: a many_many through a join class declared on the class itself
pub static OWNER_SPEC: ClassSpec = ClassSpec {
    class: OWNER,
    parent: DATA_OBJECT,
    table_name: Some("ThroughTestOwner"),
    db: &[("Title", "Varchar")],
    has_one: &[],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[ThroughSpec { name: "Items", through: LINK, from: "Owner", to: "Item" }],
};

/// ThroughTestItem: the far side of ThroughTestOwner.Items
pub static ITEM_SPEC: ClassSpec = ClassSpec {
    class: ITEM,
    parent: DATA_OBJECT,
    table_name: Some("ThroughTestItem"),
    db: &[("Title", "Varchar")],
    has_one: &[],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[("Owners", "App\\OrmTest\\ThroughTestOwner.Items")],
    many_many_through: &[],
};

/// ThroughTestLink: the join class (its db fields are the extra fields)
pub static LINK_SPEC: ClassSpec = ClassSpec {
    class: LINK,
    parent: DATA_OBJECT,
    table_name: Some("ThroughTestLink"),
    db: &[("Sort", "Int")],
    has_one: &[("Owner", OWNER), ("Item", ITEM)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

struct LinkHooks;

impl DataObjectHooks for LinkHooks {
    fn default_sort(&self) -> Option<&'static str> {
        Some("Sort")
    }
}

static NO_HOOKS: NoHooks = NoHooks;
static LINK_HOOKS: LinkHooks = LinkHooks;

/// Register the fixtures when ORM_TEST_CLASSES is set
pub fn register_orm() {
    if std::env::var("ORM_TEST_CLASSES").map(|v| v.is_empty() || v == "0").unwrap_or(true) {
        return;
    }
    register_class(&OWNER_SPEC, &NO_HOOKS);
    register_class(&ITEM_SPEC, &NO_HOOKS);
    register_class(&LINK_SPEC, &LINK_HOOKS);
}
