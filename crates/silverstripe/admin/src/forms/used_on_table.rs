//! `SilverStripe\Admin\Forms\UsedOnTable` – the React table of the records that use the form's record
//! ("Used on" tab of the file edit form).
//!
//! The record is the form record (`$form->getRecord()`), given as its ID and class. The `usage` action lists
//! `findAllRelatedData()` of the record; the extension hooks are registries: updateUsageExcludedClasses
//! (`register_excluded_class()`), updateUsageDataObject (`register_data_object_filter()`), and the record
//! methods it calls (getTitle(), i18n_singular_name(), getCMSEditLink()) come from `register_usage_record()`.

use std::sync::RwLock;

use framework::control::Response;
use framework::forms::form_field::{self, FieldRc, FormField, FormFieldTrait};
use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use crate::AdminRequest;

/// The PHP class name of UsedOnTable.
pub const CLASS: &str = "SilverStripe\\Admin\\Forms\\UsedOnTable";
const ANCESTRY: &[&str] = &[CLASS, form_field::FORM_FIELD];

/// `SilverStripe\Admin\Forms\UsedOnTable`: the "Used on" table of a record (its related data).
#[derive(Clone)]
pub struct UsedOnTable {
    /// The FormField base.
    pub form_field: FormField,
    /// getRecord(): `(ID, get_class($record))`
    pub record: Option<(i64, String)>,
}

impl UsedOnTable {
    /// A UsedOnTable field with the given name.
    pub fn new(name: &str) -> UsedOnTable {
        let mut form_field = FormField::new(name, None);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_CUSTOM.into());
        form_field.schema_component = Some("UsedOnTable".into());
        UsedOnTable { form_field, record: None }
    }
}

impl FormFieldTrait for UsedOnTable {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// UsedOnTable::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_data_defaults(self);
        let Some((id, class)) = self.record.as_ref().filter(|(id, _)| *id != 0) else { return defaults };
        let mut data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr);
        data = data.merge(&PhpValue::assoc(vec![
            ("recordId", PhpValue::Int(*id)),
            ("recordClass", PhpValue::str(class.as_str())),
            (
                "readUsageEndpoint",
                PhpValue::assoc(vec![("url", PhpValue::Str(form_field::link(self, Some("usage")))), ("method", PhpValue::str("get"))]),
            ),
        ]));
        defaults.set("data", data);
        defaults
    }
}

#[allow(unused)]
fn _unused(_: &FieldRc) {}

/// The methods of a record class the usage table calls; the module of the class registers them
pub trait UsageRecord: Sync {
    /// getTitle()
    fn title(&self, record: &DataObject) -> String {
        default_title(record)
    }
    /// i18n_singular_name()
    fn i18n_singular_name(&self, engine: &Engine, class: &str) -> String {
        default_singular_name(engine, class)
    }
    /// getCMSEditLink() (absolute; None: the class has none)
    fn cms_edit_link(&self, _st: &AdminRequest, _record: &DataObject) -> Option<String> {
        None
    }
}

/// The record methods of DataObject itself
struct Plain;
impl UsageRecord for Plain {}

static RECORDS: RwLock<Vec<(&'static str, &'static dyn UsageRecord)>> = RwLock::new(Vec::new());
static EXCLUDED: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());
static FILTERS: RwLock<Vec<fn(&DataObject) -> bool>> = RwLock::new(Vec::new());

/// register the record methods of a class (and its subclasses)
pub fn register_usage_record(class: &'static str, methods: &'static dyn UsageRecord) {
    RECORDS.write().unwrap().push((class, methods));
}

/// updateUsageExcludedClasses(): a class never queried nor shown
pub fn register_excluded_class(class: &'static str) {
    let mut r = EXCLUDED.write().unwrap();
    if !r.contains(&class) {
        r.push(class);
    }
}

/// updateUsageDataObject(): false drops the record from the table (sets it to null)
pub fn register_data_object_filter(keep: fn(&DataObject) -> bool) {
    FILTERS.write().unwrap().push(keep);
}

fn record_methods(class: &str) -> &'static dyn UsageRecord {
    let ancestry = DataObjectSchema::ancestry(class);
    let r = RECORDS.read().unwrap();
    ancestry.iter().rev().find_map(|c| r.iter().find(|(k, _)| k == c).map(|(_, m)| *m)).unwrap_or(&Plain)
}

/// DataObject::getTitle(): Title, else Name, else `#ID`
pub fn default_title(record: &DataObject) -> String {
    for field in ["Title", "Name"] {
        if DataObjectSchema::field_spec(record.class(), field).is_some() {
            return record.get_str(field);
        }
    }
    format!("#{}", record.id())
}

/// DataObject::i18n_singular_name(): `{class}.SINGULARNAME`, default singular_name() (the short class name
/// split at capitals)
pub fn default_singular_name(engine: &Engine, class: &str) -> String {
    let short = class.rsplit('\\').next().unwrap_or(class);
    let re = regex::Regex::new("_?([A-Z])").unwrap();
    let spaced = re.replace_all(short, " $1").trim().to_lowercase();
    let words: Vec<String> = spaced.split(' ').map(ucfirst).collect();
    engine.translate(&format!("{class}.SINGULARNAME"), &words.join(" "))
}

fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// UsedOnTable::usage(): the records that use `record` (`can_view`: `$record->canView()`), as JSON
pub fn usage(st: &AdminRequest, engine: &Engine, record: Option<&DataObject>, can_view: bool) -> Response {
    let mut usage = vec![];
    if let Some(record) = record.filter(|_| can_view) {
        let excluded: Vec<String> = EXCLUDED.read().unwrap().iter().map(|c| c.to_string()).collect();
        usage = crate::related_data::find_all(&st.store, record, &excluded);
    }
    let filters = FILTERS.read().unwrap().clone();
    let untitled = || engine.translate(&format!("{CLASS}.UNTITLED"), "Untitled");
    let mut rows = vec![];
    for obj in usage {
        if !filters.iter().all(|keep| keep(&obj)) {
            continue;
        }
        let m = record_methods(obj.class());
        let title = Some(m.title(&obj)).filter(|t| !t.is_empty()).unwrap_or_else(untitled);
        rows.push(PhpValue::assoc(vec![
            ("id", PhpValue::Int(obj.id())),
            ("title", PhpValue::Str(title)),
            ("type", PhpValue::Str(ucfirst(&m.i18n_singular_name(engine, obj.class())))),
            ("link", m.cms_edit_link(st, &obj).map(PhpValue::Str).unwrap_or(PhpValue::Null)),
            // updateUsageAncestorDataObjects() has no extension
            ("ancestors", PhpValue::list(vec![])),
        ]));
    }
    let body = PhpValue::assoc(vec![("usage", PhpValue::list(rows))]).json_encode();
    Response { status: 200, headers: vec![("content-type", "application/json".into())], body }
}
