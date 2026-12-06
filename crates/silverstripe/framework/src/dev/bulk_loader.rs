//! `SilverStripe\Dev\BulkLoader` – the abstract importer: its settings, load() and getImportSpec().
//!
//! The record permissions (canEdit(), canCreate(), canDelete()) of the imported class come from the creator
//! (ModelAdmin::getModelImporters()), which knows the records' CMS classes.

use std::rc::Rc;

use crate::forms::form_field::name_to_label;
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

use super::bulk_loader_result::BulkLoaderResult;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\BulkLoader";

/// canEdit() / canCreate() / canDelete() of a record
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Can {
    /// canEdit()
    Edit,
    /// canCreate()
    Create,
    /// canDelete()
    Delete,
}

/// The permission check of a record of the imported class
pub type RecordAccess = Rc<dyn Fn(&DataStore, &DataObject, Can) -> bool>;

/// An exception of a load: an HTTPResponse_Exception (403 of a permission check) passes through processAll(),
/// any other exception ends the import with "Failed to parse"
#[derive(Clone, Debug)]
pub enum LoaderError {
    /// an HTTPResponse_Exception: status code and message
    Http(u16, String),
    /// any other exception, with its message
    Exception(String),
}

impl From<OrmError> for LoaderError {
    fn from(e: OrmError) -> Self {
        LoaderError::Exception(e.message)
    }
}

/// getImportSpec(): the database columns with their labels and the relations with their classes
#[derive(Clone, Debug, Default)]
pub struct ImportSpec {
    /// database field => label
    pub fields: Vec<(String, String)>,
    /// relation name => related class
    pub relations: Vec<(String, String)>,
}

/// The properties of a BulkLoader
#[derive(Clone)]
pub struct BulkLoaderSettings {
    /// `$objectClass`
    pub object_class: String,
    /// `$deleteExistingRecords`
    pub delete_existing_records: bool,
    /// setCheckPermissions()
    pub check_permissions: bool,
    /// the permission check of a record (None: everything is allowed)
    pub access: Option<RecordAccess>,
    /// Director::isDev(): the reason of a failed parse is printed too
    pub is_dev: bool,
}

impl BulkLoaderSettings {
    /// The settings for importing `object_class`: no deletion, no permission checks, not dev
    pub fn new(object_class: &str) -> BulkLoaderSettings {
        BulkLoaderSettings { object_class: object_class.into(), delete_existing_records: false, check_permissions: false, access: None, is_dev: false }
    }

    /// `$record->can…()` (no access callback: allowed)
    pub fn can(&self, ds: &DataStore, record: &DataObject, can: Can) -> bool {
        self.access.as_ref().is_none_or(|a| a(ds, record, can))
    }

    /// i18n_singular_name() of the imported class
    pub fn singular_name(&self, t: &Translator) -> String {
        singular_name_of(t, &self.object_class)
    }
}

/// i18n_singular_name() of a class
pub fn singular_name_of(t: &Translator, class: &str) -> String {
    let short = class.rsplit('\\').next().unwrap_or(class);
    t.t(&format!("{class}.SINGULARNAME"), &name_to_label(short), &[])
}

/// The importer: a subclass implements processAll() and processRecord()
pub trait BulkLoader {
    /// The loader's properties
    fn settings(&self) -> &BulkLoaderSettings;
    /// The loader's properties, mutably
    fn settings_mut(&mut self) -> &mut BulkLoaderSettings;

    /// processAll($filepath, $preview): the result and what the loader printed
    fn process_all(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8], preview: bool) -> Result<(BulkLoaderResult, String), LoaderError>;

    /// processRecord($record, $columnMap, $results, $preview): the ID of the written record (0 for a new one
    /// in a preview)
    fn process_record(&self, ds: &DataStore, t: &Translator, record: &[(String, PhpValue)], results: &mut BulkLoaderResult, preview: bool) -> Result<i64, LoaderError>;

    /// preview($filepath): processAll() without writing
    fn preview(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8]) -> Result<(BulkLoaderResult, String), LoaderError> {
        self.process_all(ds, t, filepath, data, true)
    }

    /// getImportSpec()
    fn get_import_spec(&self, t: &Translator) -> ImportSpec;

    /// load(): the existing records removed first when `$deleteExistingRecords` is set
    fn load(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8]) -> Result<(BulkLoaderResult, String), LoaderError> {
        let s = self.settings();
        if s.delete_existing_records {
            let records = DataList::create(&s.object_class).to_vec(ds)?;
            if s.check_permissions {
                // We need to check each record, in case there's some fancy conditional logic in the canDelete method.
                for record in &records {
                    if !s.can(ds, record, Can::Delete) {
                        let message = t.t(&format!("{CLASS}.CANNOT_DELETE"), "Not allowed to delete '{type}' records", &[("type", s.singular_name(t))]);
                        return Err(LoaderError::Http(403, message));
                    }
                }
            }
            // DataList::removeAll()
            for mut record in records {
                record.delete(ds)?;
            }
        }
        self.process_all(ds, t, filepath, data, false)
    }
}

/// DataObject::fieldLabels(false): `{class}.db_{name}` of each database field, then the class's own labels
pub fn db_field_labels(t: &Translator, class: &str, db: &[(&str, &str)], own: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    let mut labels: Vec<(String, String)> = db.iter().map(|(name, _)| (name.to_string(), t.t(&format!("{class}.db_{name}"), &name_to_label(name), &[]))).collect();
    for (name, key, default) in own {
        let label = t.t(key, default, &[]);
        match labels.iter_mut().find(|(n, _)| n == name) {
            Some(l) => l.1 = label,
            None => labels.push((name.to_string(), label)),
        }
    }
    labels
}

/// isNullValue(): `empty($val) && $val !== '0'`
pub fn is_null_value(val: &PhpValue) -> bool {
    !val.truthy() && !matches!(val, PhpValue::Str(s) if s == "0")
}
