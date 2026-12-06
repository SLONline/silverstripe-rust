//! `SilverStripe\AssetAdmin\Helper\ImageThumbnailHelper` – generates the CMS thumbnails (the upload field's
//! small one and AssetAdmin's) of every image that has none yet, skipping images over the size limit.
//! The logger (`LoggerInterface.quiet`) is a callback.

use std::rc::Rc;

use assets::image::variant_name;
use assets::image_manipulation::{FileData, FileEnv};
use assets::store::AssetStore;
use assets::{File, FILE_COLUMNS};
use sea_query::{Alias, Query};

use crate::controller::asset_admin::{THUMBNAIL, UPLOAD_FIELD_THUMBNAIL};
use crate::model::thumbnail_generator::{ThumbnailGenerator, METHOD};

/// The PHP class name of ImageThumbnailHelper.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Helper\\ImageThumbnailHelper";

/// Psr log levels of the messages
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    /// `LogLevel::DEBUG`.
    Debug,
    /// `LogLevel::WARNING`.
    Warning,
}

/// `ImageThumbnailHelper`: generates the CMS thumbnails of all images.
pub struct ImageThumbnailHelper {
    /// getMaxImageFileSize(): bytes (0: no limit)
    pub max_image_file_size: u64,
    /// `$processedBatchSize`
    pub processed_batch_size: usize,
    /// The logger of the progress messages.
    pub logger: Box<dyn Fn(Level, &str)>,
}

/// Convert::memstring2bytes(): "9M" → 9437184
pub fn memstring2bytes(s: &str) -> u64 {
    let s = s.trim();
    let unit = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').trim().to_lowercase();
    let num: f64 = s[..s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').len()].parse().unwrap_or(0.0);
    let pow = match unit.chars().next() {
        Some('k') => 1,
        Some('m') => 2,
        Some('g') => 3,
        Some('t') => 4,
        Some('p') => 5,
        Some('e') => 6,
        Some('z') => 7,
        Some('y') => 8,
        _ => 0,
    };
    (num * 1024f64.powi(pow)).round() as u64
}

impl ImageThumbnailHelper {
    /// __construct($maxImageFileSize = '9M')
    pub fn new(max_image_file_size: &str, logger: Box<dyn Fn(Level, &str)>) -> Self {
        ImageThumbnailHelper { max_image_file_size: memstring2bytes(max_image_file_size), processed_batch_size: 100, logger }
    }

    /// run(): the number of images thumbnails were generated for
    pub fn run(&self, env: Rc<dyn FileEnv>) -> usize {
        let store = env.store();
        let q = Query::select().columns(FILE_COLUMNS.iter().map(|c| Alias::new(*c))).from(Alias::new("File")).to_owned();
        let files = File::query(store, &q);
        let total = files.len();
        if total == 0 {
            return 0;
        }
        (self.logger)(Level::Debug, &format!("Inspecting {total} files"));
        let (mut inspected, mut generated_count) = (0usize, 0usize);
        for file in files {
            let filename = file.filename.clone().unwrap_or_default();
            let data = FileData::new(file, env.clone());
            // Skip if file is not an image
            if !data.is_image() {
                (self.logger)(Level::Debug, &format!("File is not an image: {filename}"));
                continue;
            }
            // Skip if file is too large
            if self.max_image_file_size > 0 && data.absolute_size().unwrap_or(0) > self.max_image_file_size {
                (self.logger)(Level::Warning, &format!("File too large for generating its thumbnail: {filename}"));
                continue;
            }
            if self.generate_thumbnails(store, &data) > 0 {
                generated_count += 1;
                (self.logger)(Level::Debug, &format!("Generated thumbnail for {filename}"));
            }
            inspected += 1;
            if inspected % self.processed_batch_size == 0 {
                (self.logger)(Level::Debug, &format!("[{inspected} / {total}, {}% complete]", inspected * 100 / total));
            }
        }
        generated_count
    }

    /// generateThumbnails(): the thumbnails generated (not those already stored); Image.resample_images is true
    fn generate_thumbnails(&self, store: &framework::orm::DataStore, data: &FileData) -> usize {
        let generator = ThumbnailGenerator { generates: true, allows_animation: false };
        let asset_store = AssetStore::new(&store.base_path);
        let mut generated = 0;
        for (w, h) in [UPLOAD_FIELD_THUMBNAIL, THUMBNAIL] {
            let variant = variant_name(METHOD, &[w, h]);
            if asset_store.exists(&data.filename, &data.hash, &variant) {
                continue;
            }
            // Not all file formats support thumbnail generation
            if generator.generate_thumbnail_data(data, w, h).is_some() {
                generated += 1;
            }
        }
        generated
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn memstring() {
        assert_eq!(super::memstring2bytes("9M"), 9 * 1024 * 1024);
        assert_eq!(super::memstring2bytes("512k"), 512 * 1024);
        assert_eq!(super::memstring2bytes("100"), 100);
    }
}
