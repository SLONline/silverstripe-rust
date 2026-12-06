//! `SilverStripe\Assets\Upload_Validator` – validates an uploaded file ($_FILES entry) against the allowed
//! extensions and maximum file sizes.
//!
//! Rust differences: the upload is the parsed multipart part (no tmp_name, so is_uploaded_file() always
//! holds); the PHP ini limits are those of the reference PHP (upload_max_filesize 48M, post_max_size 64M).

use framework::control::request::UploadedFile;
use framework::view::i18n::Translator;

/// UPLOAD_ERR_* constants
pub const UPLOAD_ERR_OK: i64 = 0;
/// The file exceeds `upload_max_filesize`.
pub const UPLOAD_ERR_INI_SIZE: i64 = 1;
/// The file exceeds the form's `MAX_FILE_SIZE`.
pub const UPLOAD_ERR_FORM_SIZE: i64 = 2;
/// The file was only partly uploaded.
pub const UPLOAD_ERR_PARTIAL: i64 = 3;
/// No file was uploaded.
pub const UPLOAD_ERR_NO_FILE: i64 = 4;
/// The temporary folder is missing.
pub const UPLOAD_ERR_NO_TMP_DIR: i64 = 6;
/// The file could not be written to disk.
pub const UPLOAD_ERR_CANT_WRITE: i64 = 7;

/// maxUploadSizeFromPHPIni(): min(upload_max_filesize, post_max_size)
const MAX_UPLOAD_SIZE_FROM_PHP_INI: i64 = 48 * 1024 * 1024;

const FILE: &str = "SilverStripe\\Assets\\File";

/// validate() of the class the Injector creates for `Upload_Validator` (a subclass such as MimeUploadValidator, which
/// calls `validate_upload_validator()` as parent::validate())
pub type InjectedValidate = fn(&mut UploadValidator, &UploadedFile, &Translator) -> bool;

static INJECTED_VALIDATE: std::sync::OnceLock<InjectedValidate> = std::sync::OnceLock::new();

/// Injector config `SilverStripe\Assets\Upload_Validator: class: …` (once, at startup)
pub fn set_injected_validate(f: InjectedValidate) {
    let _ = INJECTED_VALIDATE.set(f);
}

/// `SilverStripe\Assets\Upload_Validator`
#[derive(Clone, Debug, Default)]
pub struct UploadValidator {
    /// The errors of the last validation.
    pub errors: Vec<String>,
    /// `$allowedMaxFileSize`: extension, `[category]` or `*` → bytes
    pub allowed_max_file_size: Vec<(String, i64)>,
    /// `$allowedExtensions` (setAllowedExtensions()).
    pub allowed_extensions: Vec<String>,
}

impl UploadValidator {
    /// clearErrors()
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// setAllowedExtensions(): lowercased
    pub fn set_allowed_extensions(&mut self, rules: &[&str]) {
        self.allowed_extensions = rules.iter().map(|r| r.to_lowercase()).collect();
    }

    /// getAllowedMaxFileSize($ext): Upload_Validator.default_max_file_size is empty, so the PHP ini maximum
    pub fn get_allowed_max_file_size(&mut self, ext: Option<&str>) -> Option<i64> {
        if self.allowed_max_file_size.is_empty() {
            self.allowed_max_file_size.push(("*".into(), MAX_UPLOAD_SIZE_FROM_PHP_INI));
        }
        let get = |k: &str| self.allowed_max_file_size.iter().find(|(r, _)| r == k).map(|(_, v)| *v);
        if let Some(ext) = ext {
            let ext = ext.to_lowercase();
            if let Some(v) = get(&ext) {
                return Some(v);
            }
            if let Some(category) = crate::get_app_category(&ext) {
                if let Some(v) = get(&format!("[{category}]")) {
                    return Some(v);
                }
            }
        }
        get("*")
    }

    /// getFileExtension(): the lowercased pathinfo() extension ('' without one)
    pub fn get_file_extension(tmp: &UploadedFile) -> String {
        crate::file_name_filter::pathinfo(&tmp.name).1.unwrap_or("").to_lowercase()
    }

    fn is_valid_size(&mut self, tmp: &UploadedFile) -> bool {
        if tmp.error == UPLOAD_ERR_INI_SIZE || tmp.error == UPLOAD_ERR_FORM_SIZE {
            return false;
        }
        let max = self.get_allowed_max_file_size(Some(&Self::get_file_extension(tmp))).unwrap_or(0);
        tmp.size == 0 || max == 0 || (tmp.size as i64) < max
    }

    fn is_valid_extension(&self, tmp: &UploadedFile) -> bool {
        self.allowed_extensions.is_empty() || self.allowed_extensions.contains(&Self::get_file_extension(tmp))
    }

    /// validate() of the injected class (Upload_Validator unless the Injector replaces it)
    pub fn validate(&mut self, tmp: &UploadedFile, t: &Translator) -> bool {
        match INJECTED_VALIDATE.get() {
            Some(f) => f(self, tmp, t),
            None => self.validate_upload_validator(tmp, t),
        }
    }

    /// Upload_Validator::validate(): false with the error in `errors`
    pub fn validate_upload_validator(&mut self, tmp: &UploadedFile, t: &Translator) -> bool {
        // we don't validate for empty upload fields yet
        if tmp.name.is_empty() {
            return true;
        }
        // isValidUpload()
        if [UPLOAD_ERR_NO_FILE, UPLOAD_ERR_NO_TMP_DIR, UPLOAD_ERR_CANT_WRITE].contains(&tmp.error) {
            self.errors.push(t.t(&format!("{FILE}.NOVALIDUPLOAD"), "File is not a valid upload", &[]));
            return false;
        }
        // isCompleteUpload()
        if tmp.error == UPLOAD_ERR_PARTIAL {
            self.errors.push(t.t(&format!("{FILE}.PARTIALUPLOAD"), "File did not finish uploading, please try again", &[]));
            return false;
        }
        // isFileEmpty()
        if tmp.error == UPLOAD_ERR_OK && tmp.size == 0 {
            self.errors.push(t.t(&format!("{FILE}.NOFILESIZE"), "Filesize is zero bytes.", &[]));
            return false;
        }
        if !self.is_valid_size(tmp) {
            let max = self.get_allowed_max_file_size(Some(&Self::get_file_extension(tmp))).unwrap_or(0);
            let arg = crate::format_size(max.max(0) as u64);
            self.errors.push(t.t(&format!("{FILE}.TOOLARGE"), "Filesize is too large, maximum {size} allowed", &[("size", arg)]));
            return false;
        }
        if !self.is_valid_extension(tmp) {
            self.errors.push(t.t(
                &format!("{FILE}.INVALIDEXTENSION_SHORT_EXT"),
                "Extension '{extension}' is not allowed",
                &[("extension", Self::get_file_extension(tmp))],
            ));
            return false;
        }
        true
    }
}
