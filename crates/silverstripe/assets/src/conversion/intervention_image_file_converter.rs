//! `SilverStripe\Assets\Conversion\InterventionImageFileConverter` – converts images between the formats the
//! image backend (GD) supports, as an `ExtRewrite` variant (manipulateExtension()).

use super::{ConvertOption, FileConverter, FileConverterException};
use crate::image_manipulation::FileData;

/// `SilverStripe\Assets\Conversion\InterventionImageFileConverter`
pub struct InterventionImageFileConverter;

/// Intervention\Image\Drivers\Gd\Driver::supports(): the format of the extension or media type, if the
/// GD of the reference PHP has it (jpeg, webp, gif, png, bmp; no avif, tiff, jp2, heic)
pub fn gd_supports(identifier: &str) -> bool {
    matches!(
        identifier.to_lowercase().as_str(),
        "jpg" | "jpeg" | "pjpg" | "pjpeg" | "webp" | "gif" | "png" | "bmp"
            | "image/jpeg" | "image/jpg" | "image/pjpeg" | "image/x-jpeg" | "image/webp" | "image/x-webp" | "image/gif"
            | "image/png" | "image/x-png" | "image/bmp" | "image/ms-bmp" | "image/x-bitmap" | "image/x-bmp"
            | "image/x-ms-bmp" | "image/x-windows-bmp" | "image/x-win-bitmap" | "image/x-xbitmap" | "image/x-bmp3"
    )
}

/// validateOptions(): the problems of the options (only an integer `quality` is allowed)
fn validate_options(options: &[(String, ConvertOption)]) -> Vec<String> {
    let mut problems = vec![];
    for (key, value) in options {
        if key != "quality" {
            problems.push(format!("unexpected option '{key}'"));
            continue;
        }
        if !matches!(value, ConvertOption::Int(_)) {
            problems.push("quality value must be an integer".into());
        }
    }
    problems
}

impl FileConverter for InterventionImageFileConverter {
    fn supports_conversion(&self, from_extension: &str, to_extension: &str, options: &[(String, ConvertOption)]) -> bool {
        validate_options(options).is_empty() && gd_supports(from_extension) && gd_supports(to_extension)
    }

    fn convert(&self, from: &FileData, to_extension: &str, options: &[(String, ConvertOption)]) -> Result<FileData, FileConverterException> {
        let problems = validate_options(options);
        if !problems.is_empty() {
            return Err(FileConverterException::new(format!("Invalid options provided: {}", problems.join(", "))));
        }
        if !from.file_exists() {
            return Err(FileConverterException::new("Source file does not exist"));
        }
        if !gd_supports(to_extension) {
            return Err(FileConverterException::new(format!("Conversion to format '{to_extension}' is not supported.")));
        }
        let quality = options.iter().find_map(|(k, v)| match (k.as_str(), v) {
            ("quality", ConvertOption::Int(q)) => Some(*q),
            _ => None,
        });
        from.manipulate_extension(to_extension, quality)
            .ok_or_else(|| FileConverterException::new("File conversion resulted in null. Check whether original file actually exists."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports() {
        let c = InterventionImageFileConverter;
        assert!(c.supports_conversion("jpg", "webp", &[]));
        assert!(c.supports_conversion("PNG", "image/bmp", &[]));
        assert!(!c.supports_conversion("jpg", "avif", &[]));
        assert!(!c.supports_conversion("pdf", "png", &[]));
        assert!(c.supports_conversion("jpg", "png", &[("quality".into(), ConvertOption::Int(50))]));
        assert!(!c.supports_conversion("jpg", "png", &[("quality".into(), ConvertOption::Other("50".into()))]));
        assert!(!c.supports_conversion("jpg", "png", &[("size".into(), ConvertOption::Int(1))]));
    }
}
