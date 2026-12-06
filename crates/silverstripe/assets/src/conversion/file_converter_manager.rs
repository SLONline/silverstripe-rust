//! `SilverStripe\Assets\Conversion\FileConverterManager` – the converters of `FileConverterManager.converters`
//! in order; the first that supports the conversion does it.

use std::sync::RwLock;

use super::{ConvertOption, FileConverter, FileConverterException, InterventionImageFileConverter};
use crate::image_manipulation::FileData;

/// config `converters` (silverstripe/assets _config/conversion.yml: InterventionImageFileConverter)
static CONVERTERS: RwLock<Vec<&'static dyn FileConverter>> = RwLock::new(vec![]);
static DEFAULT: InterventionImageFileConverter = InterventionImageFileConverter;

/// Adds a converter to `FileConverterManager.converters` (after the default one)
pub fn register_converter(converter: &'static dyn FileConverter) {
    CONVERTERS.write().unwrap().push(converter);
}

/// `SilverStripe\Assets\Conversion\FileConverterManager`
pub struct FileConverterManager;

impl FileConverterManager {
    fn converters() -> Vec<&'static dyn FileConverter> {
        let mut out: Vec<&'static dyn FileConverter> = vec![&DEFAULT];
        out.extend(CONVERTERS.read().unwrap().iter().copied());
        out
    }

    /// convert(): `from` as a `to_extension` file, by the first converter that supports it
    pub fn convert(from: &FileData, to_extension: &str, options: &[(String, ConvertOption)]) -> Result<FileData, FileConverterException> {
        let from_extension = from.get_extension();
        for converter in Self::converters() {
            if converter.supports_conversion(&from_extension, to_extension, options) {
                return converter.convert(from, to_extension, options);
            }
        }
        Err(FileConverterException::new(format!("No file converter available to convert '{from_extension}' to '{to_extension}'.")))
    }
}
