//! `SilverStripe\VersionedAdmin\Forms\HistoryViewerField` – the React HistoryViewer of a record's versions
//! (versioned-admin/src/Forms/HistoryViewerField.php)

use framework::forms::form_field::{self, FieldRc, FormField, FormFieldTrait, FORM_FIELD};
use framework::php_serialize::PhpValue;

/// The PHP class name of HistoryViewerField.
pub const HISTORY_VIEWER_FIELD: &str = "SilverStripe\\VersionedAdmin\\Forms\\HistoryViewerField";
const ANCESTRY: &[&str] = &[HISTORY_VIEWER_FIELD, FORM_FIELD];

/// HistoryViewerField.default_page_size
pub fn default_page_size() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\VersionedAdmin\\Forms\\HistoryViewerField").get_int("default_page_size").unwrap_or(0)
}

/// What getSchemaDataDefaults() reads from getSourceRecord() (the form's record)
#[derive(Clone, Default)]
pub struct HistoryViewerSource {
    /// The ID of the record.
    pub record_id: i64,
    /// The class of the record.
    pub record_class: String,
    /// The singular name of the record's class (i18n_singular_name()).
    pub record_class_singular_name: String,
    /// getContextKey(): the base data table of the record's class
    pub context_key: String,
    /// getPreviewEnabled(): the record is CMSPreviewable
    pub is_previewable: bool,
    /// getIsRevertable(): canEdit() of the current member
    pub is_revertable: bool,
}

/// `HistoryViewerField`: the React history viewer of the form's record.
#[derive(Clone)]
pub struct HistoryViewerField {
    /// The FormField this field extends.
    pub form_field: FormField,
    /// The form's record, when there is one.
    pub source: Option<HistoryViewerSource>,
}

impl HistoryViewerField {
    /// `HistoryViewerField::create($name)` for the record `source`.
    pub fn new(name: &str, source: Option<HistoryViewerSource>) -> HistoryViewerField {
        let mut form_field = FormField::new(name, None);
        form_field.schema_component = Some("HistoryViewer".into());
        form_field.input_type = String::new();
        // setupDefaultClasses()
        form_field.extra_classes.push("fill-height".into());
        HistoryViewerField { form_field, source }
    }
}

impl FormFieldTrait for HistoryViewerField {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }
    /// Type()
    fn type_(&self) -> Option<String> {
        Some("history-viewer__container".into())
    }

    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut data = form_field::get_schema_data_defaults(self);
        let s = self.source.as_ref();
        let mut extra = data.get("data").cloned().filter(|d| matches!(d, PhpValue::Array(_))).unwrap_or_else(PhpValue::arr);
        extra.set("recordId", s.map(|s| PhpValue::Int(s.record_id)).unwrap_or(PhpValue::Null));
        extra.set("recordClass", s.map(|s| PhpValue::Str(s.record_class.clone())).unwrap_or(PhpValue::Null));
        extra.set("recordClassSingularName", s.map(|s| PhpValue::Str(s.record_class_singular_name.clone())).unwrap_or(PhpValue::Null));
        extra.set("contextKey", s.map(|s| PhpValue::Str(s.context_key.clone())).unwrap_or(PhpValue::Null));
        extra.set("isPreviewable", PhpValue::Bool(s.is_some_and(|s| s.is_previewable)));
        extra.set("isRevertable", PhpValue::Bool(s.is_some_and(|s| s.is_revertable)));
        extra.set("limit", PhpValue::Int(default_page_size()));
        extra.set("offset", PhpValue::Int(0));
        extra.set("page", PhpValue::Int(0));
        data.set("data", extra);
        data
    }
}
