//! `SilverStripe\Forms\UploadReceiver` – the Upload of a file field: its validator settings (allowed
//! extensions, maximum size) and the folder uploads go to.
//!
//! Upload and File live in the assets crate, which registers an [`UploadHandler`] that validates an uploaded
//! file and loads it into a File record (Upload::validate(), Upload::loadIntoFile()).

use std::sync::RwLock;

use crate::control::request::UploadedFile;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::DataStore;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Forms\UploadReceiver`.
pub const UPLOAD_RECEIVER: &str = "SilverStripe\\Forms\\UploadReceiver";

/// Upload / Upload_Validator of the assets module
pub trait UploadHandler: Send + Sync {
    /// `$this->upload->validate($tmpFile)`: the errors (empty: valid)
    fn validate(&self, tmp: &UploadedFile, receiver: &UploadReceiver, t: &Translator) -> Vec<String>;

    /// FileField::saveInto(): the file class of the extension (or of the has_one relation when
    /// `relation_auto_setting`), `loadIntoFile($tmp, $file, $folderName)` and `{$name}ID` of the record
    fn save_into(&self, ds: &DataStore, tmp: &UploadedFile, record: &mut DataObject, name: &str, relation_auto_setting: bool, receiver: &UploadReceiver) -> Result<(), OrmError>;
}

static HANDLER: RwLock<Option<&'static dyn UploadHandler>> = RwLock::new(None);

/// The assets module's Upload
pub fn register(handler: &'static dyn UploadHandler) {
    *HANDLER.write().unwrap() = Some(handler);
}

/// The registered `UploadHandler` (None until the assets module registers one).
pub fn handler() -> Option<&'static dyn UploadHandler> {
    *HANDLER.read().unwrap()
}

/// `UploadReceiver`: the Upload of a file field: its validator settings (allowed extensions, maximum size) and the
/// folder uploads go to.
#[derive(Clone, Debug, Default)]
pub struct UploadReceiver {
    /// `$this->getValidator()->getAllowedExtensions()` (File.allowed_extensions without '')
    pub allowed_extensions: Vec<String>,
    /// `$this->getValidator()->getAllowedMaxFileSize()`
    pub max_file_size: Option<i64>,
    /// `$folderName` (None: false, Upload.uploads_folder)
    pub folder_name: Option<String>,
}

impl UploadReceiver {
    /// setAllowedExtensions($rules)
    pub fn set_allowed_extensions(&mut self, rules: &[&str]) {
        self.allowed_extensions = rules.iter().map(|r| r.to_lowercase()).collect();
    }

    /// getAllowedExtensions()
    pub fn get_allowed_extensions(&self) -> &[String] {
        &self.allowed_extensions
    }

    /// setFolderName($folderName)
    pub fn set_folder_name(&mut self, folder_name: Option<&str>) {
        self.folder_name = folder_name.map(str::to_string);
    }

    /// getFolderName(): the field's folder, else Upload.uploads_folder
    pub fn get_folder_name(&self) -> String {
        match &self.folder_name {
            Some(f) => f.clone(),
            None => crate::core::config::config::Config::for_class("SilverStripe\\Assets\\Upload").get_string("uploads_folder").unwrap_or_default(),
        }
    }
}
