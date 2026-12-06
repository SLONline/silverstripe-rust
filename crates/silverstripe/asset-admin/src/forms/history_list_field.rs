//! `SilverStripe\AssetAdmin\Forms\HistoryListField` – the React history list of a file (the History tab of
//! FileFormFactory, shown when FileFormFactory.show_history is set).
//!
//! The record is read when the form is built: getSchemaStateDefaults() gets its latest version as
//! `latest` (`Versioned::get_latest_version()`: ID and Version).

use framework::forms::form_field::{self, FormField, FormFieldTrait};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

/// The PHP class name of HistoryListField.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\HistoryListField";
const ANCESTRY: &[&str] = &[CLASS, form_field::FORM_FIELD];

/// `HistoryListField`: the React list of a file's versions.
#[derive(Clone)]
pub struct HistoryListField {
    /// The FormField this field extends.
    pub form_field: FormField,
    /// the latest version of getRecord(): `(ID, Version)`
    pub latest: Option<(i64, i64)>,
}

impl HistoryListField {
    /// `HistoryListField::create($name)`.
    pub fn new(name: &str) -> HistoryListField {
        let mut form_field = FormField::new(name, None);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_CUSTOM.into());
        form_field.schema_component = Some("HistoryList".into());
        HistoryListField { form_field, latest: None }
    }

    /// setRecord(): the latest version of the record (of its base class)
    pub fn set_record(mut self, ds: &DataStore, base_class: &str, id: i64) -> HistoryListField {
        self.latest = versioned::versioned::get_latest_version(ds, base_class, id)
            .ok()
            .flatten()
            .map(|v| (v.id(), v.get_field("Version").to_int()));
        self
    }
}

impl FormFieldTrait for HistoryListField {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// HistoryListField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut state = form_field::get_schema_state_defaults(self);
        if let Some((id, version)) = self.latest {
            let mut data = state.get("data").cloned().unwrap_or_else(PhpValue::arr);
            data.set("fileId", PhpValue::Int(id));
            data.set("latestVersionId", PhpValue::Int(version));
            state.set("data", data);
        }
        state
    }
}
