//! `SilverStripe\AssetAdmin\Model\ThumbnailGenerator` – thumbnail links (URL of a public thumbnail, inline
//! base64 data of a protected one) for files in the CMS.
//!
//! `existingOnly()` (`Generates: false`, the AssetAdminOpen generator): the FitMax variant when the asset store
//! already has it. `*_data()`: the generating service of the upload fields (`ThumbnailGenerator.assetadmin`,
//! Generates: true) on the FileData of the request. Thumbnails take the first frame of an animated image (allowsAnimation false).

use std::path::Path;

use assets::image::{base64_encode, variant_name};
use assets::store::{mime_type, AssetStore, Visibility};
use assets::File;
use assets::image_manipulation::FileData;
use framework::php_serialize::PhpValue;

/// `private static $max_thumbnail_bytes`
pub const MAX_THUMBNAIL_BYTES: u64 = 200000;
/// `private static $method`
pub const METHOD: &str = "FitMax";

/// `ThumbnailGenerator`.
pub struct ThumbnailGenerator {
    /// `$generates`
    pub generates: bool,
    /// `$allowsAnimation` (ThumbnailGenerator.allows_animation false: thumbnails take the first frame)
    pub allows_animation: bool,
}

impl ThumbnailGenerator {
    /// ThumbnailGenerator::generateThumbnailLink()
    pub fn generate_thumbnail_link(&self, file: &File, base: &Path, width: i64, height: i64) -> Option<String> {
        let (filename, hash, variant) = self.generate_thumbnail(file, base, width, height)?;
        Self::generate_link(base, &filename, &hash, &variant)
    }

    /// ThumbnailGenerator::generateThumbnail(): the (Filename, Hash, Variant) of the thumbnail
    fn generate_thumbnail(&self, file: &File, base: &Path, width: i64, height: i64) -> Option<(String, String, String)> {
        // Image.resample_images is true
        if file.is_folder() || !file.exists(base) || !file.is_image() {
            return None;
        }
        let (filename, hash) = file.tuple()?;
        let variant = variant_name(METHOD, &[width, height]);
        // existingOnly(): manipulateImage() returns the variant only when it is stored
        if !self.generates && !AssetStore::new(base).exists(filename, hash, &variant) {
            return None;
        }
        Some((filename.to_string(), hash.to_string(), variant))
    }

    /// ThumbnailGenerator::generateLink()
    fn generate_link(base: &Path, filename: &str, hash: &str, variant: &str) -> Option<String> {
        let store = AssetStore::new(base);
        let (file_id, visibility, _) = store.locate(filename, hash, variant)?;
        let path = store.path(visibility, &file_id);
        let size = std::fs::metadata(&path).ok()?.len();
        if size > MAX_THUMBNAIL_BYTES {
            return None;
        }
        match visibility {
            Visibility::Public => Some(AssetStore::url_for(&file_id)),
            Visibility::Protected => {
                let data = std::fs::read(&path).ok()?;
                Some(format!("data:{};base64,{}", mime_type(&path), base64_encode(&data)))
            }
        }
    }
}

impl ThumbnailGenerator {
    // ---- generating mode (Generates: true, the upload field service) on the FileData of the request ----

    /// generateThumbnailLink($file, $width, $height)
    pub fn generate_thumbnail_link_data(&self, file: &FileData, width: i64, height: i64) -> PhpValue {
        match self.generate_thumbnail_data(file, width, height) {
            Some(thumbnail) => self.generate_link_data(&thumbnail),
            None => PhpValue::Null,
        }
    }

    /// generateThumbnail($file, $width, $height): ThumbnailGenerator.method FitMax
    pub fn generate_thumbnail_data(&self, file: &FileData, width: i64, height: i64) -> Option<FileData> {
        if !file.file_exists() || !file.is_image() {
            return None;
        }
        // Disable animation while generating thumbnail
        file.with_animation(self.allows_animation).fit_max(width, height)
    }

    /// generateLink($thumbnail): the URL of a public thumbnail, the inline data of a protected one
    /// (ThumbnailGenerator.thumbnail_links)
    pub fn generate_link_data(&self, thumbnail: &FileData) -> PhpValue {
        // Check if thumbnail can be found
        if !thumbnail.file_exists() || !thumbnail.is_image() {
            return PhpValue::Null;
        }
        // Ensure thumbnail doesn't exceed safe bounds
        if thumbnail.absolute_size().unwrap_or(0) > MAX_THUMBNAIL_BYTES {
            return PhpValue::Null;
        }
        match thumbnail.visibility() {
            Some(Visibility::Public) => thumbnail.url().map(PhpValue::Str).unwrap_or(PhpValue::Null),
            Some(Visibility::Protected) => match thumbnail.contents() {
                Some((data, mime)) => PhpValue::Str(format!("data:{mime};base64,{}", assets::image::base64_encode(&data))),
                None => PhpValue::Null,
            },
            None => PhpValue::Null,
        }
    }
}
