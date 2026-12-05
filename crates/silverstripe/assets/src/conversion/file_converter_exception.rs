//! `SilverStripe\Assets\Conversion\FileConverterException` – a file could not be converted.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileConverterException {
    pub message: String,
}

impl FileConverterException {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

impl std::fmt::Display for FileConverterException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FileConverterException {}
