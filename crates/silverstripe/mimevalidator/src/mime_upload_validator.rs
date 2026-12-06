//! `SilverStripe\MimeValidator\MimeUploadValidator` (mimevalidator/src/MimeUploadValidator.php): Upload_Validator with
//! an additional rule that the file's extension matches its contents (the detected MIME type, fuzzily matched).
//! The project's Injector config (app/_config/mimevalidator.yml) makes it the Upload_Validator of every upload.

use assets::upload_validator::UploadValidator;
use framework::control::request::UploadedFile;
use framework::view::i18n::Translator;
use regex::Regex;

use crate::config::{HTTP_MIME_TYPES, VALIDATOR_MIME_TYPES};
use crate::mime_upload_validator_exception::MimeUploadValidatorException;

/// The PHP class name of MimeUploadValidator.
pub const CLASS: &str = "SilverStripe\\MimeValidator\\MimeUploadValidator";

/// MimeUploadValidator extends Upload_Validator
pub struct MimeUploadValidator<'a> {
    /// The parent `Upload_Validator` (the rules this validator extends).
    pub upload_validator: &'a mut UploadValidator,
    /// `$filterPattern`: the preg_replace() pattern stripping the prefixes of MIME types for the fuzzy match
    filter_pattern: String,
}

/// pathinfo($name, PATHINFO_EXTENSION), lowercased
fn extension(name: &str) -> String {
    assets::file_name_filter::pathinfo(name).1.unwrap_or("").to_lowercase()
}

/// A PCRE pattern with delimiters and flags as a Rust regex
fn php_regex(pattern: &str) -> Option<Regex> {
    let delim = pattern.chars().next()?;
    let close = match delim {
        '(' => ')',
        '{' => '}',
        '[' => ']',
        '<' => '>',
        c => c,
    };
    let end = pattern.rfind(close).filter(|e| *e > 0)?;
    let body = &pattern[delim.len_utf8()..end];
    let flags: String = pattern[end + close.len_utf8()..].chars().filter(|f| "imsxU".contains(*f)).collect();
    let re = if flags.is_empty() { body.to_string() } else { format!("(?{flags}){body}") };
    Regex::new(&re).ok()
}

impl<'a> MimeUploadValidator<'a> {
    /// A validator around `upload_validator` with the default `$filterPattern`.
    pub fn new(upload_validator: &'a mut UploadValidator) -> Self {
        MimeUploadValidator { upload_validator, filter_pattern: "/.*[\\/\\.\\-\\+]/i".into() }
    }

    /// `MimeUploadValidator::setFilterPattern()`.
    pub fn set_filter_pattern(&mut self, pattern: &str) {
        self.filter_pattern = pattern.to_string();
    }

    /// `MimeUploadValidator::getFilterPattern()`.
    pub fn get_filter_pattern(&self) -> &str {
        &self.filter_pattern
    }

    /// isValidMime(): the temporary file has a valid MIME type for its extension (finfo FILEINFO_MIME_TYPE)
    pub fn is_valid_mime(&self, tmp: &UploadedFile) -> Result<bool, MimeUploadValidatorException> {
        let extension = extension(&tmp.name);
        // we can't check filenames without an extension or no temp file path, let them pass validation
        // (Rust: the uploaded part is always in memory)
        if extension.is_empty() {
            return Ok(true);
        }
        let expected_mimes = self.get_expected_mime_types(&tmp.name)?;
        if expected_mimes.is_empty() {
            return Err(MimeUploadValidatorException::new(format!("Could not find a MIME type for extension {extension}")));
        }
        let found_mime = crate::finfo::mime_type(&tmp.data);
        Ok(expected_mimes.iter().any(|expected| self.compare_mime(&found_mime, expected)))
    }

    /// getExpectedMimeTypes($file): the HTTP.MimeTypes type of the extension, then MimeUploadValidator.MimeTypes
    pub fn get_expected_mime_types(&self, name: &str) -> Result<Vec<String>, MimeUploadValidatorException> {
        let extension = extension(name);
        let mut expected: Vec<String> = vec![];
        // Get the mime types set in framework core
        if let Some((_, mime)) = HTTP_MIME_TYPES.iter().find(|(e, _)| *e == extension) {
            expected.push(mime.to_string());
        }
        // Get the mime types and their variations from mime validator
        if let Some((_, mimes)) = VALIDATOR_MIME_TYPES.iter().find(|(e, _)| *e == extension) {
            for mime in *mimes {
                if !expected.iter().any(|m| m == mime) {
                    expected.push(mime.to_string());
                }
            }
        }
        Ok(expected)
    }

    /// compareMime($first, $second): both MIME types without the known prefixes ("vnd.", "x-", …) are equal
    pub fn compare_mime(&self, first: &str, second: &str) -> bool {
        // preg_replace() returns null for an invalid pattern: null === null
        match php_regex(&self.filter_pattern) {
            Some(re) => re.replace_all(first, "") == re.replace_all(second, ""),
            None => true,
        }
    }

    /// validate(): parent::validate(), then the MIME check with its error message
    pub fn validate(&mut self, tmp: &UploadedFile, t: &Translator) -> bool {
        if !self.upload_validator.validate_upload_validator(tmp, t) {
            return false;
        }
        match self.is_valid_mime(tmp) {
            Ok(true) => true,
            Ok(false) => {
                let extension = extension(&tmp.name);
                self.upload_validator.errors.push(t.t(
                    &format!("{CLASS}.INVALIDMIME"),
                    "File type does not match extension (.{extension})",
                    &[("extension", extension)],
                ));
                false
            }
            Err(e) => {
                self.upload_validator.errors.push(t.t(
                    &format!("{CLASS}.FAILEDMIMECHECK"),
                    "MIME validation failed: {message}",
                    &[("message", e.get_message().to_string())],
                ));
                false
            }
        }
    }
}

/// Injector `SilverStripe\Assets\Upload_Validator: class: MimeUploadValidator` (app/_config/mimevalidator.yml)
fn injected_validate(v: &mut UploadValidator, tmp: &UploadedFile, t: &Translator) -> bool {
    MimeUploadValidator::new(v).validate(tmp, t)
}

/// Register MimeUploadValidator as the Upload_Validator class
pub fn register() {
    assets::upload_validator::set_injected_validate(injected_validate);
}
