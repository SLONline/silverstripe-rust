//! `SilverStripe\Assets\Conversion\FileConverter` – a class that converts a file from one format to another.

use super::FileConverterException;
use crate::image_manipulation::FileData;

/// A value of the `$options` array (only what the converters tell apart: an integer or anything else)
#[derive(Clone, Debug, PartialEq)]
pub enum ConvertOption {
    /// An integer option.
    Int(i64),
    /// Any other option value.
    Other(String),
}

/// `SilverStripe\Assets\Conversion\FileConverter`
pub trait FileConverter: Sync {
    /// supportsConversion(): whether this converter can convert `from_extension` files into `to_extension`
    /// with these options
    fn supports_conversion(&self, from_extension: &str, to_extension: &str, options: &[(String, ConvertOption)]) -> bool;

    /// convert(): the converted file as a variant of `from`
    fn convert(&self, from: &FileData, to_extension: &str, options: &[(String, ConvertOption)]) -> Result<FileData, FileConverterException>;
}
