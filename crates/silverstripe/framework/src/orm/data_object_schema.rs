//! `SilverStripe\ORM\DataObjectSchema` (framework/src/ORM/DataObjectSchema.php) – class specs (the `db`, `has_one`, `has_many`, `defaults`,
//! `table_name`, `extensions` config of each DataObject class) and the lookups DataObject needs.
//!
//! Each PHP DataObject class declares a `ClassSpec` (its uninherited config) in its own .rs file and
//! is registered here; class behaviour (onBeforeWrite, validate, setters…) comes with it as
//! `DataObjectHooks`, extensions as `Extension`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::orm::data_object::{DataObjectHooks, Extension};
use crate::php_serialize::PhpValue;

/// The `SilverStripe\ORM\DataObject` class name.
pub const DATA_OBJECT: &str = "SilverStripe\\ORM\\DataObject";

/// a `many_many` with `through` an extension adds to every DataObject (`['through' => …, 'from' => …, 'to' => …]`)
#[derive(Clone, Debug)]
pub struct ThroughSpec {
    /// the relation name
    pub name: &'static str,
    /// the join (`through`) class
    pub through: &'static str,
    /// the join class's has_one to the owner
    pub from: &'static str,
    /// the join class's has_one to the related record
    pub to: &'static str,
}

static DATA_OBJECT_MANY_MANY_THROUGH: std::sync::RwLock<Vec<ThroughSpec>> = std::sync::RwLock::new(Vec::new());

/// the `many_many` through relations of every DataObject (DataObject's config, in registration order)
pub fn data_object_many_many_through() -> Vec<ThroughSpec> {
    DATA_OBJECT_MANY_MANY_THROUGH.read().unwrap().clone()
}

/// register a `many_many` through relation of every DataObject (an extension of DataObject's config)
pub fn register_data_object_many_many_through(spec: ThroughSpec) {
    let mut l = DATA_OBJECT_MANY_MANY_THROUGH.write().unwrap();
    if !l.iter().any(|t| t.name == spec.name) {
        l.push(spec);
    }
}

/// a `defaults` value
#[derive(Clone, Copy, Debug)]
pub enum Lit {
    /// an integer
    Int(i64),
    /// a boolean
    Bool(bool),
    /// a string
    Str(&'static str),
}

impl Lit {
    /// The value as a `PhpValue`.
    pub fn value(self) -> PhpValue {
        match self {
            Lit::Int(i) => PhpValue::Int(i),
            Lit::Bool(b) => PhpValue::Bool(b),
            Lit::Str(s) => PhpValue::Str(s.into()),
        }
    }
}

/// The uninherited config of one DataObject class
pub struct ClassSpec {
    /// the fully qualified PHP class name
    pub class: &'static str,
    /// parent class (`DataObject` for base classes)
    pub parent: &'static str,
    /// `table_name`; None: derived from the class name
    pub table_name: Option<&'static str>,
    /// `db`: field name => DBField spec
    pub db: &'static [(&'static str, &'static str)],
    /// `has_one`: name => class
    pub has_one: &'static [(&'static str, &'static str)],
    /// name => "Class" or "Class.HasOneName"
    pub has_many: &'static [(&'static str, &'static str)],
    /// `defaults`: field name => default value
    pub defaults: &'static [(&'static str, Lit)],
    /// `extensions`: the Extension class names applied to the class
    pub extensions: &'static [&'static str],
    /// `cascade_deletes`: relations whose records are deleted with the owner
    pub cascade_deletes: &'static [&'static str],
    /// name => "Class" (the join table `{Table}_{name}`)
    pub many_many: &'static [(&'static str, &'static str)],
    /// name => "Class" (the inverse of a many_many of that class)
    pub belongs_many_many: &'static [(&'static str, &'static str)],
    /// many_many through a join class declared on the class: name => (through class, from has_one, to has_one)
    pub many_many_through: &'static [ThroughSpec],
}

/// DataObjectSchema::manyManyComponent() of a relation
#[derive(Clone, Debug, PartialEq)]
pub struct ManyManyComponent {
    /// `relationClass`: the list class (`ManyManyList` or `ManyManyThroughList`)
    pub relation_class: &'static str,
    /// `parentClass`: the class declaring the relation
    pub parent_class: String,
    /// `childClass`: the related class
    pub child_class: String,
    /// the join table
    pub join: String,
    /// the join table's key of the owner
    pub parent_field: String,
    /// the join table's key of the related record
    pub child_field: String,
}

/// DataObject.fixed_fields
pub const FIXED_FIELDS: &[(&str, &str)] =
    &[("ID", "PrimaryKey"), ("ClassName", "DBClassName"), ("LastEdited", "DBDatetime"), ("Created", "DBDatetime")];

struct Registered {
    spec: &'static ClassSpec,
    hooks: &'static dyn DataObjectHooks,
}

#[derive(Default)]
struct Registry {
    classes: HashMap<&'static str, Registered>,
    order: Vec<&'static str>,
    extensions: HashMap<&'static str, &'static dyn Extension>,
}

fn registry() -> &'static RwLock<Registry> {
    static R: OnceLock<RwLock<Registry>> = OnceLock::new();
    R.get_or_init(|| {
        let r = RwLock::new(Registry::default());
        crate::security::register_classes(&mut |s, h| register_in(&r, s, h));
        r.write().unwrap().extensions.insert(
            crate::orm::hierarchy::hierarchy::CLASS,
            &crate::orm::hierarchy::hierarchy::Hierarchy,
        );
        r.write().unwrap().extensions.insert(
            crate::security::inherited_permission_flusher::CLASS,
            crate::security::inherited_permission_flusher::InheritedPermissionFlusher::singleton(),
        );
        r.write().unwrap().extensions.insert(
            crate::security::inherited_permissions_extension::CLASS,
            &crate::security::inherited_permissions_extension::InheritedPermissionsExtension,
        );
        r
    })
}

fn register_in(r: &RwLock<Registry>, spec: &'static ClassSpec, hooks: &'static dyn DataObjectHooks) {
    let mut r = r.write().unwrap();
    if r.classes.insert(spec.class, Registered { spec, hooks }).is_none() {
        r.order.push(spec.class);
    }
}

/// Register a DataObject class (modules call this at startup)
pub fn register_class(spec: &'static ClassSpec, hooks: &'static dyn DataObjectHooks) {
    register_in(registry(), spec, hooks);
}

/// Register an Extension class by name (used by `ClassSpec::extensions`)
pub fn register_extension(name: &'static str, ext: &'static dyn Extension) {
    registry().write().unwrap().extensions.insert(name, ext);
}

/// One `private static $indexes` entry
#[derive(Clone, Copy, Debug)]
pub enum IndexConfig {
    /// `'Name' => true`
    True,
    /// `'Name' => false` (drop the index)
    False,
    /// `'Name' => ['ColA', 'ColB']`
    Columns(&'static [&'static str]),
    /// `'Name' => ['type' => …, 'columns' => […]]`
    Spec {
        /// `type` (e.g. `unique`, `fulltext`); None: a plain index
        ty: Option<&'static str>,
        /// `columns`; None: the index name is the column
        columns: Option<&'static [&'static str]>,
    },
}

/// `DataObjectSchema::SORT_INDEX_MODE_NONE`: no index derived from `default_sort`.
pub const SORT_INDEX_MODE_NONE: &str = "none";
/// `DataObjectSchema::SORT_INDEX_MODE_SINGLE`: one index per sort column.
pub const SORT_INDEX_MODE_SINGLE: &str = "single";
/// `DataObjectSchema::SORT_INDEX_MODE_COMPOSITE`: one index over all sort columns.
pub const SORT_INDEX_MODE_COMPOSITE: &str = "composite";
/// `DataObjectSchema::SORT_INDEX_MODE_BOTH`: both the single and the composite indexes.
pub const SORT_INDEX_MODE_BOTH: &str = "both";

/// `DataObjectSchema::DB_ONLY` (fieldSpecs() option): only fields stored in the database (no composite fields).
pub const DB_ONLY: i64 = 1;
/// `DataObjectSchema::UNINHERITED`: only the fields of the class itself.
pub const UNINHERITED: i64 = 2;
/// `DataObjectSchema::INCLUDE_CLASS`: prefix each spec with its declaring class (`Class.Spec`).
pub const INCLUDE_CLASS: i64 = 4;

/// array_merge() of string-keyed arrays: existing keys take the new value in place, new keys are appended
fn php_array_merge(into: &mut Vec<(String, String)>, from: Vec<(String, String)>) {
    for (k, v) in from {
        match into.iter_mut().find(|(n, _)| *n == k) {
            Some(e) => e.1 = v,
            None => into.push((k, v)),
        }
    }
}

/// a `db` spec of a DBComposite class
fn is_composite_spec(spec: &str) -> bool {
    let class = spec.split('(').next().unwrap_or(spec).trim();
    let short = class.rsplit('\\').next().unwrap_or(class);
    matches!(short, "Money" | "DBMoney" | "PolymorphicForeignKey" | "DBPolymorphicForeignKey" | "DBFile")
}

/// `DataObjectSchema`: static lookups over the registered class specs (the PHP service is a singleton).
pub struct DataObjectSchema;

impl DataObjectSchema {
    /// The registered `ClassSpec` of a class (its uninherited config); None when not registered.
    pub fn spec(class: &str) -> Option<&'static ClassSpec> {
        registry().read().unwrap().classes.get(class).map(|r| r.spec)
    }

    /// The `DataObjectHooks` registered with a class; None when not registered.
    pub fn hooks(class: &str) -> Option<&'static dyn DataObjectHooks> {
        registry().read().unwrap().classes.get(class).map(|r| r.hooks)
    }

    /// The extensions applied to a class (inherited from its ancestors, parents first)
    pub fn extensions(class: &str) -> Vec<&'static dyn Extension> {
        let ancestry = Self::ancestry(class);
        let r = registry().read().unwrap();
        let mut out: Vec<&'static dyn Extension> = vec![];
        let mut names: Vec<&str> = vec![];
        for c in ancestry {
            if let Some(reg) = r.classes.get(c.as_str()) {
                for e in reg.spec.extensions {
                    if !names.contains(e) {
                        names.push(e);
                        if let Some(x) = r.extensions.get(e) {
                            out.push(*x);
                        }
                    }
                }
            }
        }
        out
    }

    /// ClassInfo::ancestry($class, true): data classes from the base class down to `class`
    pub fn ancestry(class: &str) -> Vec<String> {
        let mut out = vec![];
        let mut c = Some(class.to_string());
        while let Some(cl) = c {
            let Some(spec) = Self::spec(&cl) else { break };
            out.push(cl);
            c = (spec.parent != DATA_OBJECT).then(|| spec.parent.to_string());
        }
        out.reverse();
        out
    }

    /// All registered DataObject classes in registration order
    pub fn registered_classes() -> Vec<&'static str> {
        registry().read().unwrap().order.clone()
    }

    /// ClassInfo::subclassesFor($class): the class and all registered subclasses
    pub fn subclasses_for(class: &str) -> Vec<String> {
        let order = registry().read().unwrap().order.clone();
        let mut out = vec![class.to_string()];
        for c in order {
            if c != class && Self::ancestry(c).iter().any(|a| a == class) {
                out.push(c.to_string());
            }
        }
        out
    }

    /// `default_sort` config of a class (the nearest class in its ancestry that sets one)
    pub fn default_sort(class: &str) -> Option<&'static str> {
        Self::ancestry(class).iter().rev().find_map(|c| Self::hooks(c).and_then(|h| h.default_sort()))
    }

    /// DataObjectSchema::baseDataClass()
    pub fn base_data_class(class: &str) -> String {
        Self::ancestry(class).into_iter().next().unwrap_or_else(|| class.to_string())
    }

    /// DataObjectSchema::tableName(): table_name config, else the class name with `\` → `_`
    /// (table_namespace_separator). The first call builds the names of all classes (cacheTableNames()).
    pub fn table_name(class: &str) -> String {
        Self::cache_table_names();
        Self::build_table_name(class)
    }

    /// DataObjectSchema::tableName() as PHP returns it: `$tableNames[$class] ?? null`, the cache of every
    /// DataObject subclass (DataObject itself has none)
    pub fn table_name_or_null(class: &str) -> Option<String> {
        (class != DATA_OBJECT && Self::spec(class).is_some()).then(|| Self::table_name(class))
    }

    /// buildTableName($class) without its warning
    fn build_table_name(class: &str) -> String {
        match Self::spec(class).and_then(|s| s.table_name) {
            Some(t) => t.to_string(),
            None => class.trim_matches('\\').replace('\\', "_"),
        }
    }

    /// cacheTableNames(): once, buildTableName() of every DataObject class, which shows the table name
    /// warning (DBSchemaManager::showTableNameWarning()) for a namespaced class with a table and no
    /// table_name config (no class here is TestOnly); two classes with one table panic (LogicException)
    fn cache_table_names() {
        thread_local! {
            static TABLE_NAMES_CACHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if TABLE_NAMES_CACHED.with(|c| c.replace(true)) {
            return;
        }
        let mut table_names: Vec<(&str, String)> = vec![];
        for class in Self::registered_classes() {
            if class == DATA_OBJECT {
                continue;
            }
            let table = Self::build_table_name(class);
            if Self::spec(class).and_then(|s| s.table_name).is_none() && class.contains('\\') && Self::class_has_table(class) {
                crate::orm::connect::db_schema_manager::show_table_name_warning(&table, class);
            }
            // Check for conflicts: a configuration error, thrown as LogicException by PHP
            if let Some((conflict, _)) = table_names.iter().find(|(_, t)| *t == table) {
                panic!("LogicException: Multiple classes (\"{class}\", \"{conflict}\") map to the same table: \"{table}\"");
            }
            table_names.push((class, table));
        }
    }

    /// DataObjectSchema::classForField(): the class whose table holds the field (fixed fields: the base class)
    pub fn class_for_field(class: &str, field: &str) -> Option<String> {
        if class == DATA_OBJECT || Self::spec(class).is_none() {
            return None;
        }
        if matches!(field, "ID" | "ClassName" | "LastEdited" | "Created") {
            return Some(Self::base_data_class(class));
        }
        Self::ancestry(class).into_iter().rev().find(|c| Self::database_fields(c).iter().any(|(f, _)| f == field))
    }

    /// DataObjectSchema::tableForField()
    pub fn table_for_field(class: &str, field: &str) -> Option<String> {
        Self::class_for_field(class, field).map(|c| Self::table_name(&c))
    }

    /// DataObjectSchema::sqlColumnForField(): `"{prefix}Table"."Field"`
    pub fn sql_column_for_field(class: &str, field: &str, table_prefix: &str) -> Result<String, String> {
        let table = Self::table_for_field(class, field).ok_or_else(|| format!("\"{field}\" is not a field on class \"{class}\""))?;
        Ok(format!("\"{table_prefix}{table}\".\"{field}\""))
    }

    /// DataObjectSchema::baseDataTable()
    pub fn base_data_table(class: &str) -> String {
        Self::table_name(&Self::base_data_class(class))
    }

    /// The has_one config of a class including the has_ones its extensions add (get_extra_config)
    pub fn has_one_uninherited(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let mut out: Vec<(String, String)> = spec.has_one.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let r = registry().read().unwrap();
        for e in spec.extensions {
            if let Some(x) = r.extensions.get(e) {
                for (n, c) in x.extra_has_one(class) {
                    if !out.iter().any(|(k, _)| *k == n) {
                        out.push((n, c));
                    }
                }
            }
        }
        out
    }

    /// The has_many relations of `class` itself: its extensions' (the lower priority config, merged first) and its own
    pub fn has_many_uninherited(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let mut out: Vec<(String, String)> = vec![];
        let r = registry().read().unwrap();
        for e in spec.extensions {
            if let Some(x) = r.extensions.get(e) {
                out.extend(x.extra_has_many(class));
            }
        }
        for (n, c) in spec.has_many {
            match out.iter_mut().find(|(k, _)| k == n) {
                Some(slot) => slot.1 = c.to_string(),
                None => out.push((n.to_string(), c.to_string())),
            }
        }
        out
    }

    /// The many_many relations of `class` itself (its own and its extensions')
    pub fn many_many_uninherited(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let mut out: Vec<(String, String)> = spec.many_many.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let r = registry().read().unwrap();
        for e in spec.extensions {
            if let Some(x) = r.extensions.get(e) {
                for (n, c) in x.extra_many_many(class) {
                    if !out.iter().any(|(k, _)| *k == n) {
                        out.push((n, c));
                    }
                }
            }
        }
        out
    }

    /// The belongs_to relations of `class` itself: its extensions' and its own (`private static $belongs_to`)
    pub fn belongs_to_uninherited(class: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        if let Some(spec) = Self::spec(class) {
            let r = registry().read().unwrap();
            for e in spec.extensions {
                if let Some(x) = r.extensions.get(e) {
                    out.extend(x.extra_belongs_to(class));
                }
            }
        }
        for (n, c) in Self::hooks(class).map(|h| h.belongs_to()).unwrap_or(&[]) {
            match out.iter_mut().find(|(k, _)| k == n) {
                Some(slot) => slot.1 = c.to_string(),
                None => out.push((n.to_string(), c.to_string())),
            }
        }
        out
    }

    /// DataObjectSchema::belongsToComponent($class, $component, $classOnly): the class (or "Class.HasOneName")
    /// of a belongs_to relation of the class or an ancestor
    pub fn belongs_to_component(class: &str, component: &str, class_only: bool) -> Option<String> {
        let spec = Self::ancestry(class).iter().rev().flat_map(|c| Self::belongs_to_uninherited(c)).find(|(n, _)| n == component).map(|(_, s)| s)?;
        Some(if class_only { spec.split('.').next().unwrap_or_default().to_string() } else { spec })
    }

    /// DataObjectSchema::manyManyComponent() for a `many_many` with `through` (a join class): the
    /// through relations every DataObject gets from an extension (SiteTreeLinkTracking's LinkTracking,
    /// FileLinkTracking's FileTracking). parseManyManyComponent() / checkManyManyFieldClass() errors as Err
    pub fn many_many_through_component(class: &str, component: &str) -> Result<Option<ManyManyComponent>, String> {
        if Self::spec(class).is_none() && class != DATA_OBJECT {
            return Ok(None);
        }
        // a through relation declared on the class or an ancestor (its own `many_many` config)
        for c in Self::ancestry(class).iter() {
            if let Some(t) = Self::spec(c).and_then(|s| s.many_many_through.iter().find(|t| t.name == component)) {
                return Self::parse_through_component(c, t).map(Some);
            }
        }
        let Some(t) = DATA_OBJECT_MANY_MANY_THROUGH.read().unwrap().iter().find(|t| t.name == component).cloned() else {
            return Ok(None);
        };
        Self::parse_through_component(DATA_OBJECT, &t).map(Some)
    }

    /// parseManyManyComponent() of a `through` spec declared on `parent_class` (checkManyManyFieldClass()
    /// errors as Err)
    fn parse_through_component(parent_class: &str, t: &ThroughSpec) -> Result<ManyManyComponent, String> {
        let component = t.name;
        let field_class = |key: &str, relation: &str| -> Result<String, String> {
            let Some(relation_class) = Self::has_one_component(t.through, relation) else {
                return Err(format!(
                    "InvalidArgumentException: many_many through relation {parent_class}.{component} {key} references a field name {}::{relation} which is not a has_one",
                    t.through
                ));
            };
            if relation_class == DATA_OBJECT && key != "from" {
                return Err(format!(
                    "InvalidArgumentException: many_many through relation {parent_class}.{component} {key} references a polymorphic field {}::{relation} which is not supported",
                    t.through
                ));
            }
            Ok(relation_class)
        };
        let parent = field_class("from", t.from)?;
        let child = field_class("to", t.to)?;
        Ok(ManyManyComponent {
            relation_class: "SilverStripe\\ORM\\ManyManyThroughList",
            parent_field: format!("{}{}", t.from, if parent == DATA_OBJECT { "" } else { "ID" }),
            parent_class: parent,
            child_class: child,
            child_field: format!("{}ID", t.to),
            join: t.through.to_string(),
        })
    }

    /// DataObjectSchema::manyManyComponent() with the `through` relations: a join table many_many, else
    /// a `through` one (many_many_component() only knows the join table ones)
    pub fn many_many_component_any(class: &str, component: &str) -> Result<Option<ManyManyComponent>, String> {
        if let Some(c) = Self::many_many_component(class, component) {
            return Ok(Some(c));
        }
        Self::many_many_through_component(class, component)
    }

    /// DataObjectSchema::manyManyComponent(): the join table and keys of a many_many (or belongs_many_many)
    /// relation of the class or an ancestor
    pub fn many_many_component(class: &str, name: &str) -> Option<ManyManyComponent> {
        for c in Self::ancestry(class).iter() {
            if let Some((_, child)) = Self::many_many_uninherited(c).into_iter().find(|(n, _)| n == name) {
                // automatic scaffolded many_many table (parseManyManyComponent())
                let class_table = Self::table_name(c);
                let child_field = if *c == child { "ChildID".to_string() } else { format!("{}ID", Self::table_name(&child)) };
                return Some(ManyManyComponent {
                    relation_class: "SilverStripe\\ORM\\ManyManyList",
                    parent_class: c.to_string(),
                    child_class: child,
                    join: format!("{class_table}_{name}"),
                    parent_field: format!("{class_table}ID"),
                    child_field,
                });
            }
            let Some((child, relation)) = Self::parse_belongs_many_many_component(c, name) else { continue };
            // Build inverse relationship from other many_many (a through one too), and swap parent/child
            let other = Self::many_many_component_any(&child, &relation).ok().flatten()?;
            return Some(ManyManyComponent {
                relation_class: other.relation_class,
                parent_class: other.child_class,
                child_class: other.parent_class,
                join: other.join,
                parent_field: other.child_field,
                child_field: other.parent_field,
            });
        }
        None
    }

    /// parseBelongsManyManyComponent(): the `belongs_many_many` of the class itself (uninherited) named
    /// `component` as (child class, its many_many name): `Class.Relation`, or the inverse
    /// many_many of the child class that points at this class (getManyManyInverseRelationship())
    fn parse_belongs_many_many_component(class: &str, component: &str) -> Option<(String, String)> {
        let spec = Self::spec(class)?.belongs_many_many.iter().find(|(n, _)| *n == component).map(|(_, s)| *s)?;
        let (child, relation) = match spec.split_once('.') {
            Some((c, r)) => (c.to_string(), Some(r.to_string())),
            None => (spec.to_string(), None),
        };
        let relation = relation.or_else(|| Self::many_many_uninherited(&child).into_iter().find(|(_, target)| target == class).map(|(n, _)| n))?;
        Some((child, relation))
    }

    /// DataObjectSchema::manyManyExtraFieldsForComponent(): the `many_many_extraFields` of a relation
    /// (config inherited from the ancestry), for a belongs_many_many those of the inverse many_many
    pub fn many_many_extra_fields_for_component(class: &str, component: &str) -> Option<Vec<(String, String)>> {
        // Get directly declared many_many_extraFields
        for c in Self::ancestry(class).iter().rev() {
            if let Some(h) = Self::hooks(c) {
                if let Some((_, fields)) = h.many_many_extra_fields().iter().find(|(n, _)| *n == component) {
                    return Some(fields.iter().map(|(f, s)| (f.to_string(), s.to_string())).collect());
                }
            }
        }
        // If not belongs_many_many then there are no components
        for c in Self::ancestry(class).iter().rev() {
            if let Some((child, relation)) = Self::parse_belongs_many_many_component(c, component) {
                // Reverse relationship and find extrafields from child class
                return Self::many_many_extra_fields_for_component(&child, &relation);
            }
        }
        None
    }

    /// The defaults the extensions applied to `class` itself add (get_extra_config)
    pub fn extension_defaults(class: &str) -> Vec<(String, PhpValue)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let r = registry().read().unwrap();
        spec.extensions.iter().filter_map(|e| r.extensions.get(e)).flat_map(|x| x.extra_defaults(class)).collect()
    }

    /// Extensible::hasExtension(): the extension is applied to the class or an ancestor
    pub fn has_extension(class: &str, extension: &str) -> bool {
        Self::ancestry(class).iter().filter_map(|c| Self::spec(c)).any(|s| s.extensions.contains(&extension))
    }

    /// The table a query reads for a class in a reading stage (Versioned::augmentSQLStage renames
    /// the tables of staged classes to `{table}_Live`)
    pub fn stage_table(class: &str, stage: crate::orm::Stage) -> String {
        let table = Self::table_name(class);
        for e in Self::extensions(class) {
            if let Some(t) = e.stage_table(&table, stage) {
                return t;
            }
        }
        table
    }

    /// Database fields of one class's table (DataObjectSchema::cacheDatabaseFields, uninherited)
    pub fn database_fields_uninherited(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        Self::database_fields_of(class, spec, spec.db)
    }

    /// DataObjectSchema::databaseFields($class, false) exactly as PHP builds it for the schema:
    /// from the `$db` config as declared (DataObjectHooks::schema_db(): composite and generated
    /// fields the ClassSpec flattens or leaves out), composite fields appended after the has_ones.
    /// dev/build builds tables and indexes from this.
    pub fn database_fields(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let db = Self::hooks(class).and_then(|h| h.schema_db()).unwrap_or(spec.db);
        Self::database_fields_of(class, spec, db)
    }

    fn database_fields_of(class: &str, spec: &ClassSpec, db: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = if spec.parent == DATA_OBJECT {
            FIXED_FIELDS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
        } else {
            vec![("ID".into(), "PrimaryKey".into())]
        };
        // extension config is merged before the class config (Versioned's Version comes before Title)
        let extra: Vec<(String, String)> = {
            let r = registry().read().unwrap();
            spec.extensions.iter().rev().filter_map(|e| r.extensions.get(e)).flat_map(|x| x.extra_db(class)).collect()
        };
        for (n, s) in extra {
            if !out.iter().any(|(k, _)| *k == n) {
                out.push((n, s));
            }
        }
        for (n, s) in db {
            if !is_composite_spec(s) {
                out.push((n.to_string(), s.to_string()));
            }
        }
        for (n, c) in Self::has_one_uninherited(class) {
            if c != DATA_OBJECT {
                out.push((format!("{n}ID"), "ForeignKey".into()));
            }
        }
        // Merge composite fields into DB (PolymorphicForeignKey: `{name}ID` Int, `{name}Class` DBClassName)
        for (n, spec) in Self::composite_fields_of(class, db) {
            let f = crate::orm::field_type::db_field_schema::SchemaField::create(&spec, &n);
            for (nested, nested_spec) in f.composite_database_fields().unwrap_or(&[]) {
                out.push((format!("{n}{nested}"), nested_spec.clone()));
            }
        }
        // Prevent field-less tables with only 'ID'
        if out.len() < 2 {
            out.clear();
        }
        out
    }

    /// DataObjectSchema::classHasTable()
    pub fn class_has_table(class: &str) -> bool {
        !Self::database_fields_uninherited(class).is_empty()
    }

    /// DataObjectSchema::fieldSpec($class, $field, UNINHERITED)
    pub fn field_spec_uninherited(class: &str, field: &str) -> Option<String> {
        Self::database_fields_uninherited(class).into_iter().find(|(n, _)| n == field).map(|(_, s)| s)
    }

    /// DataObjectSchema::fieldSpecs($class): all fields of the class and its ancestors
    pub fn field_specs(class: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for c in Self::ancestry(class) {
            for (n, s) in Self::database_fields_uninherited(&c) {
                if !out.iter().any(|(k, _)| *k == n) {
                    out.push((n, s));
                }
            }
        }
        out
    }

    /// DataObjectSchema::fieldSpecs($class, $options): `options` is a bitmask of UNINHERITED (2),
    /// DB_ONLY (1) and INCLUDE_CLASS (4); fields of each class in the ancestry (or only the class),
    /// its database fields then its composite fields (unless DB_ONLY), later classes overwriting
    pub fn field_specs_with_options(class: &str, options: i64) -> Vec<(String, String)> {
        let uninherited = options & UNINHERITED == UNINHERITED;
        let db_only = options & DB_ONLY == DB_ONLY;
        let include_class = options & INCLUDE_CLASS == INCLUDE_CLASS;
        let classes = if uninherited { vec![class.to_string()] } else { Self::ancestry(class) };
        let mut db: Vec<(String, String)> = vec![];
        for table_class in classes {
            // Skip irrelevant parent classes
            if Self::spec(&table_class).is_none() {
                continue;
            }
            let mut fields = Self::database_fields(&table_class);
            if !db_only {
                php_array_merge(&mut fields, Self::composite_fields_uninherited(&table_class));
            }
            let prefix = if include_class { format!("{table_class}.") } else { String::new() };
            php_array_merge(&mut db, fields.into_iter().map(|(n, s)| (n, format!("{prefix}{s}"))).collect());
        }
        db
    }

    /// DataObjectSchema::fieldSpec($class, $field, $options)
    pub fn field_spec_with_options(class: &str, field: &str, options: i64) -> Option<String> {
        Self::field_specs_with_options(class, options).into_iter().find(|(n, _)| n == field).map(|(_, s)| s)
    }

    /// DataObjectSchema::databaseFields($class, $aggregated): the class's own fields, then those of its
    /// ancestors it doesn't have (array_merge($fields, array_diff_key($parentFields, $fields)))
    pub fn database_fields_aggregated(class: &str, aggregated: bool) -> Vec<(String, String)> {
        if class == DATA_OBJECT {
            return vec![];
        }
        let fields = Self::database_fields(class);
        Self::merge_parent(class, fields, aggregated, Self::database_fields_aggregated)
    }

    /// DataObjectSchema::compositeFields($class, $aggregated)
    pub fn composite_fields(class: &str, aggregated: bool) -> Vec<(String, String)> {
        if class == DATA_OBJECT {
            return vec![];
        }
        let fields = Self::composite_fields_uninherited(class);
        Self::merge_parent(class, fields, aggregated, Self::composite_fields)
    }

    fn merge_parent(
        class: &str,
        mut fields: Vec<(String, String)>,
        aggregated: bool,
        of_parent: fn(&str, bool) -> Vec<(String, String)>,
    ) -> Vec<(String, String)> {
        if !aggregated {
            return fields;
        }
        let Some(parent) = Self::spec(class).map(|s| s.parent).filter(|p| *p != DATA_OBJECT) else { return fields };
        for (n, s) in of_parent(parent, true) {
            if !fields.iter().any(|(k, _)| *k == n) {
                fields.push((n, s));
            }
        }
        fields
    }

    /// DataObjectSchema::hasManyComponent($class, $component, $classOnly): the has_many config merged
    /// over the ancestry (subclasses override), the class without the `.HasOne` part if `class_only`
    pub fn has_many_component_spec(class: &str, component: &str, class_only: bool) -> Option<String> {
        let spec = Self::ancestry(class).iter().rev().flat_map(|c| Self::has_many_uninherited(c)).find(|(n, _)| n == component).map(|(_, s)| s)?;
        Some(if class_only { spec.split('.').next().unwrap_or_default().to_string() } else { spec })
    }

    /// DataObjectSchema::hasOneComponentHandlesMultipleRelations(): no has_one here is declared
    /// `multirelational`
    pub fn has_one_component_handles_multiple_relations(_class: &str, _component: &str) -> bool {
        false
    }

    /// DataObjectSchema::unaryComponent(): the class of a has_one, else of a belongs_to
    pub fn unary_component(class: &str, component: &str) -> Option<String> {
        Self::has_one_component(class, component).filter(|c| !c.is_empty()).or_else(|| Self::belongs_to_component(class, component, true))
    }

    /// DataObjectSchema::fieldSpec($class, $field)
    pub fn field_spec(class: &str, field: &str) -> Option<String> {
        Self::field_specs(class).into_iter().find(|(n, _)| n == field).map(|(_, s)| s)
    }

    /// DataObjectSchema::hasOneComponent()
    pub fn has_one_component(class: &str, name: &str) -> Option<String> {
        Self::ancestry(class)
            .iter()
            .flat_map(|c| Self::has_one_uninherited(c))
            .find(|(n, _)| n == name)
            .map(|(_, c)| c)
    }

    /// DataObject::getRelationClass($relationName): the class of a many_many, has_one, has_many or belongs_to
    pub fn get_relation_class(class: &str, name: &str) -> Option<String> {
        // Parse many_many, which can have an array instead of a class name
        if let Some(c) = Self::many_many_component(class, name) {
            return Some(c.child_class);
        }
        // Parse has_one, which can have an array instead of a class name
        if let Some(c) = Self::has_one_component(class, name) {
            return Some(c);
        }
        // Go through all remaining relationship configuration fields.
        let remote = Self::ancestry(class).iter().flat_map(|c| Self::has_many_uninherited(c)).find(|(n, _)| n == name).map(|(_, s)| s);
        if let Some(remote) = remote {
            // If dot notation is present, extract just the first part that contains the class.
            return Some(remote.split('.').next().unwrap_or("").to_string());
        }
        Self::belongs_to_component(class, name, true)
    }

    /// DataObjectSchema::hasManyComponent() + getRemoteJoinField(): (class, foreign key column)
    pub fn has_many_component(class: &str, name: &str) -> Option<(String, String)> {
        let spec = Self::ancestry(class)
            .iter()
            .flat_map(|c| Self::has_many_uninherited(c))
            .find(|(n, _)| n == name)
            .map(|(_, s)| s)?;
        let (remote, rel) = match spec.split_once('.') {
            Some((c, r)) => (c.to_string(), Some(r.to_string())),
            None => (spec, None),
        };
        let rel = match rel {
            Some(r) => r,
            None => {
                // the has_one on the remote class that points back to this class (or an ancestor)
                let anc = Self::ancestry(class);
                Self::ancestry(&remote)
                    .iter()
                    .flat_map(|c| Self::has_one_uninherited(c))
                    .find(|(_, c)| anc.contains(c))
                    .map(|(n, _)| n)?
            }
        };
        Some((remote, format!("{rel}ID")))
    }

    /// DataObjectSchema::getBelongsToAndHasManyDetails() for a has_many: (remote class, join field,
    /// polymorphic). The join field is `{HasOne}ID`, or the has_one name of a polymorphic has_one.
    pub fn has_many_details(class: &str, component: &str) -> Result<(String, String, bool), String> {
        Self::belongs_to_and_has_many_details(class, component, "has_many")
    }

    /// getBelongsToAndHasManyDetails($class, $component, $type): (remote class, join field, polymorphic)
    pub fn belongs_to_and_has_many_details(class: &str, component: &str, kind: &str) -> Result<(String, String, bool), String> {
        let spec = if kind == "has_many" {
            Self::ancestry(class)
                .iter()
                .rev()
                .flat_map(|c| Self::has_many_uninherited(c))
                .find(|(n, _)| *n == component)
                .map(|(_, s)| s)
        } else {
            Self::belongs_to_component(class, component, false)
        }
        .ok_or_else(|| format!("Unknown {kind} component '{component}' on class '{class}'"))?;
        let (remote_class, mut remote_field) = match spec.split_once('.') {
            Some((c, f)) => (c.to_string(), Some(f.to_string())),
            None => (spec, None),
        };
        // Reference remote has_one to check against (the config merged over the ancestry)
        let remote_relations: Vec<(String, String)> = Self::ancestry(&remote_class).iter().flat_map(|c| Self::has_one_uninherited(c)).collect();
        if remote_field.is_none() {
            // look for remote has_one joins on this class or any parent classes (DataObject last)
            let mut ancestry = Self::ancestry(class);
            ancestry.insert(0, DATA_OBJECT.to_string());
            'outer: for a in ancestry.iter().rev() {
                for (name, target) in remote_relations.iter().rev() {
                    if target == a {
                        remote_field = Some(name.clone());
                        break 'outer;
                    }
                }
            }
        }
        let Some(remote_field) = remote_field else {
            let mut message = format!("No has_one found on class '{remote_class}'");
            if kind == "has_many" {
                message.push_str(&format!(", the has_many relation from '{class}' to '{remote_class}' requires a has_one on '{remote_class}'"));
            }
            return Err(message);
        };
        let Some((_, target)) = remote_relations.iter().find(|(n, _)| *n == remote_field) else {
            return Err(format!("Missing expected has_one named '{remote_field}' on class '{remote_class}' referenced by {kind} named '{component}' on class {class}"));
        };
        let polymorphic = target == DATA_OBJECT;
        let join_field = if polymorphic { remote_field } else { format!("{remote_field}ID") };
        Ok((remote_class, join_field, polymorphic))
    }

    /// DataObjectSchema::compositeFields($class, false): composite `db` fields and polymorphic has_ones
    pub fn composite_fields_uninherited(class: &str) -> Vec<(String, String)> {
        let Some(spec) = Self::spec(class) else { return vec![] };
        let db = Self::hooks(class).and_then(|h| h.schema_db()).unwrap_or(spec.db);
        Self::composite_fields_of(class, db)
    }

    fn composite_fields_of(class: &str, db: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> =
            db.iter().filter(|(_, s)| is_composite_spec(s)).map(|(n, s)| (n.to_string(), s.to_string())).collect();
        for (n, c) in Self::has_one_uninherited(class) {
            if c == DATA_OBJECT {
                out.push((n, "PolymorphicForeignKey".into()));
            }
        }
        out
    }

    /// DataObjectSchema::fieldSpecs($class, UNINHERITED): database fields and composite fields
    pub fn field_specs_with_composite_uninherited(class: &str) -> Vec<(String, String)> {
        let mut out = Self::database_fields(class);
        for (n, s) in Self::composite_fields_uninherited(class) {
            match out.iter_mut().find(|(k, _)| *k == n) {
                Some(e) => e.1 = s,
                None => out.push((n, s)),
            }
        }
        out
    }

    /// DataObjectSchema::getTableNames(): table name of every data class
    pub fn get_table_names() -> Vec<(String, String)> {
        crate::core::class_info::ClassInfo::subclasses_for(DATA_OBJECT, false)
            .into_iter()
            .filter(|c| Self::spec(c).is_some())
            .map(|c| {
                let t = Self::table_name(&c);
                (c, t)
            })
            .collect()
    }

    /// DataObjectSchema::tableClass(): the class of a table (also `_Live` / `_Versions` tables)
    pub fn table_class(table: &str) -> Option<String> {
        let tables = Self::get_table_names();
        let find = |t: &str| tables.iter().find(|(_, n)| n == t).map(|(c, _)| c.clone());
        if let Some(c) = find(table) {
            return Some(c);
        }
        let re = regex::Regex::new(r"(?i)^(?P<class>.+)(_[^_]+)$").unwrap();
        let mut t = table.to_string();
        while let Some(m) = re.captures(&t) {
            t = m["class"].to_string();
            if let Some(c) = find(&t) {
                return Some(c);
            }
        }
        None
    }

    /// DataObjectSchema::databaseIndexes()
    pub fn database_indexes(class: &str, aggregated: bool) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexReq)> {
        if class == DATA_OBJECT || Self::spec(class).is_none() {
            return vec![];
        }
        let mut indexes = Self::cache_database_indexes(class);
        if aggregated {
            if let Some(parent) = Self::spec(class).map(|s| s.parent).filter(|p| *p != DATA_OBJECT) {
                // array_merge(): parent entries overwrite in place, new ones are appended
                for (k, v) in Self::database_indexes(parent, true) {
                    match indexes.iter_mut().find(|(n, _)| *n == k) {
                        Some(e) => e.1 = v,
                        None => indexes.push((k, v)),
                    }
                }
            }
        }
        indexes
    }

    /// cacheDatabaseIndexes(): sort indexes, then the fields' default indexes, then `indexes` config
    fn cache_database_indexes(class: &str) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexReq)> {
        use crate::orm::connect::db_schema_manager::IndexReq;
        let mut out: Vec<(String, IndexReq)> = vec![];
        let mut merge = |list: Vec<(String, IndexReq)>| {
            for (k, v) in list {
                match out.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => e.1 = v,
                    None => out.push((k, v)),
                }
            }
        };
        merge(Self::build_sort_database_indexes(class).into_iter().map(|(k, v)| (k, IndexReq::Spec(v))).collect());
        merge(Self::cache_default_database_indexes(class).into_iter().map(|(k, v)| (k, IndexReq::Spec(v))).collect());
        merge(Self::build_custom_database_indexes(class));
        out
    }

    /// cacheDefaultDatabaseIndexes(): getIndexSpecs() of each field
    fn cache_default_database_indexes(class: &str) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexSpec)> {
        let mut out = vec![];
        for (field, spec) in Self::field_specs_with_composite_uninherited(class) {
            let f = crate::orm::field_type::db_field_schema::SchemaField::create(&spec, &field);
            if let Some(i) = f.get_index_specs() {
                out.push((field, i));
            }
        }
        out
    }

    /// buildCustomDatabaseIndexes()
    fn build_custom_database_indexes(class: &str) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexReq)> {
        use crate::orm::connect::db_schema_manager::{IndexReq, IndexSpec};
        let Some(hooks) = Self::hooks(class) else { return vec![] };
        // FulltextSearchable::get_extra_config(): the extension's `SearchFields` index merges before the class's own
        let extension = crate::search::fulltext_searchable::search_fields(class)
            .map(|columns| ("SearchFields".to_string(), IndexReq::Spec(IndexSpec { ty: "fulltext".into(), columns })));
        extension.into_iter().chain(hooks
            .indexes()
            .iter()
            .map(|(name, cfg)| {
                let cols = |c: &[&str]| c.iter().map(|x| x.to_string()).collect::<Vec<_>>();
                let req = match cfg {
                    IndexConfig::False => IndexReq::False,
                    IndexConfig::True => IndexReq::Spec(IndexSpec { ty: "index".into(), columns: vec![name.to_string()] }),
                    IndexConfig::Columns(c) => IndexReq::Spec(IndexSpec { ty: "index".into(), columns: cols(c) }),
                    IndexConfig::Spec { ty, columns } => IndexReq::Spec(IndexSpec {
                        ty: ty.unwrap_or("index").to_string(),
                        columns: columns.map(cols).unwrap_or_else(|| vec![name.to_string()]),
                    }),
                };
                (name.to_string(), req)
            }))
            .collect()
    }

    /// buildSortDatabaseIndexes()
    fn build_sort_database_indexes(class: &str) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexSpec)> {
        let Some(sort) = Self::hooks(class).and_then(|h| h.default_sort_config()) else { return vec![] };
        Self::derive_index_from_sort(&Self::table_name(class), &Self::database_fields(class), sort, SORT_INDEX_MODE_BOTH)
    }

    /// deriveIndexFromSort() with its `$indexMode` check (the message of its InvalidArgumentException)
    pub fn derive_index_from_sort_checked(
        table_name: &str,
        fields: &[(String, String)],
        sort: &str,
        mode: &str,
    ) -> Result<Vec<(String, crate::orm::connect::db_schema_manager::IndexSpec)>, String> {
        if ![SORT_INDEX_MODE_NONE, SORT_INDEX_MODE_BOTH, SORT_INDEX_MODE_COMPOSITE, SORT_INDEX_MODE_SINGLE].contains(&mode) {
            return Err("$indexMode must be one of the DataObjectSchema::SORT_INDEX_MODE_* constant values".into());
        }
        Ok(Self::derive_index_from_sort(table_name, fields, sort, mode))
    }

    /// normaliseSort() of an array sort (`['Col' => 'DESC']` or `['Col DESC']`) as the string sort it
    /// is equivalent to: its entries `Col DIR` joined with commas
    pub fn normalised_sort_array(sort: &[(String, String)]) -> String {
        sort.iter()
            .map(|(k, v)| if k.parse::<f64>().is_ok() { v.clone() } else { format!("{k} {v}") })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// DataObjectSchema::deriveIndexFromSort() (a string sort)
    pub fn derive_index_from_sort(
        table_name: &str,
        fields: &[(String, String)],
        sort: &str,
        mode: &str,
    ) -> Vec<(String, crate::orm::connect::db_schema_manager::IndexSpec)> {
        use crate::orm::connect::db_schema_manager::IndexSpec;
        if sort.is_empty() || mode == SORT_INDEX_MODE_NONE {
            return vec![];
        }
        let mut add_composite = mode == SORT_INDEX_MODE_BOTH || mode == SORT_INDEX_MODE_COMPOSITE;
        let add_single = mode == SORT_INDEX_MODE_BOTH || mode == SORT_INDEX_MODE_SINGLE;
        let mut composite: Vec<(String, String)> = vec![];
        let mut indexes: Vec<(String, IndexSpec)> = vec![];
        // normaliseSort(): split on commas outside brackets
        let mut parts = vec![];
        let mut depth = 0;
        let mut cur = String::new();
        for ch in sort.chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(std::mem::take(&mut cur));
                    continue;
                }
                _ => {}
            }
            cur.push(ch);
        }
        parts.push(cur);
        let re = regex::Regex::new(r#"(?i)^("?(?P<table>[^"\s]+)"?\.)?"?(?P<column>[^"\s]+)"?(\s+(?P<direction>asc|desc)(ending)?)?$"#).unwrap();
        for value in parts {
            let Some(m) = re.captures(value.trim()) else { continue };
            let table = m.name("table").map(|x| x.as_str().trim_matches('"')).unwrap_or("");
            let column = m["column"].trim_matches('"').to_string();
            let dir = m.name("direction").map(|d| d.as_str()).unwrap_or("ASC");
            if !table.is_empty() && table.to_lowercase() != table_name.to_lowercase() {
                add_composite = false;
                continue;
            }
            let set = |list: &mut Vec<(String, String)>, k: &str, v: String| match list.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = v,
                None => list.push((k.to_string(), v)),
            };
            if column == "ID" {
                if add_composite {
                    set(&mut composite, &column, format!("{column} {dir}"));
                }
                continue;
            }
            let Some((_, spec)) = fields.iter().find(|(n, _)| *n == column) else {
                add_composite = false;
                continue;
            };
            if crate::orm::field_type::db_field_schema::SchemaField::create(spec, &column).is_text() {
                add_composite = false;
                continue;
            }
            if add_single {
                match indexes.iter_mut().find(|(n, _)| *n == column) {
                    Some(e) => e.1 = IndexSpec { ty: "index".into(), columns: vec![column.clone()] },
                    None => indexes.push((column.clone(), IndexSpec { ty: "index".into(), columns: vec![column.clone()] })),
                }
            }
            if add_composite {
                set(&mut composite, &column, format!("{column} {dir}"));
            }
        }
        if composite.last().map(|(k, _)| k == "ID").unwrap_or(false) {
            composite.pop();
        }
        if !composite.is_empty() && (!add_single || composite.len() > 1) {
            indexes.push((
                "default_sort_composite".into(),
                IndexSpec { ty: "index".into(), columns: composite.into_iter().map(|(_, v)| v).collect() },
            ));
        }
        indexes
    }
}
