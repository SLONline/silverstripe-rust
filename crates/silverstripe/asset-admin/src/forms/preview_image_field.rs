//! `SilverStripe\AssetAdmin\Forms\PreviewImageField` – the preview (and replace upload) of the file in the edit
//! form (React PreviewImageField).
//!
//! The record is read when the form is built: getSchemaStateDefaults() gets its values as [`PreviewRecord`].

use framework::forms::form_field::{self, FieldRc, FormField, FormFieldTrait};
use framework::php_serialize::PhpValue;

/// The PHP class name of PreviewImageField.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\PreviewImageField";
const ANCESTRY: &[&str] = &[CLASS, form_field::FORM_FIELD];

/// The values of getRecord() that getSchemaStateDefaults() reads
#[derive(Clone)]
pub struct PreviewRecord {
    /// `$record->ID`.
    pub id: i64,
    /// `(int) $record->Parent()->ID`
    pub parent_id: i64,
    /// `$record->Link()`
    pub url: PhpValue,
    /// `$record->Version`.
    pub version: i64,
    /// `$record->exists()`
    pub exists: bool,
    /// `$record->PreviewLink()`
    pub preview: PhpValue,
    /// 'folder' or appCategory()
    pub category: PhpValue,
    /// `$record->FileFilename`.
    pub file_filename: PhpValue,
    /// `$record->FileHash`.
    pub file_hash: PhpValue,
    /// `$record->FileVariant`.
    pub file_variant: PhpValue,
}

/// `PreviewImageField`: the preview and the replace-file upload of the file form.
#[derive(Clone)]
pub struct PreviewImageField {
    /// The FormField this field extends.
    pub form_field: FormField,
    /// setRecordID() with the record it finds
    pub record: Option<PreviewRecord>,
    /// AssetAdmin::singleton()->Link('api/uploadFile')
    pub upload_file_url: String,
}

impl PreviewImageField {
    /// `PreviewImageField::create($name)` uploading to `upload_file_url`.
    pub fn new(name: &str, upload_file_url: &str) -> PreviewImageField {
        let mut form_field = FormField::new(name, None);
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_CUSTOM.into());
        form_field.schema_component = Some("PreviewImageField".into());
        PreviewImageField { form_field, record: None, upload_file_url: upload_file_url.into() }
    }
}

impl FormFieldTrait for PreviewImageField {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// PreviewImageField::performReadonlyTransformation(): the field itself, readonly
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }
    /// PreviewImageField::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_data_defaults(self);
        let mut data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr);
        data.set(
            "uploadFileEndpoint",
            PhpValue::assoc(vec![
                ("url", PhpValue::Str(self.upload_file_url.clone())),
                ("method", PhpValue::str("post")),
                ("payloadFormat", PhpValue::str("urlencoded")),
            ]),
        );
        defaults.set("data", data);
        defaults
    }
    /// PreviewImageField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_state_defaults(self);
        if let Some(r) = &self.record {
            let data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr);
            let data = data.merge(&PhpValue::assoc(vec![
                ("id", PhpValue::Int(r.id)),
                ("parentid", PhpValue::Int(r.parent_id)),
                ("url", r.url.clone()),
                ("version", PhpValue::Int(r.version)),
                ("exists", PhpValue::Bool(r.exists)),
                ("preview", r.preview.clone()),
                ("category", r.category.clone()),
                (
                    "initialValues",
                    PhpValue::assoc(vec![
                        ("FileFilename", r.file_filename.clone()),
                        ("FileHash", r.file_hash.clone()),
                        ("FileVariant", r.file_variant.clone()),
                    ]),
                ),
                ("nameField", PhpValue::str("Name")),
            ]));
            defaults.set("data", data);
        }
        defaults
    }
}
