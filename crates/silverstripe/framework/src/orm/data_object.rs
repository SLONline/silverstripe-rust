//! SilverStripe\ORM\DataObject – a record with PHP's change tracking and the write/delete
//! sequence of DataObject::write() / delete() (preWrite → writeBaseRecord → writeManipulation →
//! Database::manipulate, onBeforeDelete → SQLDelete per queried table).
//!
//! The class of a record is data (`ClassName`); its behaviour comes from the `DataObjectHooks` of
//! each class in its ancestry (the overridden PHP methods) and its `Extension`s.

use std::collections::HashMap;

use crate::forms::validation::ValidationResult;
use crate::orm::connect::database::{self, table_mut, Manipulation};
use crate::orm::data_list::DataList;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::field_type::db_field::{set_field, DBField};
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_list::ManyManyList;
use crate::orm::unsaved_relation_list::{RelationTarget, UnsavedRelationList};
use crate::orm::queries::sql_conditional_expression::pred;
use crate::orm::queries::sql_delete::SQLDelete;
use crate::orm::queries::sql_expression::SQLExpressionTrait;
use crate::orm::{db_now, DataStore};
use crate::php_serialize::PhpValue;

/// `DataObject::CHANGE_STRICT`: a field whose type changed but whose value did not (e.g. `1` to `"1"`)
pub const CHANGE_STRICT: u8 = 1;
/// `DataObject::CHANGE_VALUE`: a field whose value changed
pub const CHANGE_VALUE: u8 = 2;

/// PHP class name of `ValidationException`
pub const VALIDATION_EXCEPTION: &str = "SilverStripe\\Core\\Validation\\ValidationException";
/// PHP class name of `LogicException`
pub const LOGIC_EXCEPTION: &str = "LogicException";
/// PHP class name of `InvalidArgumentException`
pub const INVALID_ARGUMENT_EXCEPTION: &str = "InvalidArgumentException";
/// PHP class name of `DatabaseException`
pub const DATABASE_EXCEPTION: &str = "SilverStripe\\ORM\\Connect\\DatabaseException";
/// SilverStripe\\ORM\\UnexpectedDataException (ChangeSetItem::calculateChangeType() for data in a state it can't handle)
pub const UNEXPECTED_DATA_EXCEPTION: &str = "SilverStripe\\ORM\\UnexpectedDataException";

/// An exception thrown by write()/delete() (class name + message, like PHP's)
#[derive(Debug, Clone)]
pub struct OrmError {
    /// PHP class name of the exception
    pub class: &'static str,
    /// the exception message
    pub message: String,
    /// the validation result of a `ValidationException`
    pub result: Option<ValidationResult>,
}

impl OrmError {
    /// a LogicException
    pub fn logic(message: impl Into<String>) -> Self {
        OrmError { class: LOGIC_EXCEPTION, message: message.into(), result: None }
    }

    /// InvalidArgumentException
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        OrmError { class: INVALID_ARGUMENT_EXCEPTION, message: message.into(), result: None }
    }

    /// a DatabaseException; a DataStore error (`"<DatabaseException class>: <message>"`) keeps its class
    pub fn db(message: impl Into<String>) -> Self {
        let message = message.into();
        match crate::orm::connect::database_exception::DatabaseException::parse(&message) {
            Some(d) => OrmError { class: d.class, message: d.message, result: None },
            None => OrmError { class: DATABASE_EXCEPTION, message, result: None },
        }
    }

    /// new ValidationException($result): the first message, with the additional info
    pub fn validation(result: ValidationResult, model_class: &str, record_id: i64) -> Self {
        let mut message = "Validation error".to_string();
        if let Some(m) = result.messages.first() {
            message = m.message.clone();
            if !m.field_name.is_empty() {
                message.push_str(&format!(" - fieldName: {}", m.field_name));
            }
            message.push_str(&format!(", recordID: {record_id}, dataClass: {model_class}"));
        }
        OrmError { class: VALIDATION_EXCEPTION, message, result: Some(result) }
    }
}

impl OrmError {
    /// new ValidationException($result) for a result without model class: the first message only
    pub fn validation_plain(result: ValidationResult) -> Self {
        let message = result.messages.first().map(|m| m.message.clone()).unwrap_or_else(|| "Validation error".into());
        OrmError { class: VALIDATION_EXCEPTION, message, result: Some(result) }
    }
}

impl std::fmt::Display for OrmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.class, self.message)
    }
}

impl From<String> for OrmError {
    /// an "InvalidArgumentException: …" / "LogicException: …" error is that exception; a DataStore
    /// error (`"<DatabaseException class>: <message>"`) keeps its class
    fn from(e: String) -> Self {
        if let Some(m) = e.strip_prefix("InvalidArgumentException: ") {
            return OrmError::invalid_argument(m);
        }
        if let Some(m) = e.strip_prefix("LogicException: ") {
            return OrmError::logic(m);
        }
        match crate::orm::connect::database_exception::DatabaseException::parse(&e) {
            Some(d) => OrmError { class: d.class, message: d.message, result: None },
            None => OrmError { class: DATABASE_EXCEPTION, message: e, result: None },
        }
    }
}

/// The methods a DataObject subclass overrides. Each runs after its parent's
/// (`parent::onBeforeWrite()` first), the extension hooks run inside DataObject's own.
pub trait DataObjectHooks: Sync {
    /// `implements HiddenClass` (SilverStripe\ORM\HiddenClass): a class that should not be shown in
    /// the CMS (left out of Hierarchy::allowedChildren() and class dropdowns)
    fn hidden_class(&self) -> bool {
        false
    }
    /// an override of singular_name() for `class` (this class or a subclass); None = DataObject's
    fn singular_name(&self, _class: &str) -> Option<String> {
        None
    }
    /// an override of plural_name() for `class` (this class or a subclass); None = DataObject's
    fn plural_name(&self, _class: &str) -> Option<String> {
        None
    }
    /// ModelData::__set(): a `set<Field>()` setter; true when the class has one
    fn set_property(&self, _ds: &DataStore, _obj: &mut DataObject, _name: &str, _value: &PhpValue) -> bool {
        false
    }
    /// validate(): adds the class's own validation errors to `result`
    fn validate(&self, _ds: &DataStore, _obj: &DataObject, _result: &mut ValidationResult) {}
    /// validate() is overridden without calling parent::validate(): no DBField validators and a
    /// ValidationResult without model class (the exception message has no record info)
    fn validate_replaces_parent(&self) -> bool {
        false
    }
    /// onAfterSkippedWrite()
    fn on_after_skipped_write(&self, _ds: &DataStore, _obj: &mut DataObject) {}
    /// onBeforeWrite(); an error aborts the write
    fn on_before_write(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterWrite()
    fn on_after_write(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onBeforeDelete(); an error aborts the delete
    fn on_before_delete(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterDelete()
    fn on_after_delete(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onBeforeDuplicate($original, &$doWrite, &$relations) of this class, called on the clone
    fn on_before_duplicate(&self, _ds: &DataStore, _clone: &mut DataObject, _original: &DataObject, _do_write: &mut bool, _relations: &mut Option<Vec<String>>) {}
    /// onAfterDuplicate($original, $doWrite, $relations), called on the clone
    fn on_after_duplicate(&self, _ds: &DataStore, _clone: &mut DataObject, _original: &DataObject, _do_write: bool, _relations: &Option<Vec<String>>) -> Result<(), OrmError> {
        Ok(())
    }
    /// a flushCache() override of this class (File::flushCache() resets its shortcode caches); runs
    /// before DataObject::flushCache() (parent::flushCache())
    fn flush_cache(&self, _ds: &DataStore, _obj: &mut DataObject, _persistent: bool) {}
    /// any other hook method invoked by name (`$obj->invokeWithExtensions('onAfterPublish')`)
    fn on_hook(&self, _ds: &DataStore, _obj: &mut DataObject, _hook: &str) -> Result<(), OrmError> {
        Ok(())
    }
    /// true when the class's override of `hook` does its own work before calling parent::hook()
    /// (DataObject's version, which runs the extensions); the default is parent:: first
    fn extensions_after(&self, _hook: &str) -> bool {
        false
    }
    /// a public method subclasses may override (`$obj->syncLinkTracking()`): Some when this class
    /// declares it (DataObject::call_method resolves from the leaf class up)
    fn method(&self, _ds: &DataStore, _obj: &mut DataObject, _name: &str) -> Option<Result<(), OrmError>> {
        None
    }
    /// a getField() override of this class (VirtualPage reads the virtualised fields from its source):
    /// Some when this class answers for the field (DataObject::get_field_in resolves from the leaf class up)
    fn get_field(&self, _ds: &DataStore, _obj: &DataObject, _field: &str) -> Option<Result<PhpValue, OrmError>> {
        None
    }
    /// a `get{Name}()` method of this class a template calls (ViewLayerData → hasMethod(), case
    /// insensitive): Some when this class declares it; `name` is lower-cased without `get`
    fn getter(&self, _ds: &DataStore, _obj: &DataObject, _name: &str) -> Option<PhpValue> {
        None
    }
    /// `private static $owns` of this class (RecursivePublishable merges it over the ancestry)
    fn owns(&self) -> &'static [&'static str] {
        &[]
    }
    /// `private static $owned_by` of this class (RecursivePublishable::findOwners() merges it over the ancestry)
    fn owned_by(&self) -> &'static [&'static str] {
        &[]
    }
    /// `private static $default_sort` of this class (a column of its table)
    fn default_sort(&self) -> Option<&'static str> {
        None
    }
    /// `private static $default_sort` as configured (the SQL string), for the sort indexes of dev/build
    fn default_sort_config(&self) -> Option<&'static str> {
        self.default_sort()
    }
    /// `private static $db` exactly as PHP declares it, when the ClassSpec's `db` differs (a composite
    /// such as DBFile flattened into its columns, a DBGenerated column left out): the table dev/build
    /// creates is built from it
    fn schema_db(&self) -> Option<&'static [(&'static str, &'static str)]> {
        None
    }
    /// `private static $default_classname` (DBClassName default of a base class)
    fn default_classname(&self) -> Option<&'static str> {
        None
    }
    /// `private static $indexes` of this class (uninherited)
    fn indexes(&self) -> &'static [(&'static str, crate::orm::data_object_schema::IndexConfig)] {
        &[]
    }
    /// `private static $belongs_to` of this class: name => "Class" or "Class.HasOneName"
    fn belongs_to(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }
    /// `private static $many_many_extraFields` of this class
    fn many_many_extra_fields(&self) -> &'static [(&'static str, &'static [(&'static str, &'static str)])] {
        &[]
    }
    /// `private static $create_table_options` (the MySQLDatabase entry)
    fn create_table_options(&self) -> Option<&'static str> {
        None
    }
    /// requireDefaultRecords() of this class, run after DataObject::requireDefaultRecords() (the
    /// `default_records` config and the extensions' onRequireDefaultRecords)
    fn require_default_records(&self, _ds: &DataStore, _class: &str) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterBuild() of this class (before the extensions' onAfterBuild)
    fn on_after_build(&self, _ds: &DataStore, _class: &str) {}
}

/// A DataObject class without overrides
pub struct NoHooks;
impl DataObjectHooks for NoHooks {}

/// SilverStripe\Core\Extension hooks used by DataObject
pub trait Extension: Sync {
    /// get_extra_config(): has_one relations the extension adds to its owner
    fn extra_has_one(&self, _class: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// get_extra_config(): db fields the extension adds to the class it is applied to
    fn extra_db(&self, _class: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// get_extra_config(): has_many relations the extension adds to the class it is applied to
    fn extra_has_many(&self, _class: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// get_extra_config(): many_many relations the extension adds to the class it is applied to
    fn extra_many_many(&self, _class: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// get_extra_config(): belongs_to relations the extension adds to the class it is applied to
    fn extra_belongs_to(&self, _class: &str) -> Vec<(String, String)> {
        vec![]
    }
    /// get_extra_config(): defaults the extension adds to the class it is applied to
    fn extra_defaults(&self, _class: &str) -> Vec<(String, PhpValue)> {
        vec![]
    }
    /// augmentSQL(): the table a query reads for `table` in the given reading stage (Versioned `_Live`)
    fn stage_table(&self, _table: &str, _stage: crate::orm::Stage) -> Option<String> {
        None
    }
    /// augmentDataQueryCreation(): query params a new data query of the class starts with
    fn augment_data_query_creation(&self, _params: &mut Vec<(String, String)>, _stage: crate::orm::Stage) {}
    /// augmentSQL(): rewrite a DataQuery's SQLSelect for its query params (`Versioned.mode`, …)
    fn augment_sql(&self, _query: &mut crate::orm::queries::sql_select::SQLSelect, _params: &[(String, String)], _class: &str) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterPopulateDefaults()
    fn on_after_populate_defaults(&self, _ds: &DataStore, _obj: &mut DataObject) {}
    /// updateValidate(): adds the extension's validation errors to `result`
    fn update_validate(&self, _ds: &DataStore, _obj: &DataObject, _result: &mut ValidationResult) {}
    /// onBeforeWrite(); an error aborts the write
    fn on_before_write(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// augmentWrite(): changes the write manipulation (Versioned writes its _Versions and _Live rows here)
    fn augment_write(&self, _ds: &DataStore, _obj: &mut DataObject, _manipulation: &mut Manipulation) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterWrite()
    fn on_after_write(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterSkippedWrite()
    fn on_after_skipped_write(&self, _ds: &DataStore, _obj: &mut DataObject) {}
    /// onBeforeDelete(); an error aborts the delete
    fn on_before_delete(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// updateDeleteTables(): the tables a delete removes the record from
    fn update_delete_tables(&self, _ds: &DataStore, _obj: &DataObject, _tables: &mut Vec<String>) {}
    /// onAfterDelete()
    fn on_after_delete(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), OrmError> {
        Ok(())
    }
    /// onBeforeDuplicate($original, &$doWrite, &$relations) the extension adds, called on the clone
    fn on_before_duplicate(&self, _ds: &DataStore, _clone: &mut DataObject, _original: &DataObject, _do_write: &mut bool, _relations: &mut Option<Vec<String>>) {}
    /// onAfterDuplicate($original, $doWrite, $relations), called on the clone
    fn on_after_duplicate(&self, _ds: &DataStore, _clone: &mut DataObject, _original: &DataObject, _do_write: bool, _relations: &Option<Vec<String>>) -> Result<(), OrmError> {
        Ok(())
    }
    /// onFlushCache(): ModelData::flushCache() extends it (Hierarchy, Versioned, InheritedPermissionFlusher)
    fn on_flush_cache(&self, _ds: &DataStore, _obj: &mut DataObject) {}
    /// any other extension hook invoked by name (`$this->extend('onAfterPublish')`)
    fn on_hook(&self, _ds: &DataStore, _obj: &mut DataObject, _hook: &str) -> Result<(), OrmError> {
        Ok(())
    }
    /// `private static $owns` the extension adds to the class it is applied to
    fn owns(&self) -> &'static [&'static str] {
        &[]
    }
    /// augmentDatabase(): extra tables of the class the extension is applied to (Versioned `_Live`, `_Versions`)
    fn augment_database(&self, _ds: &DataStore, _class: &str, _sm: &mut dyn crate::orm::connect::db_schema_manager::DBSchemaManager) {}
    /// onRequireDefaultRecords()
    fn on_require_default_records(&self, _ds: &DataStore, _class: &str) -> Result<(), OrmError> {
        Ok(())
    }
    /// onAfterBuild()
    fn on_after_build(&self, _ds: &DataStore, _class: &str) {}
    /// a many_many `through` relation the extension adds (`$owner->$relation()`)
    fn many_many_through(&self, _owner: &DataObject, _relation: &str) -> Option<crate::orm::many_many_through_list::ManyManyThroughList> {
        None
    }
}

/// an ordered `$this->record` / `$this->original` array
pub type Record = Vec<(String, PhpValue)>;

fn rec_get<'a>(r: &'a Record, k: &str) -> Option<&'a PhpValue> {
    r.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// `SilverStripe\ORM\DataObject`: one record of a class, its loaded fields and changes
#[derive(Clone, Debug)]
pub struct DataObject {
    class: String,
    record: Record,
    original: Record,
    changed: HashMap<String, u8>,
    change_forced: bool,
    /// `$unsavedRelations`: has_many / many_many lists of a record without an ID
    unsaved_relations: Vec<(String, UnsavedRelationList)>,
    /// `$eagerLoadedData`: relations loaded by DataList::eagerLoad()
    eager_loaded_data: Vec<(String, crate::orm::eager_loaded_list::EagerLoaded)>,
    /// `$sourceQueryParams`: the query parameters of the list the record was read from
    source_query_params: Option<Vec<(String, String)>>,
    /// `$joinRecord`: the join record of a many_many through relation
    join_record: Option<Box<DataObject>>,
}

impl DataObject {
    /// DataObject::requireDefaultRecords() as a class inherits it: the `default_records` config and
    /// the extensions' onRequireDefaultRecords (DataObject's own part, which every override calls
    /// first through parent::), then the overrides of the ancestry from the base class down
    pub fn require_default_records(ds: &DataStore, class: &str) -> Result<(), OrmError> {
        for e in DataObjectSchema::extensions(class) {
            e.on_require_default_records(ds, class)?;
        }
        for c in DataObjectSchema::ancestry(class) {
            if let Some(h) = DataObjectSchema::hooks(&c) {
                h.require_default_records(ds, class)?;
            }
        }
        Ok(())
    }

    /// DataObject::onAfterBuild(): the class's override, then the extensions'
    pub fn on_after_build(ds: &DataStore, class: &str) {
        for c in DataObjectSchema::ancestry(class).iter().rev() {
            if let Some(h) = DataObjectSchema::hooks(c) {
                h.on_after_build(ds, class);
            }
        }
        for e in DataObjectSchema::extensions(class) {
            e.on_after_build(ds, class);
        }
    }

    /// DataObject::requireTable(): the table of `class`, its many_many join tables, then the
    /// extensions' augmentDatabase()
    pub fn require_table(ds: &DataStore, class: &str, sm: &mut dyn crate::orm::connect::db_schema_manager::DBSchemaManager) {
        use crate::orm::connect::db_schema_manager::{require_table, IndexReq, IndexSpec};
        use crate::orm::data_object_schema::SORT_INDEX_MODE_COMPOSITE;
        let table = DataObjectSchema::table_name(class);
        let fields = DataObjectSchema::database_fields(class);
        let indexes = DataObjectSchema::database_indexes(class, false);
        let hooks = DataObjectSchema::hooks(class);
        if !fields.is_empty() {
            let has_auto_inc_pk = DataObjectSchema::spec(class).map(|s| s.parent == crate::orm::data_object_schema::DATA_OBJECT).unwrap_or(false);
            let options = hooks.and_then(|h| h.create_table_options()).map(|s| s.to_string());
            require_table(sm, &table, &fields, &indexes, has_auto_inc_pk, options);
        } else {
            sm.dont_require_table(&table);
        }
        // Build any child tables for many_many items
        let extras = hooks.map(|h| h.many_many_extra_fields()).unwrap_or(&[]);
        for (component, _) in DataObjectSchema::many_many_uninherited(class) {
            let Some(c) = DataObjectSchema::many_many_component(class, &component) else { continue };
            // Skip if backed by actual class
            if DataObjectSchema::spec(&c.join).is_some() {
                continue;
            }
            let mut many_many_fields = vec![(c.parent_field.clone(), "Int".to_string()), (c.child_field.clone(), "Int".to_string())];
            if let Some((_, extra)) = extras.iter().find(|(n, _)| *n == component) {
                for (n, s) in extra.iter() {
                    match many_many_fields.iter_mut().find(|(k, _)| k == n) {
                        Some(e) => e.1 = s.to_string(),
                        None => many_many_fields.push((n.to_string(), s.to_string())),
                    }
                }
            }
            let mut parent_cols = vec![c.parent_field.clone()];
            let mut child_cols = vec![c.child_field.clone()];
            // the join table has no class, so it has no default_sort config: deriveIndexFromSort() is
            // only reached for a join table named after a class with one
            if let Some(sort) = DataObjectSchema::hooks(&c.join).and_then(|h| h.default_sort_config()) {
                let sort_index = DataObjectSchema::derive_index_from_sort(&c.join, &many_many_fields, sort, SORT_INDEX_MODE_COMPOSITE);
                if let Some((_, idx)) = sort_index.iter().find(|(n, _)| n == "default_sort_composite") {
                    let new_parent = idx.columns.clone();
                    if new_parent[0].starts_with(&format!("{} ", c.parent_field)) {
                        parent_cols.remove(0);
                    }
                    parent_cols.extend(new_parent);
                    let mut new_child = idx.columns.clone();
                    if new_child[0].starts_with(&format!("{} ", c.child_field)) {
                        new_child.remove(0);
                    }
                    child_cols.extend(new_child);
                }
            }
            let many_many_indexes = vec![
                (c.parent_field.clone(), IndexReq::Spec(IndexSpec { ty: "index".into(), columns: parent_cols })),
                (c.child_field.clone(), IndexReq::Spec(IndexSpec { ty: "index".into(), columns: child_cols })),
            ];
            require_table(sm, &c.join, &many_many_fields, &many_many_indexes, true, None);
        }
        // Let any extensions make their own database fields
        for e in DataObjectSchema::extensions(class) {
            e.augment_database(ds, class, sm);
        }
    }

    /// `Class::create()` – a new record with defaults (DataObject::__construct CREATE_OBJECT)
    pub fn create(ds: &DataStore, class: &str) -> DataObject {
        let mut o = DataObject {
            class: class.to_string(),
            record: vec![
                ("ID".into(), PhpValue::Int(0)),
                ("ClassName".into(), PhpValue::Str(class.into())),
                ("RecordClassName".into(), PhpValue::Str(class.into())),
            ],
            original: vec![],
            changed: HashMap::new(),
            change_forced: false,
            unsaved_relations: vec![],
            eager_loaded_data: vec![],
            source_query_params: Some(vec![]),
            join_record: None,
        };
        o.original = o.record.clone();
        o.populate_defaults(ds);
        o.changed.clear();
        o.change_forced = false;
        o
    }

    /// A record loaded from the database (CREATE_HYDRATED)
    pub fn hydrated(class: &str, record: Record) -> DataObject {
        DataObject { class: class.to_string(), original: record.clone(), record, changed: HashMap::new(), change_forced: false, unsaved_relations: vec![], eager_loaded_data: vec![], source_query_params: Some(vec![]), join_record: None }
    }

    /// DataObject::get_by_id()
    pub fn get_by_id(ds: &DataStore, class: &str, id: i64) -> Result<Option<DataObject>, OrmError> {
        DataList::create(class).by_id(ds, id)
    }

    /// The record's class (PHP `$this->ClassName` before a class change is written)
    pub fn class(&self) -> &str {
        &self.class
    }

    /// DataObject::getObsoleteClassName(): the `ClassName` field when that class no longer exists
    /// (the record was then created as the list's class), else null
    pub fn get_obsolete_class_name(&self) -> PhpValue {
        let class_name = self.get_field("ClassName");
        if !crate::core::class_info::ClassInfo::exists(&class_name.to_php_string()) {
            return class_name;
        }
        PhpValue::Null
    }

    /// DataObject::getClassName(): the `ClassName` field, or the instance's class when that class no
    /// longer exists
    pub fn get_class_name(&self) -> String {
        let class_name = self.get_field("ClassName").to_php_string();
        if !crate::core::class_info::ClassInfo::exists(&class_name) {
            return self.class.clone();
        }
        class_name
    }

    /// DataObject::singular_name() of `class`: its `singular_name` config, else the short class name
    /// split into words before capitals (`ucwords(trim(strtolower(...)))`)
    pub fn singular_name_of(class: &str) -> String {
        if let Some(n) = DataObjectSchema::ancestry(class).iter().rev().find_map(|c| DataObjectSchema::hooks(c).and_then(|h| h.singular_name(class))) {
            return n;
        }
        if let Some(name) = crate::core::config::config::Config::for_class(class).get_string("singular_name").filter(|n| !n.is_empty() && n != "0") {
            return name;
        }
        let short = class.rsplit('\\').next().unwrap_or(class);
        let mut spaced = String::new();
        let chars: Vec<char> = short.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            // preg_replace('/_?([A-Z])/', ' $1')
            if chars[i] == '_' && chars.get(i + 1).is_some_and(|c| c.is_ascii_uppercase()) {
                i += 1;
            }
            if chars[i].is_ascii_uppercase() {
                spaced.push(' ');
            }
            spaced.push(chars[i]);
            i += 1;
        }
        ucwords(spaced.to_ascii_lowercase().trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0B')))
    }

    /// DataObject::plural_name() of `class`: its `plural_name` config, else the singular name with
    /// `y` after a consonant replaced by `ie`, plus `s` (`ucfirst`)
    pub fn plural_name_of(class: &str) -> String {
        if let Some(n) = DataObjectSchema::ancestry(class).iter().rev().find_map(|c| DataObjectSchema::hooks(c).and_then(|h| h.plural_name(class))) {
            return n;
        }
        if let Some(name) = crate::core::config::config::Config::for_class(class).get_string("plural_name").filter(|n| !n.is_empty() && n != "0") {
            return name;
        }
        let mut name = Self::singular_name_of(class);
        // preg_match('/[^aeiou]y$/i', $name)
        let b = name.as_bytes();
        if b.len() >= 2 && b[b.len() - 1].eq_ignore_ascii_case(&b'y') && !b"aeiouAEIOU".contains(&b[b.len() - 2]) && b[b.len() - 2] != b'\n' {
            name.truncate(name.len() - 1);
            name.push_str("ie");
        }
        ucfirst(&format!("{name}s"))
    }

    /// DataObject::singular_name()
    pub fn singular_name(&self) -> String {
        Self::singular_name_of(&self.class)
    }

    /// DataObject::plural_name()
    pub fn plural_name(&self) -> String {
        Self::plural_name_of(&self.class)
    }

    /// DataObject::i18n_singular_name(): `_t('<class>.SINGULARNAME', singular_name())`
    pub fn i18n_singular_name(&self) -> String {
        crate::i18n::i18n::I18n::t(&format!("{}.SINGULARNAME", self.class), Some(&self.singular_name()), &[])
    }

    /// DataObject::i18n_plural_name(): `_t('<class>.PLURALNAME', plural_name())`
    pub fn i18n_plural_name(&self) -> String {
        crate::i18n::i18n::I18n::t(&format!("{}.PLURALNAME", self.class), Some(&self.plural_name()), &[])
    }

    /// DataObject::i18n_pluralise($count): `_t('<class>.PLURALS', 'one <singular>|{count} <plural>')`
    pub fn i18n_pluralise(&self, count: i64) -> String {
        let default = format!("one {}|{{count}} {}", self.i18n_singular_name(), self.i18n_plural_name());
        crate::i18n::i18n::I18n::t(&format!("{}.PLURALS", self.class), Some(&default), &[("count", count.to_string())])
    }

    /// DataObject::database_extensions($class): the class's own (uninherited) `database_extensions`
    /// config, None (PHP false) when empty
    pub fn database_extensions(class: &str) -> Option<::config::value::ConfigValue> {
        crate::core::config::config::Config::for_class(class).uninherited("database_extensions").filter(|v| !v.is_empty())
    }

    /// DataObject::getGeneralSearchFieldName(): the `general_search_field_name` config (`q`)
    pub fn get_general_search_field_name(&self) -> String {
        crate::core::config::config::Config::for_class(&self.class).get_string("general_search_field_name").unwrap_or_default()
    }

    /// The raw field values (PHP `$record`)
    pub fn record(&self) -> &Record {
        &self.record
    }

    /// DataObject::populateDefaults()
    pub fn populate_defaults(&mut self, ds: &DataStore) {
        for class in DataObjectSchema::ancestry(&self.class.clone()).iter().rev() {
            let Some(spec) = DataObjectSchema::spec(class) else { continue };
            // the class config, then what its extensions add (the class config wins)
            let mut defaults: Vec<(String, PhpValue)> = spec.defaults.iter().map(|(n, v)| (n.to_string(), v.value())).collect();
            for (n, v) in DataObjectSchema::extension_defaults(class) {
                if !defaults.iter().any(|(k, _)| *k == n) {
                    defaults.push((n, v));
                }
            }
            for (name, value) in defaults {
                if self.get_field(&name).is_null() {
                    self.set(ds, &name, value);
                }
            }
        }
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_after_populate_defaults(ds, self);
        }
    }

    /// DataObject::baseClass()
    pub fn base_class(&self) -> String {
        DataObjectSchema::base_data_class(&self.class)
    }

    /// DataObject::baseTable()
    pub fn base_table(&self) -> String {
        DataObjectSchema::base_data_table(&self.class)
    }

    /// DataObject::forceChange(): mark every field changed so the next write writes all of them
    pub fn force_change(&mut self) {
        for (field, _) in DataObjectSchema::field_specs(&self.class) {
            if rec_get(&self.record, &field).is_none_or(|v| v.is_null()) {
                self.set_record(&field, PhpValue::Null);
            }
        }
        self.change_forced = true;
    }

    /// ModelData::invokeWithExtensions($method): the class method (and the overridden ones), then the extensions
    pub fn invoke_with_extensions(&mut self, ds: &DataStore, hook: &str) -> Result<(), OrmError> {
        for class in DataObjectSchema::ancestry(&self.class.clone()) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_hook(ds, self, hook)?;
            }
        }
        self.extend(ds, hook)
    }

    /// `$obj->$name()`: the most derived class declaring the method; None if no class does
    pub fn call_method(&mut self, ds: &DataStore, name: &str) -> Option<Result<(), OrmError>> {
        for class in DataObjectSchema::ancestry(&self.class.clone()).iter().rev() {
            if let Some(h) = DataObjectSchema::hooks(class) {
                if let Some(r) = h.method(ds, self, name) {
                    return Some(r);
                }
            }
        }
        None
    }

    /// `$obj->getField($field)` with the getField() overrides of the class ancestry (needs the store)
    pub fn get_field_in(&self, ds: &DataStore, field: &str) -> Result<PhpValue, OrmError> {
        for class in DataObjectSchema::ancestry(&self.class).iter().rev() {
            if let Some(h) = DataObjectSchema::hooks(class) {
                if let Some(r) = h.get_field(ds, self, field) {
                    return r;
                }
            }
        }
        Ok(self.get_field(field))
    }

    /// Extensible::extend($method)
    pub fn extend(&mut self, ds: &DataStore, hook: &str) -> Result<(), OrmError> {
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_hook(ds, self, hook)?;
        }
        Ok(())
    }

    /// The `ID` field as an integer (0 for an unsaved record)
    pub fn id(&self) -> i64 {
        self.get_field("ID").to_int()
    }

    /// DataObject::isInDB()
    pub fn is_in_db(&self) -> bool {
        let id = self.get_field("ID");
        id.is_numeric() && id.to_float() > 0.0
    }

    /// DataObject::exists()
    pub fn exists(&self) -> bool {
        self.is_in_db()
    }

    /// DataObject::getField()
    pub fn get_field(&self, field: &str) -> PhpValue {
        rec_get(&self.record, field).cloned().unwrap_or(PhpValue::Null)
    }

    /// `$obj->$field` as a string
    pub fn get_str(&self, field: &str) -> String {
        self.get_field(field).to_php_string()
    }

    /// `$obj->$name = $value` (ModelData::__set: a class setter, else setField)
    pub fn set(&mut self, ds: &DataStore, name: &str, value: PhpValue) {
        for class in DataObjectSchema::ancestry(&self.class.clone()).iter().rev() {
            if let Some(h) = DataObjectSchema::hooks(class) {
                if h.set_property(ds, self, name, &value) {
                    return;
                }
            }
        }
        // DataObject's own setter: setClassName() (method names are case-insensitive)
        if name.eq_ignore_ascii_case("ClassName") {
            self.set_class_name(&value.to_php_string());
            return;
        }
        self.set_field(name, value);
    }

    /// DataObject::setField()
    /// DataObject::setCastedField(): through the field's DBField (setValue(), saveInto()) when it has one
    pub fn set_casted_field(&mut self, ds: &DataStore, name: &str, value: PhpValue) {
        match self.db_object(name) {
            Some(mut f) => {
                f.set_value(value);
                self.set(ds, name, f.value);
            }
            None => self.set(ds, name, value),
        }
    }

    /// DataObject::setField(): sets a field and records the change; a `<Relation>ID` value of a has_one also resets that component
    pub fn set_field(&mut self, field: &str, value: PhpValue) {
        let mut field = field.to_string();
        // Support component assignment via field setter (by ID)
        if DataObjectSchema::has_one_component(&self.class, &field).is_some() && value.is_numeric() {
            field.push_str("ID");
        }
        self.set_field_value(&field, value);
    }

    fn set_field_value(&mut self, field: &str, value: PhpValue) {
        let orig = rec_get(&self.original, field);
        if orig.is_none_or(|o| !o.strict_eq(&value)) {
            // At the very least, the type has changed
            let mut level = CHANGE_STRICT;
            if (orig.is_none() && value.truthy()) || orig.is_some_and(|o| !o.loose_eq(&value)) {
                // Value has changed as well, not just the type
                level = CHANGE_VALUE;
            }
            self.changed.insert(field.to_string(), level);
        } else {
            // Value has been restored to its original, remove any record of the change
            self.changed.remove(field);
        }
        // Value is saved regardless, since the change detection relates to the last write
        match self.record.iter_mut().find(|(n, _)| n == field) {
            Some(f) => f.1 = value,
            None => self.record.push((field.to_string(), value)),
        }
    }

    /// DataObject::getChangedFields($databaseFieldsOnly = false, $changeLevel)
    pub fn get_changed_fields(&self, change_level: u8) -> Vec<(String, u8)> {
        let changed: Vec<(String, u8)> = if self.change_forced && change_level <= CHANGE_STRICT {
            self.record.iter().filter(|(k, _)| k != "Version").map(|(k, _)| (k.clone(), CHANGE_STRICT)).collect()
        } else {
            self.record
                .iter()
                .filter_map(|(k, _)| self.changed.get(k).map(|l| (k.clone(), *l)))
                .chain(self.changed.iter().filter(|(k, _)| rec_get(&self.record, k).is_none()).map(|(k, l)| (k.clone(), *l)))
                .collect()
        };
        changed.into_iter().filter(|(_, l)| change_level <= CHANGE_STRICT || *l >= change_level).collect()
    }

    /// DataObject::isChanged($fieldName)
    pub fn is_changed(&self, field: Option<&str>, change_level: u8) -> bool {
        let changed = self.get_changed_fields(change_level);
        match field {
            None => !changed.is_empty(),
            Some(f) => changed.iter().any(|(k, _)| k == f),
        }
    }

    /// DataObject::dbObject()
    pub fn db_object(&self, field: &str) -> Option<DBField> {
        let spec = DataObjectSchema::field_spec(&self.class, field)?;
        Some(DBField::create_field(&spec, self.get_field(field), field))
    }

    /// DataObject::validate(): DBField validators, extensions' updateValidate, class validate()
    pub fn validate(&self, ds: &DataStore) -> ValidationResult {
        let mut result = ValidationResult::new();
        if !self.validate_replaces_parent() {
            for (field, _) in DataObjectSchema::field_specs(&self.class) {
                if let Some(f) = self.db_object(&field) {
                    result.combine_and(&f.validate());
                }
            }
        }
        for e in DataObjectSchema::extensions(&self.class) {
            e.update_validate(ds, self, &mut result);
        }
        for class in DataObjectSchema::ancestry(&self.class) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.validate(ds, self, &mut result);
            }
        }
        result
    }

    fn validate_replaces_parent(&self) -> bool {
        DataObjectSchema::ancestry(&self.class).iter().filter_map(|c| DataObjectSchema::hooks(c)).any(|h| h.validate_replaces_parent())
    }

    /// onAfterSkippedWrite(): the class overrides, then the extensions
    fn on_after_skipped_write(&mut self, ds: &DataStore) {
        for class in DataObjectSchema::ancestry(&self.class.clone()) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_after_skipped_write(ds, self);
            }
        }
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_after_skipped_write(ds, self);
        }
    }

    /// DataObject::onBeforeWrite() and the overrides of the class ancestry
    fn on_before_write(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        let ancestry = DataObjectSchema::ancestry(&self.class.clone());
        let first = |c: &String| DataObjectSchema::hooks(c).is_some_and(|h| h.extensions_after("onBeforeWrite"));
        // overrides that do their work before parent::onBeforeWrite() (leaf first)
        for class in ancestry.iter().rev().filter(|c| first(c)) {
            if let Some(h) = DataObjectSchema::hooks(class) {
                h.on_before_write(ds, self)?;
            }
        }
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_before_write(ds, self)?;
        }
        for class in ancestry.iter().filter(|c| !first(c)) {
            if let Some(h) = DataObjectSchema::hooks(class) {
                h.on_before_write(ds, self)?;
            }
        }
        Ok(())
    }

    fn on_after_write(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_after_write(ds, self)?;
        }
        for class in DataObjectSchema::ancestry(&self.class.clone()) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_after_write(ds, self)?;
            }
        }
        Ok(())
    }

    /// DataObject::preWrite()
    fn pre_write(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        // validateWrite(): validation can only be disabled at the global level, not per-model
        let enabled = !matches!(
            crate::core::config::config::Config::for_class("SilverStripe\\ORM\\DataObject").uninherited("validation_enabled"),
            Some(::config::value::ConfigValue::Bool(false))
        );
        let result = if enabled { self.validate(ds) } else { ValidationResult::new() };
        if !result.is_valid {
            self.on_after_skipped_write(ds);
            if self.validate_replaces_parent() {
                return Err(OrmError::validation_plain(result));
            }
            return Err(OrmError::validation(result, &self.class, self.id()));
        }
        self.on_before_write(ds)
    }

    /// DataObject::prepareManipulationTable()
    fn prepare_manipulation_table(&self, base_table: &str, now: &str, is_new: bool, m: &mut Manipulation, class: &str) {
        let table = DataObjectSchema::table_name(class);
        let changed = self.get_changed_fields(CHANGE_STRICT);
        let t = table_mut(m, &table);
        t.fields.clear();
        for (field, value) in &self.record {
            if !changed.iter().any(|(k, l)| k == field && *l > 0) || (table == base_table && field == "ID") {
                continue;
            }
            if DataObjectSchema::field_spec_uninherited(class, field).is_none() {
                continue;
            }
            let f = self.db_object(field).unwrap_or_else(|| DBField::create_field("Varchar", value.clone(), field));
            f.write_to_manipulation(&mut t.fields);
        }
        // Ensure update of Created and LastEdited columns
        if table == base_table {
            set_field(&mut t.fields, "LastEdited", PhpValue::Str(now.into()));
            if is_new {
                let created = match rec_get(&self.record, "Created") {
                    Some(c) if !c.is_empty() => c.clone(),
                    _ => PhpValue::Str(now.into()),
                };
                set_field(&mut t.fields, "Created", created);
                set_field(&mut t.fields, "ClassName", PhpValue::Str(self.class.clone()));
            }
        }
        t.command = if is_new { "insert" } else { "update" }.into();
        t.class = class.into();
        t.id = self.is_in_db().then(|| self.id());
    }

    /// DataObject::writeBaseRecord()
    fn write_base_record(&mut self, ds: &DataStore, base_table: &str, now: &str) -> Result<(), OrmError> {
        if self.is_in_db() {
            return Ok(());
        }
        let mut m = Manipulation::new();
        let base_class = DataObjectSchema::base_data_class(&self.class);
        self.prepare_manipulation_table(base_table, now, true, &mut m, &base_class);
        database::manipulate(ds, &m)?;
        self.changed.insert("ID".into(), CHANGE_VALUE);
        let id = ds.prepared("SELECT LAST_INSERT_ID()", &[])?;
        let id = id.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()).unwrap_or(0);
        match self.record.iter_mut().find(|(n, _)| n == "ID") {
            Some(f) => f.1 = PhpValue::Int(id),
            None => self.record.push(("ID".into(), PhpValue::Int(id))),
        }
        Ok(())
    }

    /// DataObject::writeManipulation()
    fn write_manipulation(&mut self, ds: &DataStore, base_table: &str, now: &str, is_new: bool) -> Result<(), OrmError> {
        let mut m = Manipulation::new();
        for class in DataObjectSchema::ancestry(&self.class) {
            self.prepare_manipulation_table(base_table, now, is_new, &mut m, &class);
        }
        for e in DataObjectSchema::extensions(&self.class) {
            e.augment_write(ds, self, &mut m)?;
        }
        // New records have their insert into the base data table done first
        if is_new {
            table_mut(&mut m, base_table).command = "update".into();
        }
        database::manipulate(ds, &m)?;
        Ok(())
    }

    /// DataObject::write(): returns the ID
    pub fn write(&mut self, ds: &DataStore) -> Result<i64, OrmError> {
        let now = db_now();
        self.pre_write(ds)?;
        let is_new = !self.is_in_db();
        // updateChanges($isNewRecord)
        let has_changes = if is_new {
            for (k, _) in &self.record {
                self.changed.insert(k.clone(), CHANGE_VALUE);
            }
            true
        } else {
            self.is_changed(None, CHANGE_STRICT)
        };
        if has_changes || is_new {
            if rec_get(&self.record, "Created").is_none_or(|c| c.is_null()) {
                self.set_record("Created", PhpValue::Str(now.clone()));
            }
            self.set_record("LastEdited", PhpValue::Str(now.clone()));
            let base_table = DataObjectSchema::base_data_table(&self.class);
            // a violated unique index is a ValidationException
            let written = self.write_base_record(ds, &base_table, &now).and_then(|_| self.write_manipulation(ds, &base_table, &now, is_new));
            if let Err(e) = written {
                return Err(match duplicate_entry(&e) {
                    Some((key, value)) => OrmError::validation_plain(self.build_validation_result_for_duplicate_entry(&key, &value)),
                    None => e,
                });
            }
            // If there's any relations that couldn't be saved before, save them now (we have an ID here)
            self.write_relations(ds)?;
            self.on_after_write(ds)?;
            self.changed.clear();
            self.change_forced = false;
            self.original = self.record.clone();
        } else {
            self.on_after_skipped_write(ds);
        }
        // Clears the cache for this class so cached queries return the correct object.
        self.flush_cache(ds, true);
        Ok(self.id())
    }

    /// DataObject::buildValidationResultForDuplicateEntry() (en_US texts)
    fn build_validation_result_for_duplicate_entry(&self, key: &str, value: &str) -> ValidationResult {
        use crate::orm::connect::db_schema_manager::IndexReq;
        let single_name = default_singular_name(&self.class);
        let columns = DataObjectSchema::database_indexes(&self.class, true)
            .into_iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| match v {
                IndexReq::Spec(spec) => Some(spec.columns),
                IndexReq::False => None,
            })
            .unwrap_or_default();
        let label = |c: &str| crate::forms::form_field::name_to_label(c);
        let mut result = ValidationResult::new();
        match columns.len() {
            0 => result.add_error(&format!("Cannot create duplicate {single_name}"), "error"),
            1 => result.add_field_error(
                &columns[0],
                &format!("Cannot create duplicate {single_name} with \"{}\" set to \"{value}\"", label(&columns[0])),
                "error",
            ),
            _ => {
                let names: Vec<String> = columns.iter().map(|c| label(c)).collect();
                result.add_error(
                    &format!("Cannot create duplicate {single_name} - at least one of the following fields need to be changed: {}", names.join(", ")),
                    "error",
                )
            }
        }
        result
    }

    fn set_record(&mut self, field: &str, value: PhpValue) {
        match self.record.iter_mut().find(|(n, _)| n == field) {
            Some(f) => f.1 = value,
            None => self.record.push((field.to_string(), value)),
        }
    }

    /// DataObject::delete()
    pub fn delete(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        // DataObject::onBeforeDelete(): extensions, cascade_deletes, then the class overrides
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_before_delete(ds, self)?;
        }
        for name in self.cascade_deletes() {
            for mut o in self.related(ds, &name)? {
                o.delete(ds)?;
            }
        }
        for class in DataObjectSchema::ancestry(&self.class.clone()) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_before_delete(ds, self)?;
            }
        }
        if !self.get_field("ID").truthy() {
            return Err(OrmError::logic("DataObject::delete() called on a DataObject without an ID"));
        }
        let mut tables = DataList::create(&self.class).finalised_tables_in(ds.get_stage());
        for e in DataObjectSchema::extensions(&self.class) {
            e.update_delete_tables(ds, self, &mut tables);
        }
        for table in tables {
            let delete = SQLDelete::create(&format!("\"{table}\""), vec![pred("\"ID\"", PhpValue::Int(self.id()))])?;
            delete.execute(ds)?;
        }
        // Remove this item out of any caches
        self.flush_cache(ds, true);
        let ancestry = DataObjectSchema::ancestry(&self.class.clone());
        let class_first = ancestry.iter().filter_map(|c| DataObjectSchema::hooks(c)).any(|h| h.extensions_after("onAfterDelete"));
        if !class_first {
            for e in DataObjectSchema::extensions(&self.class.clone()) {
                e.on_after_delete(ds, self)?;
            }
        }
        for class in &ancestry {
            if let Some(h) = DataObjectSchema::hooks(class) {
                h.on_after_delete(ds, self)?;
            }
        }
        if class_first {
            for e in DataObjectSchema::extensions(&self.class.clone()) {
                e.on_after_delete(ds, self)?;
            }
        }
        let id = self.get_field("ID");
        self.set_field("OldID", id);
        self.set_field("ID", PhpValue::Int(0));
        Ok(())
    }

    /// config()->get('cascade_deletes') (merged over the class ancestry)
    pub fn cascade_deletes(&self) -> Vec<String> {
        let mut out = vec![];
        for c in DataObjectSchema::ancestry(&self.class) {
            if let Some(s) = DataObjectSchema::spec(&c) {
                out.extend(s.cascade_deletes.iter().map(|s| s.to_string()));
            }
        }
        out
    }

    /// getComponents() / getManyManyComponents() of a record without an ID: its UnsavedRelationList
    /// (None: the record has an ID, or there is no such has_many / many_many relation)
    pub fn unsaved_relation(&mut self, name: &str) -> Option<&mut UnsavedRelationList> {
        if self.id() != 0 {
            return None;
        }
        let data_class = match DataObjectSchema::has_many_component(&self.class, name) {
            Some((class, _)) => class,
            None => DataObjectSchema::many_many_component(&self.class, name)?.child_class,
        };
        if !self.unsaved_relations.iter().any(|(n, _)| n == name) {
            let list = UnsavedRelationList::new(&self.class, name, &data_class);
            self.unsaved_relations.push((name.to_string(), list));
        }
        self.unsaved_relations.iter_mut().find(|(n, _)| n == name).map(|(_, l)| l)
    }

    /// writeRelations(): move the unsaved relation lists into the real ones once the record has an ID
    pub fn write_relations(&mut self, ds: &DataStore) -> Result<(), OrmError> {
        if !self.is_in_db() {
            return Ok(());
        }
        for (name, list) in std::mem::take(&mut self.unsaved_relations) {
            if let Some(l) = HasManyList::for_relation(self, &name) {
                list.change_to_list(ds, RelationTarget::HasMany(&l))?;
            } else if let Some(l) = ManyManyList::for_relation(self, &name) {
                list.change_to_list(ds, RelationTarget::ManyMany(&l))?;
            }
        }
        Ok(())
    }

    /// DataObject::flushCache($persistent): the class overrides (leaf first), then the record caches
    /// (DataList::reset(), components) and ModelData::flushCache(), which extends onFlushCache
    pub fn flush_cache(&mut self, ds: &DataStore, persistent: bool) -> &mut Self {
        for class in DataObjectSchema::ancestry(&self.class.clone()).iter().rev() {
            if let Some(h) = DataObjectSchema::hooks(class) {
                h.flush_cache(ds, self, persistent);
            }
        }
        if self.class == crate::orm::data_object_schema::DATA_OBJECT {
            DataObject::flush_get_one_cache();
            DataList::reset("");
            return self;
        }
        let ancestry = DataObjectSchema::ancestry(&self.class.clone());
        GET_ONE_CACHE.with(|c| c.borrow_mut().retain(|(k, _)| !ancestry.contains(&k.0)));
        DataList::reset(&self.class.clone());
        // getComponent() keeps no component cache in this port
        self.eager_loaded_data.clear();
        for e in DataObjectSchema::extensions(&self.class.clone()) {
            e.on_flush_cache(ds, self);
        }
        self
    }

    /// DataObject::duplicate($doWrite, $relations): a copy of the record (toMap() without Created, ID 0),
    /// the relations to duplicate (default: cascade_duplicates config) copied onto it, written when
    /// `do_write`. onBeforeDuplicate / onAfterDuplicate run on the copy (the class ancestry, then the
    /// extensions: invokeWithExtensions)
    pub fn duplicate(&self, ds: &DataStore, do_write: bool, relations: Option<Vec<String>>) -> Result<DataObject, OrmError> {
        let mut relations = match relations {
            Some(r) => Some(r),
            None => {
                let mut r: Vec<String> = vec![];
                if let Some(::config::value::ConfigValue::Array(a)) =
                    crate::core::config::config::Config::for_class(&self.class).get("cascade_duplicates", ::config::collections::config_collection_interface::Exclude::NONE)
                {
                    for (_, v) in a.iter() {
                        let v = v.to_php_string();
                        if !r.contains(&v) {
                            r.push(v);
                        }
                    }
                }
                Some(r)
            }
        };
        // Create unsaved raw duplicate
        let mut clone = DataObject::create(ds, &self.class);
        for (k, v) in self.record.iter() {
            if matches!(k.as_str(), "ID" | "Created" | "ClassName" | "RecordClassName") || v.is_null() {
                continue;
            }
            clone.set(ds, k, v.clone());
        }
        clone.set(ds, "ClassName", self.get_field("ClassName"));
        clone.set(ds, "ID", PhpValue::Int(0));
        let mut do_write_ = do_write;
        // Note: Extensions such as versioned may update $relations here
        for class in DataObjectSchema::ancestry(&self.class) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_before_duplicate(ds, &mut clone, self, &mut do_write_, &mut relations);
            }
        }
        for e in DataObjectSchema::extensions(&self.class) {
            e.on_before_duplicate(ds, &mut clone, self, &mut do_write_, &mut relations);
        }
        if let Some(r) = relations.as_ref().filter(|r| !r.is_empty()) {
            self.duplicate_relations(ds, &mut clone, r)?;
        }
        if do_write {
            clone.write(ds)?;
        }
        for class in DataObjectSchema::ancestry(&self.class) {
            if let Some(h) = DataObjectSchema::hooks(&class) {
                h.on_after_duplicate(ds, &mut clone, self, do_write, &relations)?;
            }
        }
        for e in DataObjectSchema::extensions(&self.class) {
            e.on_after_duplicate(ds, &mut clone, self, do_write, &relations)?;
        }
        Ok(clone)
    }

    /// duplicateRelations($source, $destination, $relations)
    fn duplicate_relations(&self, ds: &DataStore, dest: &mut DataObject, relations: &[String]) -> Result<(), OrmError> {
        for relation in relations {
            if let Some(source) = ManyManyList::for_relation(self, relation) {
                // duplicateManyManyRelation(): the components with their extra fields
                let extra_names: Vec<String> = source.get_extra_fields().iter().map(|(n, _)| n.clone()).collect();
                for id in source.column_ids(ds)? {
                    let extra = if extra_names.is_empty() {
                        None
                    } else {
                        let data = source.get_extra_data(ds, id)?;
                        Some(extra_names.iter().map(|n| (n.clone(), data.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null))).collect())
                    };
                    dest.add_to_relation(ds, relation, crate::orm::unsaved_relation_list::UnsavedItem::Id(id), extra)?;
                }
            } else if DataObjectSchema::has_many_component(&self.class, relation).is_some() {
                // duplicateHasManyRelation(): unwritten copies, written once the parent has an ID
                for item in self.related(ds, relation)? {
                    let cloned = item.duplicate(ds, false, None)?;
                    dest.add_to_relation(ds, relation, crate::orm::unsaved_relation_list::UnsavedItem::Object(Box::new(cloned)), None)?;
                }
            } else if DataObjectSchema::has_one_component(&self.class, relation).is_some() {
                // duplicateHasOneRelation(): setComponent() with the unwritten copy (its ID is 0 until written)
                if self.get_component(ds, relation)?.is_some() {
                    dest.set(ds, &format!("{relation}ID"), PhpValue::Int(0));
                }
            } else if DataObjectSchema::belongs_to_component(&self.class, relation, false).is_some() {
                // duplicateBelongsToRelation(): the copy points at the destination (no ID yet) and is written
                let (_, join_field, _) = DataObjectSchema::belongs_to_and_has_many_details(&self.class, relation, "belongs_to").map_err(OrmError::invalid_argument)?;
                let (remote_class, _, _) = DataObjectSchema::belongs_to_and_has_many_details(&self.class, relation, "belongs_to").map_err(OrmError::invalid_argument)?;
                let item = DataList::create(&remote_class).filter(&join_field, PhpValue::Int(self.id())).first(ds)?;
                if let Some(item) = item {
                    let mut cloned = item.duplicate(ds, false, None)?;
                    cloned.set(ds, &join_field, PhpValue::Int(dest.id()));
                    cloned.write(ds)?;
                }
            } else {
                return Err(OrmError::invalid_argument(format!("Cannot duplicate unknown relation {relation} on parent type {}", self.class)));
            }
        }
        Ok(())
    }

    /// `$obj->{$relation}()->add($item, $extraFields)`: the unsaved list of a record without an ID,
    /// otherwise the saved has_many / many_many list
    fn add_to_relation(&mut self, ds: &DataStore, relation: &str, item: crate::orm::unsaved_relation_list::UnsavedItem, extra: Option<Vec<(String, PhpValue)>>) -> Result<(), OrmError> {
        use crate::orm::unsaved_relation_list::UnsavedItem;
        if let Some(list) = self.unsaved_relation(relation) {
            return list.add(item, extra);
        }
        if let Some(l) = HasManyList::for_relation(self, relation) {
            return match item {
                UnsavedItem::Id(id) => l.add_by_id(ds, id),
                UnsavedItem::Object(mut o) => l.add(ds, &mut o),
            };
        }
        if let Some(l) = ManyManyList::for_relation(self, relation) {
            let id = match item {
                UnsavedItem::Id(id) => id,
                UnsavedItem::Object(mut o) => {
                    if !o.is_in_db() {
                        o.write(ds)?;
                    }
                    o.id()
                }
            };
            return l.add_with_extra_fields(ds, id, &extra.unwrap_or_default());
        }
        Ok(())
    }

    /// The records of a relation (has_many list or has_one component)
    pub fn related(&self, ds: &DataStore, name: &str) -> Result<Vec<DataObject>, OrmError> {
        if let Some((class, key)) = DataObjectSchema::has_many_component(&self.class, name) {
            return DataList::create(&class).filter(&key, PhpValue::Int(self.id())).to_vec(ds);
        }
        if let Some(class) = DataObjectSchema::has_one_component(&self.class, name) {
            let id = self.get_field(&format!("{name}ID")).to_int();
            return Ok(DataObject::get_by_id(ds, &class, id)?.into_iter().collect());
        }
        Ok(vec![])
    }

    /// setEagerLoadedData($relation, $data)
    pub fn set_eager_loaded_data(&mut self, relation: &str, data: crate::orm::eager_loaded_list::EagerLoaded) {
        match self.eager_loaded_data.iter_mut().find(|(r, _)| r == relation) {
            Some(e) => e.1 = data,
            None => self.eager_loaded_data.push((relation.to_string(), data)),
        }
    }

    /// `$this->eagerLoadedData[$componentName]`
    pub fn get_eager_loaded_data(&self, relation: &str) -> Option<&crate::orm::eager_loaded_list::EagerLoaded> {
        self.eager_loaded_data.iter().find(|(r, _)| r == relation).map(|(_, d)| d)
    }

    /// getComponents() / getManyManyComponents() of an eager loaded has_many / many_many
    pub fn get_eager_loaded_list(&self, relation: &str) -> Option<crate::orm::eager_loaded_list::EagerLoadedList> {
        match self.get_eager_loaded_data(relation)? {
            crate::orm::eager_loaded_list::EagerLoaded::List(l) => Some(l.borrow().clone()),
            _ => None,
        }
    }

    /// a `get{Name}()` method of the class or an ancestor (leaf class first), for templates
    pub fn getter(&self, ds: &DataStore, name: &str) -> Option<PhpValue> {
        DataObjectSchema::ancestry(&self.class).iter().rev().find_map(|c| DataObjectSchema::hooks(c).and_then(|h| h.getter(ds, self, name))).or_else(|| {
            // DataObject's own getters
            match name {
                // getClassName(): differs from the field only for a class that no longer exists (the
                // field itself keeps its DBClassName casting in templates)
                "classname" if self.get_obsolete_class_name() != PhpValue::Null => Some(PhpValue::Str(self.get_class_name())),
                "obsoleteclassname" => Some(self.get_obsolete_class_name()),
                "generalsearchfieldname" => Some(PhpValue::Str(self.get_general_search_field_name())),
                _ => None,
            }
        })
    }

    /// DataObject::getComponent() for a has_one: the record or None (an empty component)
    pub fn get_component(&self, ds: &DataStore, name: &str) -> Result<Option<DataObject>, OrmError> {
        if let Some(crate::orm::eager_loaded_list::EagerLoaded::Record(o)) = self.get_eager_loaded_data(name) {
            return Ok(Some(o.borrow().clone()));
        }
        let Some(class) = DataObjectSchema::has_one_component(&self.class, name) else { return Ok(None) };
        let id = self.get_field(&format!("{name}ID")).to_int();
        if id == 0 {
            return Ok(None);
        }
        DataObject::get_by_id(ds, &class, id)
    }
}

/// The list getComponents() / getManyManyComponents() return
pub enum Components {
    /// a has_many relation
    HasMany(HasManyList),
    /// a has_many relation to a polymorphic has_one
    PolymorphicHasMany(crate::orm::polymorphic_has_many_list::PolymorphicHasManyList),
    /// a many_many relation with a join table
    ManyMany(ManyManyList),
    /// a many_many relation through a join class
    ManyManyThrough(crate::orm::many_many_through_list::ManyManyThroughList),
    /// an eager loaded relation
    EagerLoaded(crate::orm::eager_loaded_list::EagerLoadedList),
    /// a relation of an unsaved record
    Unsaved(UnsavedRelationList),
}

impl Components {
    /// the PHP class of the list
    pub fn php_class(&self) -> &'static str {
        match self {
            Components::HasMany(_) => "SilverStripe\\ORM\\HasManyList",
            Components::PolymorphicHasMany(_) => "SilverStripe\\ORM\\PolymorphicHasManyList",
            Components::ManyMany(_) => "SilverStripe\\ORM\\ManyManyList",
            Components::ManyManyThrough(_) => "SilverStripe\\ORM\\ManyManyThroughList",
            Components::EagerLoaded(_) => "SilverStripe\\ORM\\EagerLoadedList",
            Components::Unsaved(_) => "SilverStripe\\ORM\\UnsavedRelationList",
        }
    }

    /// `$list->column('ID')`
    pub fn ids(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError> {
        let ints = |v: Vec<PhpValue>| v.iter().map(|x| x.to_int()).collect::<Vec<i64>>();
        Ok(match self {
            Components::HasMany(l) => l.list()?.ids(ds)?,
            Components::PolymorphicHasMany(l) => l.list()?.ids(ds)?,
            Components::ManyMany(l) => l.list().ids(ds)?,
            Components::ManyManyThrough(l) => ints(l.data_list().column(ds, "ID")?),
            Components::EagerLoaded(l) => ints(l.column("ID").map_err(OrmError::invalid_argument)?),
            Components::Unsaved(l) => ints(l.column(ds, "ID")?),
        })
    }
}

impl DataObject {
    /// DataObject::getComponents($componentName, $id): the has_many list (eager loaded, unsaved, polymorphic)
    pub fn get_components(&mut self, component_name: &str, id: Option<i64>) -> Result<Components, OrmError> {
        let Some((component_class, _)) = DataObjectSchema::has_many_component(&self.class, component_name) else {
            return Err(OrmError::invalid_argument(format!(
                "DataObject::getComponents(): Unknown 1-to-many component '{component_name}' on class '{}'",
                self.class
            )));
        };
        if let Some(l) = self.get_eager_loaded_list(component_name) {
            return Ok(Components::EagerLoaded(l));
        }
        // If we haven't been written yet, we can't save these relations, so use a list that handles this case
        let id = id.unwrap_or_else(|| self.id());
        if id == 0 {
            return Ok(Components::Unsaved(self.unsaved_component(component_name, &component_class)));
        }
        // Determine type and nature of foreign relation
        let (_, join_field, polymorphic) = DataObjectSchema::has_many_details(&self.class, component_name).map_err(OrmError::invalid_argument)?;
        if polymorphic {
            let needs_relation = DataObjectSchema::has_one_component_handles_multiple_relations(&component_class, &join_field);
            let relation = needs_relation.then_some(component_name);
            let list = crate::orm::polymorphic_has_many_list::PolymorphicHasManyList::new(&component_class, &join_field, &self.class, relation)?;
            return Ok(Components::PolymorphicHasMany(list.for_foreign_id(crate::orm::relation_list::ForeignId::One(id))));
        }
        Ok(Components::HasMany(HasManyList::new(&component_class, &join_field).for_foreign_id(crate::orm::relation_list::ForeignId::One(id))))
    }

    /// DataObject::getManyManyComponents($componentName, $id): the many_many list (eager loaded, unsaved, through)
    pub fn get_many_many_components(&mut self, component_name: &str, id: Option<i64>) -> Result<Components, OrmError> {
        let Some(c) = DataObjectSchema::many_many_component_any(&self.class, component_name).map_err(OrmError::invalid_argument)?.filter(|c| c.parent_class != crate::orm::data_object_schema::DATA_OBJECT) else {
            // a many_many through relation an extension adds (LinkTracking, FileTracking)
            let registered = || {
                let t = crate::orm::data_object_schema::data_object_many_many_through().into_iter().find(|t| t.name == component_name)?;
                let child = DataObjectSchema::has_one_component(t.through, t.to)?;
                Some(crate::orm::many_many_through_list::ManyManyThroughList::for_owner(self, &child, t.through, t.from, t.to))
            };
            let through = DataObjectSchema::extensions(&self.class).into_iter().find_map(|e| e.many_many_through(self, component_name)).or_else(registered);
            if let Some(list) = through {
                if let Some(l) = self.get_eager_loaded_list(component_name) {
                    return Ok(Components::EagerLoaded(l));
                }
                return Ok(Components::ManyManyThrough(list));
            }
            return Err(OrmError::invalid_argument(format!(
                "DataObject::getComponents(): Unknown many-to-many component '{component_name}' on class '{}'",
                self.class
            )));
        };
        if let Some(l) = self.get_eager_loaded_list(component_name) {
            return Ok(Components::EagerLoaded(l));
        }
        // If we haven't been written yet, we can't save these relations, so use a list that handles this case
        let id = id.unwrap_or_else(|| self.id());
        if id == 0 {
            if !self.unsaved_relations.iter().any(|(n, _)| n == component_name) {
                let list = UnsavedRelationList::new(&c.parent_class, component_name, &c.child_class);
                self.unsaved_relations.push((component_name.to_string(), list));
            }
            let found = self.unsaved_relations.iter().find(|(n, _)| n == component_name).map(|(_, l)| l.clone());
            return Ok(Components::Unsaved(found.unwrap_or_else(|| UnsavedRelationList::new(&c.parent_class, component_name, &c.child_class))));
        }
        let extra_fields = DataObjectSchema::many_many_extra_fields_for_component(&self.class, component_name).unwrap_or_default();
        if c.relation_class == "SilverStripe\\ORM\\ManyManyThroughList" {
            let list = crate::orm::many_many_through_list::ManyManyThroughList::new(
                &c.child_class,
                &c.join,
                &c.child_field,
                &c.parent_field,
                Some(&c.parent_class),
                Some(&self.class),
            );
            // If we have a default sort set for our "join" then we should overwrite any default already set.
            let mut list = list.for_foreign_id(crate::orm::relation_list::ForeignId::One(id));
            if let Some(join_sort) = DataObjectSchema::hooks(&c.join).and_then(|h| h.default_sort()) {
                list = list.order_by(join_sort);
            }
            return Ok(Components::ManyManyThrough(list));
        }
        Ok(Components::ManyMany(ManyManyList::new(&c.child_class, &c.join, &c.child_field, &c.parent_field, extra_fields).for_foreign_id(id)))
    }

    /// `$this->unsavedRelations[$componentName]` of a has_many
    fn unsaved_component(&mut self, name: &str, data_class: &str) -> UnsavedRelationList {
        if !self.unsaved_relations.iter().any(|(n, _)| n == name) {
            let list = UnsavedRelationList::new(&self.class, name, data_class);
            self.unsaved_relations.push((name.to_string(), list));
        }
        let found = self.unsaved_relations.iter().find(|(n, _)| n == name).map(|(_, l)| l.clone());
        found.unwrap_or_else(|| UnsavedRelationList::new(&self.class, name, data_class))
    }
}

type GetOneKey = (String, String, Option<String>, crate::orm::Stage);

thread_local! {
    /// DataObject::$_cache_get_one
    static GET_ONE_CACHE: std::cell::RefCell<Vec<(GetOneKey, Option<DataObject>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The result of relObject() / relField()
pub enum RelValue {
    /// a has_one / belongs_to component
    Record(DataObject),
    /// a database field object
    Field(DBField),
    /// the list and its PHP class (HasManyList, ManyManyList, …)
    List(DataList, &'static str),
    /// a plain value (a getter result)
    Value(PhpValue),
}

/// `Config::inst()->get($class, $name)` of a relation map: the ancestors' entries first (a subclass
/// overrides the value of an inherited name)
fn merged_relation_config(class: &str, uninherited: impl Fn(&str) -> Vec<(String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for c in DataObjectSchema::ancestry(class) {
        for (n, v) in uninherited(&c) {
            match out.iter_mut().find(|(k, _)| *k == n) {
                Some(slot) => slot.1 = v,
                None => out.push((n, v)),
            }
        }
    }
    out
}

/// `preg_replace('/(.+)?\..+/', '$1', $spec)`: "Class.Relation" → "Class"
fn class_only(spec: &str) -> String {
    match spec.find('.') {
        Some(i) if i > 0 => spec[..i].to_string(),
        _ => spec.to_string(),
    }
}

fn belongs_many_many_uninherited(class: &str) -> Vec<(String, String)> {
    DataObjectSchema::spec(class).map(|s| s.belongs_many_many.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()).unwrap_or_default()
}

impl DataObject {
    /// DataObject::hasOne(): the has_one relations and their classes
    pub fn has_one_of(class: &str) -> Vec<(String, String)> {
        merged_relation_config(class, DataObjectSchema::has_one_uninherited)
            .into_iter()
            .map(|(n, c)| {
                let c = DataObjectSchema::has_one_component(class, &n).unwrap_or(c);
                (n, c)
            })
            .collect()
    }

    /// DataObject::hasMany($classOnly)
    pub fn has_many_of(class: &str, class_only_values: bool) -> Vec<(String, String)> {
        let l = merged_relation_config(class, DataObjectSchema::has_many_uninherited);
        if class_only_values { l.into_iter().map(|(n, c)| (n, class_only(&c))).collect() } else { l }
    }

    /// DataObject::belongsTo($classOnly)
    pub fn belongs_to_of(class: &str, class_only_values: bool) -> Vec<(String, String)> {
        let l = merged_relation_config(class, DataObjectSchema::belongs_to_uninherited);
        if class_only_values { l.into_iter().map(|(n, c)| (n, class_only(&c))).collect() } else { l }
    }

    /// The many_many config (`many_many` of DataObject: the through relations, then the class's own)
    fn many_many_config(class: &str) -> Vec<(String, PhpValue)> {
        // the extension config applied last (SiteTreeLinkTracking after FileLinkTracking) merges first
        let mut out: Vec<(String, PhpValue)> = crate::orm::data_object_schema::data_object_many_many_through()
            .into_iter()
            .rev()
            .map(|t| (t.name.to_string(), PhpValue::assoc(vec![("through", PhpValue::str(t.through)), ("from", PhpValue::str(t.from)), ("to", PhpValue::str(t.to))])))
            .collect();
        for (n, c) in merged_relation_config(class, DataObjectSchema::many_many_uninherited) {
            match out.iter_mut().find(|(k, _)| *k == n) {
                Some(slot) => slot.1 = PhpValue::Str(c),
                None => out.push((n, PhpValue::Str(c))),
            }
        }
        // the through relations declared on the class and its ancestors
        for c in DataObjectSchema::ancestry(class) {
            for t in DataObjectSchema::spec(&c).map(|s| s.many_many_through).unwrap_or(&[]) {
                let v = PhpValue::assoc(vec![("through", PhpValue::str(t.through)), ("from", PhpValue::str(t.from)), ("to", PhpValue::str(t.to))]);
                match out.iter_mut().find(|(k, _)| k == t.name) {
                    Some(slot) => slot.1 = v,
                    None => out.push((t.name.to_string(), v)),
                }
            }
        }
        out
    }

    /// DataObject::manyMany(): many_many and belongs_many_many (array_merge)
    pub fn many_many_of(class: &str) -> Vec<(String, PhpValue)> {
        let mut out = Self::many_many_config(class);
        for (n, c) in merged_relation_config(class, belongs_many_many_uninherited) {
            match out.iter_mut().find(|(k, _)| *k == n) {
                Some(slot) => slot.1 = PhpValue::Str(c),
                None => out.push((n, PhpValue::Str(c))),
            }
        }
        out
    }

    /// DataObject::getRelationType($component)
    pub fn get_relation_type(&self, component: &str) -> Option<&'static str> {
        let has = |l: Vec<(String, String)>| l.iter().any(|(n, _)| n == component);
        if has(merged_relation_config(&self.class, DataObjectSchema::has_one_uninherited)) {
            return Some("has_one");
        }
        if has(merged_relation_config(&self.class, DataObjectSchema::has_many_uninherited)) {
            return Some("has_many");
        }
        if Self::many_many_config(&self.class).iter().any(|(n, _)| n == component) {
            return Some("many_many");
        }
        if has(merged_relation_config(&self.class, belongs_many_many_uninherited)) {
            return Some("belongs_many_many");
        }
        if has(merged_relation_config(&self.class, DataObjectSchema::belongs_to_uninherited)) {
            return Some("belongs_to");
        }
        None
    }

    /// DataObject::getReverseAssociation($className): the (last) relation of many_many, has_many,
    /// has_one whose class is $className (array_flip keeps the last name of a class)
    pub fn get_reverse_association(&self, class_name: &str) -> Option<String> {
        let flip = |l: Vec<(String, PhpValue)>| l.into_iter().filter(|(_, c)| matches!(c, PhpValue::Str(s) if s == class_name)).map(|(n, _)| n).last();
        let strs = |l: Vec<(String, String)>| l.into_iter().map(|(n, c)| (n, PhpValue::Str(c))).collect::<Vec<_>>();
        flip(Self::many_many_of(&self.class))
            .or_else(|| flip(strs(Self::has_many_of(&self.class, true))))
            .or_else(|| flip(strs(Self::has_one_of(&self.class))))
    }

    /// DataObject::getClassAncestry(): ClassInfo::ancestry() (ModelData, DataObject, …, the class)
    pub fn get_class_ancestry(&self) -> Vec<String> {
        let mut out = vec!["SilverStripe\\Model\\ModelData".to_string(), crate::orm::data_object_schema::DATA_OBJECT.to_string()];
        out.extend(DataObjectSchema::ancestry(&self.class));
        out
    }

    /// DataObject::hasDatabaseField($field): fieldSpec(DB_ONLY)
    pub fn has_database_field(&self, field: &str) -> bool {
        DataObjectSchema::ancestry(&self.class).iter().any(|c| DataObjectSchema::database_fields_uninherited(c).iter().any(|(f, _)| f == field))
    }

    /// DataObject::getUniqueKey(): UniqueKeyService with the cacheKeyComponent() of the extensions
    /// (Versioned: `versionedmode-<reading mode>`)
    pub fn get_unique_key(&self, ds: &DataStore) -> String {
        use crate::orm::unique_key::unique_key_interface::UniqueKeyInterface;
        let mut components = vec![];
        if DataObjectSchema::has_extension(&self.class, "SilverStripe\\Versioned\\Versioned") {
            let mode = match ds.archive_mode() {
                Some(a) => format!("Archive.{}.{}", a.date, a.stage.name()),
                None => format!("Stage.{}", ds.get_stage().name()),
            };
            components.push(PhpValue::Str(format!("versionedmode-{mode}")));
        }
        crate::orm::unique_key::unique_key_service::UniqueKeyService.generate_key(self, &PhpValue::list(components))
    }

    /// `$this->$relation()` of a relation: the has_one component (an empty record of the class for
    /// no ID), the has_many / many_many list; None when it is no relation
    pub fn relation_value(&self, ds: &DataStore, relation: &str) -> Result<Option<RelValue>, OrmError> {
        if let Some(class) = DataObjectSchema::has_one_component(&self.class, relation) {
            let class = if class == crate::orm::data_object_schema::DATA_OBJECT {
                let c = self.get_field(&format!("{relation}Class")).to_php_string();
                if c.is_empty() { class } else { c }
            } else {
                class
            };
            return Ok(Some(RelValue::Record(match self.get_component(ds, relation)? {
                Some(o) => o,
                None => DataObject::create(ds, &class),
            })));
        }
        if let Some(h) = HasManyList::for_relation(self, relation) {
            return Ok(Some(RelValue::List(h.list()?, "SilverStripe\\ORM\\HasManyList")));
        }
        if let Some(m) = ManyManyList::for_relation(self, relation) {
            return Ok(Some(RelValue::List(m.list(), "SilverStripe\\ORM\\ManyManyList")));
        }
        // a many_many through a join class (declared on the class, or its inverse)
        if DataObjectSchema::many_many_component_any(&self.class, relation).ok().flatten().is_some_and(|c| c.parent_class != crate::orm::data_object_schema::DATA_OBJECT) {
            if let Components::ManyManyThrough(l) = self.clone().get_many_many_components(relation, None)? {
                return Ok(Some(RelValue::List(l.data_list(), "SilverStripe\\ORM\\ManyManyThroughList")));
            }
        }
        Ok(None)
    }

    /// DataObject::relObject($fieldPath)
    pub fn rel_object(&self, ds: &DataStore, field_path: &str) -> Result<RelValue, OrmError> {
        let mut component = RelValue::Record(self.clone());
        for relation in field_path.split('.') {
            component = match component {
                RelValue::Record(o) => {
                    if let Some(v) = o.relation_value(ds, relation)? {
                        v
                    } else if let Some(f) = o.db_object(relation) {
                        RelValue::Field(f)
                    } else {
                        return Err(OrmError::logic(format!("{relation} is not a relation/field on {}", o.class)));
                    }
                }
                RelValue::List(l, _) => {
                    // $relation could either be a field (aggregate), or another relation
                    match DataObject::create(ds, l.data_class()).db_object(relation) {
                        Some(f) => RelValue::Field(f),
                        None => return Err(OrmError::logic(format!("{relation} is not a relation/field on {}", "SilverStripe\\ORM\\DataList"))),
                    }
                }
                other => {
                    let class = match &other {
                        RelValue::Field(f) => format!("SilverStripe\\ORM\\FieldType\\DB{}", format!("{:?}", f.class).split('(').next().unwrap_or_default()),
                        _ => "unknown".into(),
                    };
                    return Err(OrmError::logic(format!("{relation} is not a relation/field on {class}")));
                }
            };
        }
        Ok(component)
    }

    /// DataObject::relField($fieldName): the field (or method) of the record at the end of the path
    pub fn rel_field(&self, ds: &DataStore, field_name: &str) -> Result<RelValue, OrmError> {
        let (component, field) = match field_name.rfind('.') {
            Some(pos) => (self.rel_object(ds, &field_name[..pos])?, &field_name[pos + 1..]),
            None => (RelValue::Record(self.clone()), field_name),
        };
        match component {
            RelValue::Record(o) => {
                if let Some(v) = o.relation_value(ds, field)? {
                    return Ok(v);
                }
                // __get(): a getter, else the field
                Ok(RelValue::Value(o.getter(ds, &field.to_lowercase()).unwrap_or_else(|| o.get_field(field))))
            }
            _ => Ok(RelValue::Value(PhpValue::Null)),
        }
    }

    /// DataObject::update($data): fields set, "Rel.Field" keys written through has_one relations
    /// (intermediate records created and written). Ok(false) for a key whose relation is not a
    /// has_one (PHP: user_error notice and warning)
    pub fn update(&mut self, ds: &DataStore, data: &[(String, PhpValue)]) -> Result<Vec<String>, OrmError> {
        let mut notices = vec![];
        for (key, value) in data {
            if !key.contains('.') {
                self.set(ds, key, value.clone());
                continue;
            }
            let mut relations: Vec<&str> = key.split('.').collect();
            let field_name = relations.pop().unwrap_or_default();
            // the chain of records: [this, rel1, rel2, …]
            let mut chain: Vec<DataObject> = vec![self.clone()];
            let mut relation = "";
            let mut ok = true;
            for (i, rel) in relations.iter().enumerate() {
                relation = rel;
                let parent = chain.last().unwrap().clone();
                match parent.relation_value(ds, rel)? {
                    Some(RelValue::Record(mut rel_obj)) => {
                        let is_this = chain.len() == 1;
                        // If the intermediate relationship objects haven't been created, then write them
                        if (i < relations.len() - 1 && rel_obj.id() == 0) || (rel_obj.id() == 0 && !is_this) {
                            rel_obj.write(ds)?;
                            let mut parent = chain.pop().unwrap();
                            parent.set_field(&format!("{rel}ID"), PhpValue::Int(rel_obj.id()));
                            parent.write(ds)?;
                            if is_this {
                                *self = parent.clone();
                            }
                            chain.push(parent);
                        }
                        chain.push(rel_obj);
                    }
                    _ => {
                        notices.push(format!(
                            "DataObject::update(): Can't traverse relationship '{rel}',it has to be a has_one relationship or return a single DataObject"
                        ));
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                let mut rel_obj = chain.pop().unwrap();
                rel_obj.set(ds, field_name, value.clone());
                rel_obj.write(ds)?;
                self.set_field(&format!("{relation}ID"), PhpValue::Int(rel_obj.id()));
                rel_obj.flush_cache(ds, true);
            } else {
                notices.push(format!("Couldn't follow dot syntax '{key}' on '{}' object", self.class));
            }
        }
        Ok(notices)
    }

    /// DataObject::get_one($callerClass, $filter, $cache, $sort): the first record (cached per
    /// class, filter, sort and unique key components)
    pub fn get_one(ds: &DataStore, caller_class: &str, filter: &str, cache: bool, sort: Option<&str>) -> Result<Option<DataObject>, OrmError> {
        if caller_class == crate::orm::data_object_schema::DATA_OBJECT {
            return Err(OrmError::invalid_argument("DataObject::get_one() cannot query non-subclass DataObject directly"));
        }
        let key = (caller_class.to_string(), filter.to_string(), sort.map(String::from), ds.get_stage());
        if cache {
            if let Some(hit) = GET_ONE_CACHE.with(|c| c.borrow().iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
                return Ok(hit);
            }
        }
        let mut dl = DataList::create(caller_class);
        if !filter.is_empty() {
            dl = dl.where_(filter, vec![]);
        }
        dl = match sort {
            None => dl.sort_string(None).map_err(|e| OrmError::invalid_argument(e.trim_start_matches("InvalidArgumentException: ")))?,
            Some(s) if !s.is_empty() => dl.sort_string(Some(s)).map_err(|e| OrmError::invalid_argument(e.trim_start_matches("InvalidArgumentException: ")))?,
            _ => dl,
        };
        let item = dl.first(ds)?;
        if cache {
            GET_ONE_CACHE.with(|c| c.borrow_mut().push((key, item.clone())));
        }
        Ok(item)
    }

    /// The get_one() cache emptied (part of DataObject::flush_and_destroy_cache())
    pub fn flush_get_one_cache() {
        GET_ONE_CACHE.with(|c| c.borrow_mut().clear());
    }

    /// DataObject::flush_and_destroy_cache(): the get_one() cache and the DataList query caches emptied
    pub fn flush_and_destroy_cache() {
        DataObject::flush_get_one_cache();
        DataList::reset_and_destroy_cache();
    }

    /// DataObject::delete_by_id($className, $id); Ok(false) when there is no such record (PHP warns)
    pub fn delete_by_id(ds: &DataStore, class_name: &str, id: i64) -> Result<bool, OrmError> {
        match DataObject::get_by_id(ds, class_name, id)? {
            Some(mut o) => {
                o.delete(ds)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// DataObject::setClassName($className): ignored unless a DataObject subclass
    pub fn set_class_name(&mut self, class_name: &str) -> &mut Self {
        let class_name = class_name.trim();
        if class_name.is_empty() || DataObjectSchema::spec(class_name).is_none() {
            return self;
        }
        self.set_field("ClassName", PhpValue::str(class_name));
        self.set_field("RecordClassName", PhpValue::str(class_name));
        self
    }

    /// DataObject::newClassInstance($newClassName): the record as another class (defaults
    /// populated, every field changed)
    pub fn new_class_instance(&self, ds: &DataStore, new_class_name: &str) -> Result<DataObject, OrmError> {
        if DataObjectSchema::spec(new_class_name).is_none() {
            return Err(OrmError::invalid_argument(format!("{new_class_name} is not a valid subclass of DataObject")));
        }
        let original_class = self.get_field("ClassName").to_php_string();
        // CREATE_MEMORY_HYDRATED: the record without original values (every field is a change)
        let mut new_instance = DataObject::hydrated(new_class_name, self.record.clone());
        new_instance.original.clear();
        if new_class_name != original_class {
            new_instance.set_class_name(new_class_name);
            new_instance.populate_defaults(ds);
            new_instance.force_change();
        }
        Ok(new_instance)
    }

    /// DataObject::castedUpdate($data)
    pub fn casted_update(&mut self, ds: &DataStore, data: &[(String, PhpValue)]) -> &mut Self {
        for (k, v) in data {
            self.set_casted_field(ds, k, v.clone());
        }
        self
    }

    /// DataObject::isEmpty(): every value other than the fixed fields is empty (DBField::exists())
    pub fn is_empty(&self) -> bool {
        let fixed = crate::orm::data_object_schema::FIXED_FIELDS;
        for (field, _) in self.to_map() {
            // only look at custom fields
            if fixed.iter().any(|(f, _)| *f == field) {
                continue;
            }
            let Some(db_object) = self.db_object(&field) else { continue };
            if db_object.exists() {
                return false;
            }
        }
        true
    }

    /// DataObject::getQueriedDatabaseFields(): the fetched record, without loading lazy fields
    pub fn get_queried_database_fields(&self) -> &Record {
        &self.record
    }

    /// DataObject::hasValue($field): a database field (not a has_one) has a value when its DBField
    /// exists(); anything else is ModelData::hasValue() (a truthy, non-blank value)
    pub fn has_value(&self, field: &str) -> bool {
        let has_one = DataObjectSchema::has_one_component(&self.class, field).is_some();
        if !has_one {
            if let Some(obj) = self.db_object(field) {
                return obj.exists();
            }
        }
        let v = self.get_field(field);
        match &v {
            PhpValue::Str(s) => !s.trim().is_empty() && v.truthy(),
            _ => v.truthy(),
        }
    }

    /// DataObject::getSourceQueryParams()
    pub fn get_source_query_params(&self) -> Option<&[(String, String)]> {
        self.source_query_params.as_deref()
    }

    /// DataObject::setSourceQueryParams($array)
    pub fn set_source_query_params(&mut self, params: Option<Vec<(String, String)>>) {
        self.source_query_params = params;
    }

    /// DataObject::setSourceQueryParam($key, $value)
    pub fn set_source_query_param(&mut self, key: &str, value: &str) {
        let params = self.source_query_params.get_or_insert_with(Vec::new);
        match params.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value.to_string(),
            None => params.push((key.to_string(), value.to_string())),
        }
    }

    /// DataObject::getSourceQueryParam($key)
    pub fn get_source_query_param(&self, key: &str) -> Option<&str> {
        self.source_query_params.as_ref()?.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// DataObject::getJoin(): the join record of a many_many through relation
    pub fn get_join(&self) -> Option<&DataObject> {
        self.join_record.as_deref()
    }

    /// DataObject::setJoin($object, $alias): the join record; `$alias` (which can't be a db field)
    /// names it in PHP's record, here it is read through get_join()
    pub fn set_join(&mut self, object: DataObject, alias: Option<&str>) -> Result<&mut Self, OrmError> {
        if let Some(alias) = alias.filter(|a| !a.is_empty()) {
            if DataObjectSchema::field_spec(&self.class, alias).is_some() {
                return Err(OrmError::invalid_argument(format!("Joined record {alias} cannot also be a db field")));
            }
        }
        self.join_record = Some(Box::new(object));
        Ok(self)
    }

    /// DataObject::writeComponents($recursive): the cached components (none here: getComponent()
    /// reads the component each time), then the join record
    pub fn write_components(&mut self, ds: &DataStore) -> Result<&mut Self, OrmError> {
        if let Some(join) = self.join_record.as_mut() {
            join.write(ds)?;
        }
        Ok(self)
    }

    /// DataObject::toMap(): the record without null values
    pub fn to_map(&self) -> Record {
        self.record.iter().filter(|(_, v)| !v.is_null()).cloned().collect()
    }

    /// DataObject::inferReciprocalComponent($remoteClass, $remoteRelation): the records of this
    /// class's side of a relation of another class
    pub fn infer_reciprocal_component(&self, ds: &DataStore, remote_class: &str, remote_relation: &str) -> Result<Option<RelValue>, OrmError> {
        const METHOD: &str = "SilverStripe\\ORM\\DataObject::inferReciprocalComponent";
        let class = DataObjectSchema::get_relation_class(remote_class, remote_relation);
        if !self.is_in_db() {
            return Err(OrmError { class: "BadMethodCallException", message: format!("{METHOD} cannot be called on unsaved objects"), result: None });
        }
        let Some(class) = class.filter(|c| !c.is_empty()) else {
            return Err(OrmError::invalid_argument(format!("{METHOD} invoked with invalid relation {remote_class}.{remote_relation}")));
        };
        if class == crate::orm::data_object_schema::DATA_OBJECT {
            return Ok(None);
        }
        if !DataObjectSchema::ancestry(&self.class).contains(&class) {
            return Err(OrmError::invalid_argument(format!("Relation {remote_relation} on {remote_class} does not refer to objects of type {}", self.class)));
        }
        let remote = DataObject::hydrated(remote_class, vec![]);
        match remote.get_relation_type(remote_relation) {
            Some("has_one") => {
                let join_field = format!("{remote_relation}ID");
                let component_class = DataObjectSchema::class_for_field(remote_class, &join_field).unwrap_or_default();
                let list = HasManyList::new(&component_class, &join_field).for_foreign_id(crate::orm::relation_list::ForeignId::from_ids(vec![self.id()]));
                Ok(Some(RelValue::List(list.list()?, "SilverStripe\\ORM\\HasManyList")))
            }
            Some(kind @ ("belongs_to" | "has_many")) => {
                let (_, join_field, polymorphic) =
                    DataObjectSchema::belongs_to_and_has_many_details(remote_class, remote_relation, kind).map_err(|e| OrmError::invalid_argument(e.trim_start_matches("InvalidArgumentException: ")))?;
                if polymorphic {
                    return Ok(None);
                }
                let join_id = self.get_field(&join_field);
                if !join_id.truthy() {
                    return Ok(None);
                }
                Ok(DataList::create(remote_class).filter("ID", join_id).first(ds)?.map(RelValue::Record))
            }
            Some("many_many" | "belongs_many_many") => {
                let Some(mm) = DataObjectSchema::many_many_component(remote_class, remote_relation) else { return Ok(None) };
                let extra_fields = DataObjectSchema::many_many_extra_fields_for_component(remote_class, remote_relation).unwrap_or_default();
                // the parent class substitutes the data class, the parent / child fields reversed
                let list = ManyManyList::new(&mm.parent_class, &mm.join, &mm.parent_field, &mm.child_field, extra_fields).for_foreign_id(self.id());
                Ok(Some(RelValue::List(list.list(), "SilverStripe\\ORM\\ManyManyList")))
            }
            _ => Ok(None),
        }
    }

    /// `$this->$key` (__get): a getter, else the field
    fn magic_get(&self, ds: &DataStore, key: &str) -> PhpValue {
        self.getter(ds, &key.to_lowercase()).unwrap_or_else(|| self.get_field(key))
    }

    /// DataObject::merge($rightObj, $priority, $includeRelations, $overwriteWithEmpty). Ok(Err(warning))
    /// for the cases PHP rejects with a user_error (false). With relations PHP stops at the first
    /// many_many (the through relation LinkTracking every DataObject has): its list has no write()
    pub fn merge(&mut self, ds: &DataStore, right: &DataObject, priority: &str, include_relations: bool, overwrite_with_empty: bool) -> Result<Result<bool, String>, OrmError> {
        let left_class = self.get_field("ClassName").to_php_string();
        let right_class = right.get_field("ClassName").to_php_string();
        if left_class != right_class {
            return Ok(Err(format!("DataObject->merge(): Invalid object class '{right_class}'\n\t\t\t(expected '{left_class}').")));
        }
        if right.id() == 0 {
            return Ok(Err("DataObject->merge(): Please write your merged-in object to the database before merging,\n\t\t\t\tto make sure all relations are transferred properly.').".into()));
        }
        for (key, right_spec) in DataObjectSchema::field_specs(&right.class) {
            if key == "ID" {
                continue;
            }
            if right_spec == "ForeignKey" && !include_relations {
                continue;
            }
            let right_value = right.magic_get(ds, &key);
            if priority == "left" && !self.magic_get(ds, &key).strict_eq(&right_value) {
                continue;
            }
            if priority == "right" && !overwrite_with_empty && !right_value.truthy() {
                continue;
            }
            self.set(ds, &key, right_value);
        }
        if include_relations {
            if let Some((relationship, _)) = Self::many_many_of(&self.class).into_iter().next() {
                if let Some(t) = crate::orm::data_object_schema::data_object_many_many_through().into_iter().find(|t| t.name == relationship) {
                    let through = |owner: &DataObject| {
                        crate::orm::many_many_through_list::ManyManyThroughList::for_owner(
                            owner,
                            &DataObjectSchema::has_one_component(t.through, t.to).unwrap_or_default(),
                            t.through,
                            t.from,
                            t.to,
                        )
                    };
                    let right_ids = through(right).column_ids(ds)?;
                    if !right_ids.is_empty() {
                        let left = through(self);
                        for id in right_ids {
                            left.add(ds, id)?;
                        }
                    }
                    return Err(OrmError {
                        class: "BadMethodCallException",
                        message: "Object->__call(): the method 'write' does not exist on 'SilverStripe\\ORM\\ManyManyThroughList'".into(),
                        result: None,
                    });
                }
            }
        }
        Ok(Ok(true))
    }

    /// DataObject::setComponent($componentName, $item)
    pub fn set_component(&mut self, ds: &DataStore, component_name: &str, item: Option<&mut DataObject>) -> Result<(), OrmError> {
        if let Some(class) = DataObjectSchema::has_one_component(&self.class, component_name) {
            let mut id = PhpValue::Null;
            let mut item_class = PhpValue::Null;
            if let Some(item) = item {
                // Force item to be written if not by this point
                if !item.is_in_db() {
                    item.write(ds)?;
                }
                id = PhpValue::Int(item.id());
                item_class = PhpValue::Str(item.class.clone());
            }
            self.set_field(&format!("{component_name}ID"), id);
            // Update Class (Polymorphic has_one)
            if class == crate::orm::data_object_schema::DATA_OBJECT {
                self.set_field(&format!("{component_name}Class"), item_class);
            }
            self.eager_loaded_data.retain(|(r, _)| r != component_name);
            return Ok(());
        }
        if DataObjectSchema::belongs_to_component(&self.class, component_name, true).is_some() {
            if let Some(item) = item {
                // For belongs_to, add to has_one on other component
                let (_, join_field, polymorphic) =
                    DataObjectSchema::belongs_to_and_has_many_details(&self.class, component_name, "belongs_to").map_err(|e| OrmError::invalid_argument(e.trim_start_matches("InvalidArgumentException: ")))?;
                let join_field = if polymorphic { join_field } else { join_field[..join_field.len().saturating_sub(2)].to_string() };
                let mut me = self.clone();
                item.set_component(ds, &join_field, Some(&mut me))?;
            }
            return Ok(());
        }
        Err(OrmError::invalid_argument(format!("DataObject->setComponent(): Could not find component '{component_name}'.")))
    }
}

/// DataObject::write() catches a DuplicateEntryException: its key name and duplicated value
fn duplicate_entry(e: &OrmError) -> Option<(String, String)> {
    use crate::orm::connect::database_exception::{DatabaseException, DUPLICATE_ENTRY_EXCEPTION};
    if e.class != DUPLICATE_ENTRY_EXCEPTION {
        return None;
    }
    let d = DatabaseException::parse(&format!("{}: {}", e.class, e.message))?;
    Some((d.key_name?, d.duplicated_value?))
}

/// DataObject::singular_name() without `singular_name` config: the short class name split into words
fn default_singular_name(class: &str) -> String {
    let short = class.rsplit('\\').next().unwrap_or(class);
    let mut out = String::new();
    for (i, ch) in short.chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push(' ');
        } else if ch == '_' {
            continue;
        }
        out.push(ch);
    }
    // ucwords(trim(strtolower(...)))
    out.to_lowercase().split(' ').filter(|w| !w.is_empty()).map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// PHP ucwords() with the default delimiters (space, tab, CR, LF, form feed, vertical tab)
fn ucwords(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut up = true;
    for c in s.chars() {
        out.push(if up { c.to_ascii_uppercase() } else { c });
        up = matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0C' | '\x0B');
    }
    out
}

/// PHP ucfirst()
fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}
