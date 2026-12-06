//! `SilverStripe\MimeValidator\MimeUploadValidatorException` (mimevalidator/src/MimeUploadValidatorException.php)

/// The MIME check could not be completed (no expected MIME type for the extension, no detected type)
#[derive(Debug, Clone, PartialEq)]
pub struct MimeUploadValidatorException {
    /// The exception message.
    pub message: String,
}

impl MimeUploadValidatorException {
    /// `new MimeUploadValidatorException($message)`.
    pub fn new(message: impl Into<String>) -> Self {
        MimeUploadValidatorException { message: message.into() }
    }

    /// Exception::getMessage()
    pub fn get_message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for MimeUploadValidatorException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MimeUploadValidatorException {}
