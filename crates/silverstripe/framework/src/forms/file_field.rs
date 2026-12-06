//! `SilverStripe\Forms\FileField` – `<input type="file">` with the MAX_FILE_SIZE hidden input.
//!
//! UploadReceiver's Upload_Validator lives in the assets crate: the creator passes its allowed extensions and
//! its allowed maximum file size; validate() and saveInto() go through the assets module's upload handler.
//! `$_FILES[$name]` is the uploaded file the form's request handler gives the field.

use super::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\FileField`.
pub const FILE_FIELD: &str = "SilverStripe\\Forms\\FileField";
const ANCESTRY: &[&str] = &[FILE_FIELD, form_field::FORM_FIELD];

/// `FileField`: `<input type="file">` with the MAX_FILE_SIZE hidden input.
#[derive(Clone)]
pub struct FileField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$this->getValidator()->getAllowedExtensions()`
    pub allowed_extensions: Vec<String>,
    /// `$this->getValidator()->getAllowedMaxFileSize()`
    pub max_file_size: Option<i64>,
    /// `$folderName` of UploadReceiver (None: Upload.uploads_folder)
    pub folder_name: Option<String>,
    /// setRelationAutoSetting()
    pub relation_auto_setting: bool,
    /// `$_FILES[$this->getName()]`
    pub uploaded: Option<crate::control::request::UploadedFile>,
}

impl FileField {
    /// A FileField with the given allowed extensions and maximum file size (the Upload validator settings).
    pub fn new(name: &str, title: Option<PhpValue>, allowed_extensions: Vec<String>, max_file_size: Option<i64>) -> FileField {
        let mut form_field = FormField::new(name, title);
        form_field.input_type = "file".into();
        FileField { form_field, allowed_extensions, max_file_size, folder_name: None, relation_auto_setting: true, uploaded: None }
    }

    /// The UploadReceiver settings of the field
    pub fn receiver(&self) -> crate::forms::upload_receiver::UploadReceiver {
        crate::forms::upload_receiver::UploadReceiver {
            allowed_extensions: self.allowed_extensions.clone(),
            max_file_size: self.max_file_size,
            folder_name: self.folder_name.clone(),
        }
    }

    /// getAcceptFileTypes(): `.ext` and its HTTP.MimeTypes type for each allowed extension, unique
    fn get_accept_file_types(&self) -> Vec<String> {
        let mut accept: Vec<String> = vec![];
        for ext in &self.allowed_extensions {
            let mut add = |v: String| {
                if !accept.contains(&v) {
                    accept.push(v);
                }
            };
            add(format!(".{ext}"));
            if let Some(mime) = crate::control::http_mime_types::mime_type_for_extension(ext) {
                add(mime.to_string());
            }
        }
        accept
    }
}

impl FormFieldTrait for FileField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// FileField::getAttributes(): `accept` first
    fn get_attributes(&self) -> PhpValue {
        let attributes = form_field::get_attributes(self.as_dyn());
        let accept = self.get_accept_file_types();
        if accept.is_empty() {
            return attributes;
        }
        PhpValue::assoc(vec![("accept", PhpValue::Str(accept.join(",")))]).merge(&attributes)
    }
    /// FileField::getValue(): `$_FILES[$this->getName()]`
    fn get_value(&self) -> PhpValue {
        match &self.uploaded {
            Some(f) => PhpValue::assoc(vec![
                ("name", PhpValue::Str(f.name.clone())),
                ("type", PhpValue::Str(f.content_type.clone())),
                ("tmp_name", PhpValue::str("")),
                ("error", PhpValue::Int(f.error)),
                ("size", PhpValue::Int(f.size as i64)),
            ]),
            None => PhpValue::Null,
        }
    }
    /// FileField::validate(): the field validators, then (updateValidate) the upload's errors as field errors
    /// `$_FILES[$this->name]`
    fn receive_uploaded_files(&mut self, files: &[(String, crate::control::request::UploadedFile)], _loaded: bool) {
        let name = self.get_name();
        self.uploaded = files.iter().find(|(n, _)| *n == name).map(|(_, f)| f.clone());
    }
    fn validate(&self, t: &crate::view::i18n::Translator) -> crate::forms::validation::ValidationResult {
        let mut result = form_field::validate(self.as_dyn(), t);
        if let (Some(tmp), Some(h)) = (&self.uploaded, crate::forms::upload_receiver::handler()) {
            for error in h.validate(tmp, &self.receiver(), t) {
                result.add_field_error(&self.form_field.name, &error, "validation");
            }
        }
        result
    }
    /// FileField::saveInto(): nothing without an uploaded file
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        let Some(tmp) = self.uploaded.as_ref().filter(|f| f.error != 4) else { return Ok(()) };
        match crate::forms::upload_receiver::handler() {
            Some(h) => h.save_into(ds, tmp, record, &self.form_field.name, self.relation_auto_setting, &self.receiver()),
            None => Ok(()),
        }
    }
    /// FileField::Field(): the MaxFileSize property
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let size = self.max_file_size.map(|s| Value::Int(s)).unwrap_or(Value::Null);
        props.insert("MaxFileSize".into(), size);
        form_field::field(self.as_dyn(), r, props)
    }
}
