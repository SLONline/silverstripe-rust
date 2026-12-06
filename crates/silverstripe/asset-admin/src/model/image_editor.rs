//! `SilverStripe\AssetAdmin\Model\ImageEditor` – a basic edit (flip, 90 degree rotate, crop, resize) of an
//! Image that replaces the source's own bytes as a new draft version, optionally backing the pre-edit bytes
//! up to a new file in the same folder first. Rendered on the GD image of the Intervention backend.
//!
//! Extensions (`register_extension()`) get the onBefore/AfterCreateBackup and onBefore/AfterReplaceOriginal
//! hooks. ImageEditor.output_quality is `OUTPUT_QUALITY` (None: the backend's quality).

use assets::gd::GdImage;
use assets::image_manipulation::DEFAULT_QUALITY;
use assets::store::AssetStore;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::i18n::Translator;

/// The PHP class name of ImageEditor.
pub const IMAGE_EDITOR: &str = "SilverStripe\\AssetAdmin\\Model\\ImageEditor";

/// ImageEditor.max_source_megapixels
pub const MAX_SOURCE_MEGAPIXELS: i64 = 50;
/// ImageEditor.backup_original_by_default
pub const BACKUP_ORIGINAL_BY_DEFAULT: bool = true;

/// Extensible hooks of ImageEditor (`$this->extend(...)`)
pub trait ImageEditorExtension {
    /// onBeforeCreateBackup($backup, $source)
    fn on_before_create_backup(&self, _ds: &DataStore, _backup: &mut DataObject, _source: &DataObject) {}
    /// onAfterCreateBackup($backup, $source)
    fn on_after_create_backup(&self, _ds: &DataStore, _backup: &DataObject, _source: &DataObject) {}
    /// onBeforeReplaceOriginal($source, $transforms): the rendered bytes are on the record, not yet written
    fn on_before_replace_original(&self, _ds: &DataStore, _source: &mut DataObject) {}
    /// onAfterReplaceOriginal($source, $transforms)
    fn on_after_replace_original(&self, _ds: &DataStore, _source: &DataObject) {}
}

thread_local! {
    static EXTENSIONS: std::cell::RefCell<Vec<std::rc::Rc<dyn ImageEditorExtension>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// ImageEditor::add_extension()
pub fn register_extension(ext: std::rc::Rc<dyn ImageEditorExtension>) {
    EXTENSIONS.with(|e| e.borrow_mut().push(ext));
}

fn extend(mut f: impl FnMut(&dyn ImageEditorExtension)) {
    let list = EXTENSIONS.with(|e| e.borrow().clone());
    for ext in list {
        f(ext.as_ref());
    }
}

/// The exceptions of editImage()
#[derive(Debug)]
pub enum EditError {
    /// InvalidArgumentException: the transforms payload is malformed or out of range
    Invalid(String),
    /// RuntimeException: the source is too large or cannot be rendered
    Runtime(String),
    /// an ORM error of a write
    Orm(OrmError),
}

impl From<OrmError> for EditError {
    fn from(e: OrmError) -> Self {
        EditError::Orm(e)
    }
}

/// ImageEditorResult: the edited image and the name of the backup (None: no backup was written)
pub struct ImageEditorResult {
    /// The edited image.
    pub image: DataObject,
    /// The name of the backup file, if one was written.
    pub backup_filename: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct Crop {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug)]
enum Axis {
    Width,
    Height,
}

#[derive(Clone, Copy, Debug)]
struct Transforms {
    flip_horizontal: bool,
    flip_vertical: bool,
    rotate: i64,
    backup_original: bool,
    crop: Crop,
    resize: Option<(Axis, i64)>,
}

/// AssetAdmin.edit_image_lock_ttl (seconds)
pub const EDIT_IMAGE_LOCK_TTL: u64 = 30;

/// The `assetAdminImageEditor` cache of the edit locks: key → expiry
static LOCKS: std::sync::Mutex<Vec<(String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

/// `$cache->get($lockKey)` then `$cache->set($lockKey, true, ttl)`: false when the lock is held
pub fn acquire_lock(key: &str) -> bool {
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    locks.retain(|(_, until)| *until > now);
    if locks.iter().any(|(k, _)| k == key) {
        return false;
    }
    locks.push((key.to_string(), now + std::time::Duration::from_secs(EDIT_IMAGE_LOCK_TTL)));
    true
}

/// `$cache->delete($lockKey)`
pub fn release_lock(key: &str) {
    LOCKS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _)| k != key);
}

/// willBackupOriginal(): only an absent flag falls back to the config; a sent false is a real choice
pub fn will_backup_original(backup_original: Option<&PhpValue>) -> bool {
    match backup_original {
        None | Some(PhpValue::Null) => BACKUP_ORIGINAL_BY_DEFAULT,
        Some(v) => v.truthy(),
    }
}

/// `is_numeric($v)` of a decoded JSON value
fn numeric(v: &PhpValue) -> Option<f64> {
    match v {
        PhpValue::Bool(_) => None,
        _ if v.is_numeric() => Some(v.to_float()),
        _ => None,
    }
}

/// `(int) $v != $v` of a numeric value
fn is_whole(v: &PhpValue, f: f64) -> bool {
    v.to_int() as f64 == f
}

const INVALID_CROP: &str = "Crop must provide x, y, width and height ratios between 0 and 1";
const INVALID_RESIZE: &str = "Resize must provide exactly one of width or height";

/// normaliseTransforms(): the validated transforms (`flip`, `rotate`, `crop`, `resize`, `backupOriginal`)
fn normalise_transforms(t: &[(&str, Option<&PhpValue>)]) -> Result<Transforms, EditError> {
    let get = |k: &str| t.iter().find(|(n, _)| *n == k).and_then(|(_, v)| *v).filter(|v| !v.is_null());
    let invalid = |m: &str| EditError::Invalid(m.to_string());

    let rotate = match get("rotate") {
        None => 0,
        Some(v) => {
            let f = numeric(v).filter(|f| is_whole(v, *f)).ok_or_else(|| invalid("Rotation must be one of 0, 90, 180 or 270 degrees"))?;
            let r = f as i64;
            if ![0, 90, 180, 270].contains(&r) {
                return Err(invalid("Rotation must be one of 0, 90, 180 or 270 degrees"));
            }
            r
        }
    };

    let (flip_horizontal, flip_vertical) = match get("flip") {
        None => (false, false),
        Some(f) if f.is_array() => (f.get("horizontal").is_some_and(PhpValue::truthy), f.get("vertical").is_some_and(PhpValue::truthy)),
        Some(_) => return Err(invalid("Flip must provide horizontal and vertical flags")),
    };

    let crop = match get("crop") {
        None => Crop { x: 0.0, y: 0.0, width: 1.0, height: 1.0 },
        Some(c) if c.is_array() => {
            let part = |k: &str| c.get(k).filter(|v| !v.is_null()).and_then(numeric).ok_or_else(|| invalid(INVALID_CROP));
            Crop { x: part("x")?, y: part("y")?, width: part("width")?, height: part("height")? }
        }
        Some(_) => return Err(invalid(INVALID_CROP)),
    };
    // Epsilon absorbs float rounding on both bounds; calculateCropBox() clamps back inside
    let epsilon = 0.0001;
    if crop.x < -epsilon || crop.y < -epsilon || crop.width <= 0.0 || crop.height <= 0.0 || crop.x + crop.width > 1.0 + epsilon || crop.y + crop.height > 1.0 + epsilon {
        return Err(invalid(INVALID_CROP));
    }

    let backup_original = will_backup_original(get("backupOriginal"));

    // Absent means "no resize", which is distinct from asking for the crop output's own size
    let resize = match get("resize") {
        None => None,
        Some(r) => {
            if !r.is_array() {
                return Err(invalid(INVALID_RESIZE));
            }
            let width = r.get("width").filter(|v| !v.is_null());
            let height = r.get("height").filter(|v| !v.is_null());
            let (axis, value) = match (width, height) {
                (Some(w), None) => (Axis::Width, w),
                (None, Some(h)) => (Axis::Height, h),
                _ => return Err(invalid(INVALID_RESIZE)),
            };
            let f = numeric(value).filter(|f| is_whole(value, *f) && value.to_int() >= 1).ok_or_else(|| invalid("Resize must be a whole number of pixels of at least 1"))?;
            Some((axis, f as i64))
        }
    };

    Ok(Transforms { flip_horizontal, flip_vertical, rotate, backup_original, crop, resize })
}

/// PHP round() (half away from zero)
fn php_round(f: f64) -> i64 {
    f.round() as i64
}

/// calculateCropBox(): [left, top, width, height] of the crop ratios on the working dimensions
fn calculate_crop_box(source_width: i64, source_height: i64, t: &Transforms) -> (i64, i64, i64, i64) {
    // Flip never changes the dimensions; a quarter-turn swaps them
    let quarter_turn = t.rotate == 90 || t.rotate == 270;
    let (ww, wh) = if quarter_turn { (source_height, source_width) } else { (source_width, source_height) };
    let c = t.crop;
    let mut left = php_round(c.x * ww as f64);
    let mut top = php_round(c.y * wh as f64);
    let mut width = php_round(c.width * ww as f64);
    let mut height = php_round(c.height * wh as f64);
    left = left.min(ww - 1).max(0);
    top = top.min(wh - 1).max(0);
    width = width.min(ww - left).max(1);
    height = height.min(wh - top).max(1);
    (left, top, width, height)
}

/// calculateResizeSize(): the output size of the one typed dimension, locked to the crop output's ratio
fn calculate_resize_size(crop_width: i64, crop_height: i64, axis: Axis, value: i64) -> (i64, i64) {
    let ratio = crop_width as f64 / crop_height as f64;
    match axis {
        Axis::Width => (value, php_round(value as f64 / ratio).max(1)),
        Axis::Height => (php_round(value as f64 * ratio).max(1), value),
    }
}

/// The (Filename, Hash) of an image record and the path of its stored file
fn source_path(ds: &DataStore, obj: &DataObject) -> Option<std::path::PathBuf> {
    let store = AssetStore::new(&ds.base_path);
    let (file_id, visibility, _) = store.locate(&obj.get_str("FileFilename"), &obj.get_str("FileHash"), "")?;
    Some(store.path(visibility, &file_id))
}

/// ImageEditor.output_quality: quality (1-100) to encode an edited image at; None is the backend's own
pub const OUTPUT_QUALITY: Option<i64> = None;

/// getOutputQuality(): the editor's own config where one is set, otherwise the image backend's; out-of-range
/// values are refused (InvalidArgumentException)
pub fn get_output_quality(config: Option<i64>) -> Result<i64, String> {
    match config {
        None => Ok(DEFAULT_QUALITY),
        Some(q) if !(1..=100).contains(&q) => Err("ImageEditor.output_quality must be between 1 and 100".into()),
        Some(q) => Ok(q),
    }
}

/// renderImage(): flip → rotate → crop → resize, encoded by the extension at the output quality
fn render_image(path: &std::path::Path, extension: &str, t: &Transforms) -> Option<Vec<u8>> {
    use image::imageops;
    let source = GdImage::open(path)?;
    let (sw, sh) = (source.width(), source.height());
    let mut img = source.img;
    if t.flip_horizontal {
        imageops::flip_horizontal_in_place(&mut img);
    }
    if t.flip_vertical {
        imageops::flip_vertical_in_place(&mut img);
    }
    // the contract is clockwise
    img = match t.rotate {
        90 => imageops::rotate90(&img),
        180 => imageops::rotate180(&img),
        270 => imageops::rotate270(&img),
        _ => img,
    };
    let (left, top, width, height) = calculate_crop_box(sw, sh, t);
    let img = imageops::crop_imm(&img, left as u32, top as u32, width as u32, height as u32).to_image();
    let mut out = GdImage { img };
    // Resize last so it only changes the size, never re-frames the box the author drew
    if let Some((axis, value)) = t.resize {
        let (w, h) = calculate_resize_size(width, height, axis, value);
        out = out.resize(w, h);
    }
    out.encode(extension, get_output_quality(OUTPUT_QUALITY).ok()?)
}

/// DBFile::setFromString($bytes, $filename): stores the bytes (CONFLICT_OVERWRITE, protected unless the same
/// file is already stored) and points the record's File field at them
fn set_from_string(ds: &DataStore, obj: &mut DataObject, bytes: &[u8], filename: &str) -> Result<(), EditError> {
    if let Some(e) = assets::file::validate_filename(filename) {
        return Err(EditError::Runtime(e));
    }
    let (stored, hash) = AssetStore::new(&ds.base_path).set_from_bytes(bytes, filename, false, false).ok_or_else(|| EditError::Runtime("The image could not be rendered".into()))?;
    obj.set(ds, "FileFilename", PhpValue::Str(stored));
    obj.set(ds, "FileHash", PhpValue::Str(hash));
    obj.set(ds, "FileVariant", PhpValue::Null);
    Ok(())
}

/// DataObject::duplicate(false) of a freshly loaded record: its fields without Created, ID 0 and (Versioned)
/// Version 0
fn duplicate(ds: &DataStore, source: &DataObject) -> DataObject {
    let mut clone = DataObject::create(ds, source.class());
    for (k, v) in source.record().iter() {
        if matches!(k.as_str(), "ID" | "Created" | "Version" | "ClassName" | "RecordClassName") {
            continue;
        }
        clone.set(ds, k, v.clone());
    }
    clone.set(ds, "Version", PhpValue::Int(0));
    clone
}

/// createBackup(): a new draft file in the same folder with the pre-edit bytes; its (de-duplicated) name
fn create_backup(ds: &DataStore, source: &DataObject, bytes: &[u8]) -> Result<String, EditError> {
    let filename = source.get_str("FileFilename");
    let fresh = DataObject::get_by_id(ds, source.class(), source.id())?.ok_or_else(|| EditError::Runtime("The image could not be rendered".into()))?;
    let mut backup = duplicate(ds, &fresh);
    set_from_string(ds, &mut backup, bytes, &filename)?;
    // Empty so File::onBeforeWrite() re-derives the title from the de-duplicated name
    backup.set(ds, "Title", PhpValue::str(""));
    extend(|e| e.on_before_create_backup(ds, &mut backup, source));
    backup.write(ds)?;
    extend(|e| e.on_after_create_backup(ds, &backup, source));
    Ok(backup.get_str("Name"))
}

/// The arguments of editImage(): `flip`, `rotate`, `crop`, `resize` and `backupOriginal` as posted
pub struct EditArgs<'a> {
    /// `flip`.
    pub flip: Option<&'a PhpValue>,
    /// `rotate`.
    pub rotate: Option<&'a PhpValue>,
    /// `crop`.
    pub crop: Option<&'a PhpValue>,
    /// `resize`.
    pub resize: Option<&'a PhpValue>,
    /// `backupOriginal`.
    pub backup_original: Option<&'a PhpValue>,
}

/// editImage($source, $transforms)
pub fn edit_image(ds: &DataStore, mut source: DataObject, size: (i64, i64), args: &EditArgs, t: &Translator) -> Result<ImageEditorResult, EditError> {
    let transforms = normalise_transforms(&[
        ("flip", args.flip),
        ("rotate", args.rotate),
        ("crop", args.crop),
        ("resize", args.resize),
        ("backupOriginal", args.backup_original),
    ])?;
    // guardSourceSize(): over-large sources are refused from the stored dimensions, before any decode
    let (width, height) = size;
    if MAX_SOURCE_MEGAPIXELS > 0 && width * height > MAX_SOURCE_MEGAPIXELS * 1_000_000 {
        return Err(EditError::Runtime(t.t(
            &format!("{IMAGE_EDITOR}.SOURCE_TOO_LARGE"),
            "Exceeds {limit} megapixel (width x height) limit",
            &[("limit", MAX_SOURCE_MEGAPIXELS.to_string())],
        )));
    }
    // guardResizeSize(): a resize larger than the crop output
    if let Some((axis, value)) = transforms.resize {
        let (_, _, cw, ch) = calculate_crop_box(width, height, &transforms);
        let ceiling = match axis {
            Axis::Width => cw,
            Axis::Height => ch,
        };
        if value > ceiling {
            return Err(EditError::Invalid(t.t(
                &format!("{IMAGE_EDITOR}.RESIZE_TOO_LARGE"),
                "Cannot be larger than the cropped image ({width} x {height})",
                &[("width", cw.to_string()), ("height", ch.to_string())],
            )));
        }
    }
    let rendering_failed = || EditError::Runtime("The image could not be rendered".into());
    let path = source_path(ds, &source).ok_or_else(rendering_failed)?;
    let filename = source.get_str("FileFilename");
    let extension = assets::file::get_file_extension(&filename).to_string();
    let bytes = render_image(&path, &extension, &transforms).filter(|b| !b.is_empty()).ok_or_else(rendering_failed)?;
    // The backup must be taken before the replacement overwrites the bytes it copies
    let backup_filename = if transforms.backup_original {
        let original = std::fs::read(&path).map_err(|_| rendering_failed())?;
        Some(create_backup(ds, &source, &original)?)
    } else {
        None
    };
    // replaceOriginal(): the rendered bytes over the source's own asset, keeping its ID, folder and filename
    set_from_string(ds, &mut source, &bytes, &filename)?;
    extend(|e| e.on_before_replace_original(ds, &mut source));
    source.write(ds)?;
    extend(|e| e.on_after_replace_original(ds, &source));
    Ok(ImageEditorResult { image: source, backup_filename })
}

#[cfg(test)]
mod tests {
    #[test]
    fn output_quality() {
        assert_eq!(super::get_output_quality(None), Ok(75));
        assert_eq!(super::get_output_quality(Some(90)), Ok(90));
        assert!(super::get_output_quality(Some(0)).is_err());
        assert!(super::get_output_quality(Some(101)).is_err());
    }

    use super::*;

    fn tr(rotate: i64, crop: (f64, f64, f64, f64)) -> Transforms {
        Transforms {
            flip_horizontal: false,
            flip_vertical: false,
            rotate,
            backup_original: false,
            crop: Crop { x: crop.0, y: crop.1, width: crop.2, height: crop.3 },
            resize: None,
        }
    }

    #[test]
    fn crop_box_swaps_on_quarter_turn() {
        assert_eq!(calculate_crop_box(400, 300, &tr(0, (0.0, 0.0, 1.0, 1.0))), (0, 0, 400, 300));
        assert_eq!(calculate_crop_box(400, 300, &tr(90, (0.0, 0.0, 1.0, 1.0))), (0, 0, 300, 400));
        assert_eq!(calculate_crop_box(400, 300, &tr(0, (0.25, 0.5, 0.5, 0.5))), (100, 150, 200, 150));
        assert_eq!(calculate_crop_box(400, 300, &tr(0, (0.99999, 0.0, 0.1, 1.0))), (399, 0, 1, 300));
    }

    #[test]
    fn lock_is_exclusive() {
        assert!(acquire_lock("edit-1-99"));
        assert!(!acquire_lock("edit-1-99"));
        release_lock("edit-1-99");
        assert!(acquire_lock("edit-1-99"));
        release_lock("edit-1-99");
    }

    #[test]
    fn resize_keeps_ratio() {
        assert_eq!(calculate_resize_size(400, 300, Axis::Width, 200), (200, 150));
        assert_eq!(calculate_resize_size(400, 300, Axis::Height, 1), (1, 1));
        assert_eq!(calculate_resize_size(3, 2, Axis::Width, 1), (1, 1));
    }

    #[test]
    fn normalise_rejects_bad_payloads() {
        let s = |j: &str| PhpValue::json_decode(j).unwrap();
        let rot = s("45");
        assert!(matches!(normalise_transforms(&[("rotate", Some(&rot))]), Err(EditError::Invalid(_))));
        let rot = s("\"90\"");
        assert_eq!(normalise_transforms(&[("rotate", Some(&rot))]).unwrap().rotate, 90);
        let rot = s("true");
        assert!(normalise_transforms(&[("rotate", Some(&rot))]).is_err());
        let crop = s(r#"{"x":0.5,"y":0,"width":0.6,"height":1}"#);
        assert!(normalise_transforms(&[("crop", Some(&crop))]).is_err());
        let resize = s(r#"{"width":10,"height":10}"#);
        assert!(normalise_transforms(&[("resize", Some(&resize))]).is_err());
        let resize = s(r#"{"width":0}"#);
        assert!(normalise_transforms(&[("resize", Some(&resize))]).is_err());
        let resize = s(r#"{"height":"12"}"#);
        assert!(matches!(normalise_transforms(&[("resize", Some(&resize))]).unwrap().resize, Some((Axis::Height, 12))));
    }
}
