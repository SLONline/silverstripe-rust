# Model and databases

The ORM is a port of `SilverStripe\ORM` (crate `silverstripe-framework`, module `framework::orm`). It writes the
same tables, columns, indexes and rows as PHP, runs the same SQL (the comparison scripts diff the queries) and
reads the same data. The official
[Model and databases](https://docs.silverstripe.org/en/6/developer_guides/model/) guide describes the
behaviour; this page describes the Rust API.

## The `DataStore`

Every ORM call takes a `&DataStore` (`framework::orm::DataStore`). It owns the database connection of the current
request, the reading stage (`Stage::Draft` or `Stage::Live`, Versioned's reading mode) and the per-request
caches. The server creates one per request; `sake` creates one per command.

## Defining a class

A PHP `DataObject` subclass declares its schema in static config (`$db`, `$has_one`, …). In Rust the same
declaration is a `ClassSpec` plus an implementation of `DataObjectHooks` for its methods, registered with the
schema at start-up. This is the installer's `Page` (`app/src/page.rs`):

```rust
use framework::orm::data_object::NoHooks;
use framework::orm::data_object_schema::ClassSpec;

pub const CLASS: &str = "Page";

pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: cms::model::site_tree::CLASS,   // extends SiteTree
    table_name: None,                       // private static $table_name
    db: &[],                                // private static $db = ['Name' => 'Varchar(255)', …]
    has_one: &[],                           // private static $has_one = ['Image' => Image::class]
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
};

pub static HOOKS: NoHooks = NoHooks;        // no onBeforeWrite() etc.

pub fn register_orm() {
    framework::orm::data_object_schema::register_class(&SPEC, &HOOKS);
}
```

Field types are written exactly as in PHP (`"Varchar(255)"`, `"Enum('A,B','A')"`, `"HTMLText"`), and class
names are the PHP class names, so the class name stored in the `ClassName` column is the same as in PHP.
Registration order matters in the same way as module order does in PHP: register a class after its parent's
module.

### Methods and hooks

`DataObjectHooks` (in `framework::orm::data_object`) has a default implementation for every method, so a class
implements only what its PHP counterpart overrides: `on_before_write`, `on_after_write`, `on_before_delete`,
`on_after_delete`, `validate`, `on_before_duplicate`, getters that templates call (`getter`), field overrides
(`get_field`), and `method` for other public methods called by name.

Static configuration that is not part of `ClassSpec` is also a `DataObjectHooks` method: `owns`, `owned_by`,
`default_sort`, `indexes`, `belongs_to`, `many_many_extra_fields`, `create_table_options`, plus
`require_default_records` and `on_after_build` for `db:build`. These values are compiled in: a YAML file in
`app/_config` that sets them for a ported class does not change them in Rust (it still does in PHP). Settings that
the port reads through `Config` (for example `CMSMain.page_length` or menu titles) do follow YAML; see
[Configuration](../04_Configuration/index.md).

## Reading and writing

```rust
use framework::orm::data_list::DataList;
use framework::orm::data_object::DataObject;
use framework::php_serialize::PhpValue;

// Page::get()->filter('ParentID', 0)->sort('Sort')
let pages = DataList::create("Page").filter("ParentID", PhpValue::Int(0)).sort("Sort", "ASC").to_vec(ds)?;

// DataObject::get_by_id(Page::class, 1)
if let Some(mut page) = DataObject::get_by_id(ds, "Page", 1)? {
    page.set(ds, "Title", PhpValue::Str("Home".into()));
    page.write(ds)?;
}
```

`DataList` mirrors the PHP class: `filter`, `filter_by` (search filters such as `Title:PartialMatch`),
`exclude_by`, `sort`, `limit`, `by_id`, `first`, `count`, `column`, `ids`, `eager_load`, and so on. Field values
are `PhpValue` (`framework::php_serialize::PhpValue`), which models PHP's scalar and array types, so values
compare and convert exactly as they do in PHP.

## Relations

`has_one`, `has_many`, `many_many` (with join tables or `through` a join class) and `belongs_*` relations are
declared in the `ClassSpec` as in PHP and read with `get_component`, `get_components` and
`get_many_many_components`. Their lists are `HasManyList`, `ManyManyList` and `ManyManyThroughList`, with
`add`, `remove_by_id`, `remove_all` and `set_by_id_list`.

## Versioning

`silverstripe-versioned` ports `Versioned` with the same `_Live` and `_Versions` tables. The reading stage of
the `DataStore` decides which table is read; `versioned::versioned::publish_single`,
`versioned::recursive_publishable::publish_recursive`, `do_unpublish` and `copy_version_to_stage` do what their
PHP methods do. See the official [Versioning](https://docs.silverstripe.org/en/6/developer_guides/model/versioning/)
guide.

## Building the database

`ss-rust sake db:build` creates and updates tables from the registered classes, exactly as
`vendor/bin/sake db:build` does in PHP (the comparison script `tools/dbbuild-compare.sh` diffs the schema).
