//! `SilverStripe\Assets\ImageManipulation` – File / Image (DataObject) and DBFile variants in templates: ImageManipulation (Fill, Pad, Fit,
//! ScaleWidth, …), AttributesHTML, getURL() with session grants, getTag()/forTemplate().

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use image::Rgba;

use crate::gd::{GdImage, Rect};
use crate::image::{variant_name_args, VArg};
use crate::store::AssetStore;
use crate::File;
use framework::control::absolute_url;
use framework::orm::DataStore;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value, ViewData};

/// Request state a file needs (data store for canView() and the asset store root)
pub trait FileEnv {
    /// The data store of the request.
    fn store(&self) -> &DataStore;
}

/// `InterventionBackend` default quality (AbstractEncoder::DEFAULT_QUALITY)
pub const DEFAULT_QUALITY: i64 = 75;

/// DBFile::$supported_images by extension
fn is_image_ext(filename: &str) -> bool {
    let ext = filename.rsplit('/').next().and_then(|b| b.rsplit_once('.')).map(|e| e.1.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "jpe" | "gif" | "png" | "tif" | "tiff" | "bmp" | "webp" | "avif" | "ico")
}

/// A File record or one of its DBFile variants as a template object
#[derive(Clone)]
pub struct FileData {
    env: Rc<dyn FileEnv>,
    /// the File (or Image) record the chain started from
    pub record: Rc<File>,
    /// true for the record itself (File::getURL() grants when canView), false for a DBFile variant
    is_record: bool,
    /// The file name of the file or variant.
    pub filename: String,
    /// The file hash.
    pub hash: String,
    /// The variant name (empty for the original).
    pub variant: String,
    /// ImageManipulation::$attributes
    attributes: Vec<(String, String)>,
    /// quality of the backend when the variant was generated in this request
    quality: Option<i64>,
    allow_generation: bool,
    /// Image_Backend::getAllowsAnimationInManipulations() (decodeAnimation, true by default)
    allow_animation: bool,
    /// DBFile::setOriginal() – the object this variant was made from
    failover: Option<Rc<FileData>>,
    dims: OnceCell<(i64, i64)>,
    exists: OnceCell<bool>,
}

/// Result of a manipulation callback
enum Manip {
    /// `return $this` – the variant is a copy of the source file
    Same,
    /// a modified backend
    Image(GdImage, i64),
    /// no image generated
    Fail,
}

impl FileData {
    /// The record itself as a template object.
    pub fn new(record: File, env: Rc<dyn FileEnv>) -> FileData {
        FileData {
            env,
            filename: record.filename.clone().unwrap_or_default(),
            hash: record.hash.clone().unwrap_or_default(),
            variant: String::new(),
            record: Rc::new(record),
            is_record: true,
            attributes: vec![],
            quality: None,
            allow_generation: true,
            allow_animation: true,
            failover: None,
            dims: OnceCell::new(),
            exists: OnceCell::new(),
        }
    }

    /// The record as a template value.
    pub fn value(record: File, env: Rc<dyn FileEnv>) -> Value {
        Value::Obj(Rc::new(Self::new(record, env)))
    }

    fn db(&self) -> &DataStore {
        self.env.store()
    }

    fn assets(&self) -> AssetStore {
        AssetStore::new(&self.db().base_path)
    }

    /// getIsImage(): Image records, or a DBFile with an image mime type
    pub fn is_image(&self) -> bool {
        if self.is_record {
            self.record.is_image()
        } else {
            is_image_ext(&self.filename)
        }
    }

    /// DBFile::exists() (File::exists() also needs a record ID)
    pub fn file_exists(&self) -> bool {
        *self.exists.get_or_init(|| {
            !self.filename.is_empty() && (!self.is_record || self.record.id > 0) && self.assets().exists(&self.filename, &self.hash, &self.variant)
        })
    }

    /// getAbsoluteSize(): the size of the file in bytes (None: no file)
    pub fn absolute_size(&self) -> Option<u64> {
        std::fs::metadata(self.path()?).ok().filter(|m| m.is_file()).map(|m| m.len())
    }

    /// getVisibility(): where the file is stored
    pub fn visibility(&self) -> Option<crate::store::Visibility> {
        self.assets().locate(&self.filename, &self.hash, &self.variant).map(|l| l.1)
    }

    /// getString() and getMimeType() of the file
    pub fn contents(&self) -> Option<(Vec<u8>, String)> {
        let path = self.path()?;
        let data = std::fs::read(&path).ok()?;
        Some((data, crate::store::mime_type(&path)))
    }

    /// FitMax($width, $height)
    pub fn fit_max(&self, w: i64, h: i64) -> Option<FileData> {
        self.fit_impl("FitMax", w, h, true)
    }

    fn path(&self) -> Option<std::path::PathBuf> {
        let a = self.assets();
        let (id, v, _) = a.locate(&self.filename, &self.hash, &self.variant)?;
        Some(a.path(v, &id))
    }

    /// getWidth()/getHeight() of the image backend (0 when there is none)
    pub fn dimensions(&self) -> (i64, i64) {
        *self.dims.get_or_init(|| {
            if !self.is_image() || self.hash.is_empty() {
                return (0, 0);
            }
            self.path().and_then(|p| crate::gd::dimensions(&p)).unwrap_or((0, 0))
        })
    }

    /// File::getURL() / DBFile::getURL($grant = false)
    pub fn url(&self) -> Option<String> {
        if !self.file_exists() {
            return if self.is_record { None } else { Some(String::new()) };
        }
        let grant = self.is_record && self.record.can_view(self.db());
        Some(self.assets().get_as_url(&self.filename, &self.hash, &self.variant, grant))
    }

    /// DBFile::getTitle() (failover Title, else the basename) / File Title
    pub fn title(&self) -> String {
        if self.is_record {
            return self.record.title.clone().unwrap_or_default();
        }
        if let Some(t) = self.failover.as_ref().map(|f| f.title()).filter(|t| !t.is_empty()) {
            return t;
        }
        self.basename()
    }

    /// DBFile::getBasename()
    fn basename(&self) -> String {
        if !self.file_exists() {
            return String::new();
        }
        let url = self.assets().get_as_url(&self.filename, &self.hash, &self.variant, false);
        url.rsplit('/').next().unwrap_or("").to_string()
    }

    /// ImageManipulation::IsLazyLoaded() (Image.lazy_loading_enabled = true)
    pub fn is_lazy_loaded(&self) -> bool {
        if !self.is_image() {
            return false;
        }
        match self.attributes.iter().find(|(k, _)| k == "loading") {
            None => true,
            Some((_, v)) => v.is_empty() || v == "0" || v == "lazy",
        }
    }

    /// ImageManipulation::setAttribute()
    pub fn with_attribute(&self, k: &str, v: &str) -> FileData {
        let mut f = self.clone();
        f.set_attribute(k, v);
        f
    }

    /// setAttribute()
    pub fn set_attribute(&mut self, k: &str, v: &str) {
        match self.attributes.iter_mut().find(|(a, _)| a == k) {
            Some(a) => a.1 = v.to_string(),
            None => self.attributes.push((k.to_string(), v.to_string())),
        }
    }

    /// ImageManipulation::getAttributes()
    pub fn get_attributes(&self) -> Vec<(String, Option<String>)> {
        let mut out: Vec<(String, Option<String>)> = vec![];
        if self.is_image() {
            let (w, h) = self.dimensions();
            out.push(("width".into(), (w != 0).then(|| w.to_string())));
            out.push(("height".into(), (h != 0).then(|| h.to_string())));
            out.push(("alt".into(), Some(self.title())));
            out.push(("src".into(), self.url()));
            if self.is_lazy_loaded() {
                out.push(("loading".into(), Some("lazy".into())));
            }
        }
        for (k, v) in &self.attributes {
            match out.iter_mut().find(|(a, _)| a == k) {
                Some(a) => a.1 = Some(v.clone()),
                None => out.push((k.clone(), Some(v.clone()))),
            }
        }
        let php_empty = |v: &Option<String>| v.as_deref().is_none_or(|s| s.is_empty() || s == "0");
        let get = |n: &str| out.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or(None);
        if let Some(loading) = out.iter().find(|(k, _)| k == "loading").and_then(|(_, v)| v.clone()) {
            if loading == "eager" || php_empty(&get("width")) || php_empty(&get("height")) {
                out.retain(|(k, _)| k != "loading");
            }
        }
        out
    }

    /// AttributesHTML::getAttributesHTML(...$exclude)
    pub fn attributes_html(&self, exclude: &[String]) -> String {
        self.get_attributes()
            .into_iter()
            .filter(|(k, _)| !exclude.contains(k))
            .filter_map(|(k, v)| {
                let v = v.unwrap_or_default();
                (k == "alt" || !v.is_empty()).then(|| format!("{}=\"{}\"", raw2xml(&k), raw2xml(&v)))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// File::getTag() / DBFile::getTag(): DBFile_image or DBFile_download
    pub fn tag(&self, r: &Renderer) -> String {
        if self.url().is_none_or(|u| u.is_empty()) {
            return String::new();
        }
        let name = if self.is_image() { "DBFile_image" } else { "DBFile_download" };
        match r.engine.find_template(&[name], None) {
            Some(t) => r.render_template(&t, Value::Obj(Rc::new(self.clone())), HashMap::new()),
            None => String::new(),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Manipulations
    // -----------------------------------------------------------------------------------------

    /// ImageManipulation::manipulateImage() / manipulate()
    fn manipulate_image(&self, variant: String, quality_override: Option<i64>, cb: impl Fn(&FileData, &GdImage) -> Manip) -> Option<FileData> {
        if !self.file_exists() {
            return None;
        }
        let variant = if self.variant.is_empty() { variant } else { format!("{}_{variant}", self.variant) };
        if self.filename.is_empty() || self.hash.is_empty() {
            return None;
        }
        let assets = self.assets();
        let mut quality = None;
        if !assets.exists(&self.filename, &self.hash, &variant) {
            if !self.allow_generation {
                return None;
            }
            // getImageBackend(): images only; the resource must load
            if !self.is_image() {
                return None;
            }
            let src = self.path()?;
            let q = quality_override.or(self.quality).unwrap_or(DEFAULT_QUALITY);
            // an animated GIF: the manipulation of every frame
            let to_gif = crate::file_id::swap_extension(&self.filename, &variant, 1).to_ascii_lowercase().ends_with(".gif");
            let animation = if self.allow_animation && to_gif { crate::gd::open_animation(&src) } else { None };
            let data = if let Some(mut anim) = animation {
                let mut same = true;
                for (frame, _) in anim.frames.iter_mut() {
                    match cb(self, frame) {
                        Manip::Fail => return None,
                        Manip::Same => {}
                        Manip::Image(img, _) => {
                            same = false;
                            *frame = img;
                        }
                    }
                }
                if same {
                    std::fs::read(&src).ok()?
                } else {
                    crate::gd::encode_animation(&anim)?
                }
            } else {
            let backend = GdImage::open(&src)?;
            match cb(self, &backend) {
                Manip::Fail => return None,
                Manip::Same => std::fs::read(&src).ok()?,
                Manip::Image(img, q2) => {
                    // the format of the variant's file (an ExtRewrite variant changes it)
                    let target = crate::file_id::swap_extension(&self.filename, &variant, 1);
                    let ext = target.rsplit_once('.').map(|e| e.1).unwrap_or("");
                    img.encode(ext, q2.max(1)).or_else(|| if q2 == q { None } else { img.encode(ext, q) })?
                }
            }
            };
            assets.write_variant(&self.filename, &self.hash, &variant, &data)?;
            quality = Some(quality_override.or(self.quality).unwrap_or(DEFAULT_QUALITY));
        }
        Some(FileData {
            env: self.env.clone(),
            record: self.record.clone(),
            is_record: false,
            filename: self.filename.clone(),
            hash: self.hash.clone(),
            variant,
            attributes: self.attributes.clone(),
            quality,
            allow_generation: true,
            allow_animation: self.allow_animation,
            failover: Some(Rc::new(self.clone())),
            dims: OnceCell::new(),
            exists: OnceCell::new(),
        })
    }

    /// getExtension(): the extension of the original filename
    pub fn get_extension(&self) -> String {
        crate::file_name_filter::pathinfo(&self.filename).1.unwrap_or("").to_string()
    }

    /// ImageManipulation::manipulateExtension(): the file re-encoded as a `new_extension` file (variant
    /// `ExtRewrite` with the original and new extension), with the backend quality or `quality`
    pub fn manipulate_extension(&self, new_extension: &str, quality: Option<i64>) -> Option<FileData> {
        let orig = self.get_extension();
        let v = variant_name_args("ExtRewrite", &[VArg::Str(orig), VArg::Str(new_extension.to_string())]);
        let q = quality.unwrap_or_else(|| self.q());
        self.manipulate_image(v, quality, move |_, b| Manip::Image(b.clone(), q))
    }

    /// Convert($toExtension): FileConverterManager::convert(); null (and the error logged) when it fails
    pub fn convert(&self, to_extension: &str) -> Option<FileData> {
        if !self.file_exists() {
            return None;
        }
        match crate::conversion::FileConverterManager::convert(self, to_extension, &[]) {
            Ok(f) => Some(f),
            Err(e) => {
                eprintln!("[Error] {e}");
                None
            }
        }
    }

    /// setAllowsAnimationInManipulations(): with false, manipulations take the first frame only
    pub fn with_animation(&self, allow: bool) -> FileData {
        let mut f = self.clone();
        f.allow_animation = allow;
        f
    }

    /// getIsAnimated(): an animated GIF, while manipulations decode animation
    pub fn is_animated(&self) -> bool {
        self.allow_animation && self.is_image() && self.path().and_then(|p| crate::gd::open_animation(&p)).is_some()
    }

    /// RemoveAnimation($position): the frame at the position (an index, or a percentage like "50%"); the image
    /// itself when it is not animated
    pub fn remove_animation(&self, position: &str) -> Option<FileData> {
        if !self.is_animated() {
            return Some(self.clone());
        }
        let arg = position.trim().parse::<i64>().map(VArg::Int).unwrap_or_else(|_| VArg::Str(position.to_string()));
        let v = variant_name_args("RemoveAnimation", &[arg]);
        let src = self.path()?;
        let anim = crate::gd::open_animation(&src)?;
        let count = anim.frames.len() as i64;
        // RemoveAnimationModifier::normalizePosition(): the index, or a percentage of the frame count
        let index = match position.strip_suffix('%') {
            Some(p) if !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()) => {
                let pos = (count as f64 / 100.0 * p.parse::<f64>().unwrap_or(0.0)).round() as i64;
                if pos == count { pos - 1 } else { pos }
            }
            _ => position.trim().parse::<f64>().ok()?.trunc() as i64,
        };
        if index < 0 || index >= count {
            return None;
        }
        let frame = anim.frames[index as usize].0.clone();
        self.with_animation(false).manipulate_image(v, None, move |s, _| Manip::Image(frame.clone(), s.q())).map(|f| f.with_animation(self.allow_animation))
    }

    fn q(&self) -> i64 {
        self.quality.unwrap_or(DEFAULT_QUALITY)
    }

    /// Fill($width, $height)
    pub fn fill(&self, w: i64, h: i64) -> Option<FileData> {
        let v = variant_name_args("Fill", &[w.into(), h.into()]);
        self.manipulate_image(v, None, |s, b| {
            if b.width() == w && b.height() == h {
                return Manip::Same;
            }
            Manip::Image(b.cover(w, h), s.q())
        })
    }

    /// FillMax($width, $height)
    pub fn fill_max(&self, w: i64, h: i64) -> Option<FileData> {
        let v = variant_name_args("FillMax", &[w.into(), h.into()]);
        self.manipulate_image(v, None, |s, b| {
            let (cw, ch) = (b.width(), b.height());
            if cw == 0 || ch == 0 {
                return Manip::Fail;
            }
            if cw == w && ch == h {
                return Manip::Same;
            }
            let image_ratio = cw as f64 / ch as f64;
            let crop_ratio = w as f64 / h as f64;
            let (tw, th) = if crop_ratio < image_ratio && ch < h {
                ((ch as f64 * crop_ratio).round() as i64, ch)
            } else if cw < w {
                (cw, (cw as f64 / crop_ratio).round() as i64)
            } else {
                (w, h)
            };
            Manip::Image(b.cover(tw, th), s.q())
        })
    }

    /// Pad($width, $height, $backgroundColor = 'FFFFFF', $transparencyPercent = 0)
    pub fn pad(&self, w: i64, h: i64, bg: VArg, transparency: i64) -> Option<FileData> {
        let v = variant_name_args("Pad", &[w.into(), h.into(), bg.clone(), transparency.into()]);
        let colour = match &bg {
            VArg::Str(s) => s.clone(),
            VArg::Int(i) => i.to_string(),
        };
        self.manipulate_image(v, None, |s, b| {
            if b.width() == w && b.height() == h {
                return Manip::Same;
            }
            if !(0..=100).contains(&transparency) {
                return Manip::Fail;
            }
            let Some(mut c) = parse_colour(&colour) else { return Manip::Fail };
            if c[3] != 0 && transparency != 0 {
                c[3] = (255.0 * (1.0 - transparency as f64 * 0.01)).round() as u8;
            }
            Manip::Image(b.contain(w, h, c), s.q())
        })
    }

    /// ResizedImage($width, $height)
    pub fn resized_image(&self, w: i64, h: i64) -> Option<FileData> {
        let v = variant_name_args("ResizedImage", &[w.into(), h.into()]);
        self.manipulate_image(v, None, |s, b| {
            if b.width() == w && b.height() == h {
                return Manip::Same;
            }
            Manip::Image(b.resize(w, h), s.q())
        })
    }

    /// Fit / FitMax: resizeRatio() = scaleDown()
    fn fit_impl(&self, name: &str, w: i64, h: i64, max: bool) -> Option<FileData> {
        let v = variant_name_args(name, &[w.into(), h.into()]);
        self.manipulate_image(v, None, |s, b| {
            let (cw, ch) = (b.width(), b.height());
            if cw == 0 || ch == 0 {
                return Manip::Fail;
            }
            if max && cw <= w && ch <= h {
                return Manip::Same;
            }
            let wr = w as f64 / cw as f64;
            let hr = h as f64 / ch as f64;
            if (wr < hr && cw == w) || (wr >= hr && ch == h) {
                return Manip::Same;
            }
            let t = b.size().scale_down(Some(w), Some(h));
            Manip::Image(b.resize(t.w, t.h), s.q())
        })
    }

    /// ScaleWidth / ScaleMaxWidth / ScaleHeight / ScaleMaxHeight
    fn scale_impl(&self, name: &str, n: i64, by_width: bool, max: bool) -> Option<FileData> {
        let v = variant_name_args(name, &[n.into()]);
        self.manipulate_image(v, None, |s, b| {
            let cur = if by_width { b.width() } else { b.height() };
            if (max && cur <= n) || (!max && cur == n) {
                return Manip::Same;
            }
            let t: Rect = if by_width { b.size().scale(Some(n), None) } else { b.size().scale(None, Some(n)) };
            Manip::Image(b.resize(t.w, t.h), s.q())
        })
    }

    /// CropWidth / CropHeight (arguments are not cast)
    fn crop_impl(&self, name: &str, arg: VArg, by_width: bool) -> Option<FileData> {
        let n = match &arg {
            VArg::Int(i) => *i as f64,
            VArg::Str(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        };
        let v = variant_name_args(name, &[arg.clone()]);
        self.manipulate_image(v, None, |s, b| {
            let cur = if by_width { b.width() } else { b.height() };
            if cur as f64 <= n {
                return Manip::Same;
            }
            let n = n as i64;
            if n < 1 {
                return Manip::Fail;
            }
            let img = if by_width { b.cover(n, b.height()) } else { b.cover(b.width(), n) };
            Manip::Image(img, s.q())
        })
    }

    /// Quality($quality)
    pub fn quality(&self, q: i64) -> Option<FileData> {
        let v = variant_name_args("Quality", &[q.into()]);
        self.manipulate_image(v, Some(q), |_, b| Manip::Image(b.clone(), q))
    }

    /// Resampled()
    pub fn resampled(&self) -> Option<FileData> {
        if !self.variant.is_empty() {
            return Some(self.clone());
        }
        self.manipulate_image("Resampled".into(), None, |s, b| Manip::Image(b.clone(), s.q())).or_else(|| Some(self.clone()))
    }

    /// ImageManipulation::LazyLoad()
    fn lazy_load(&self, v: &Value, r: &Renderer) -> FileData {
        if !self.is_image() {
            return self.clone();
        }
        let s = match v {
            Value::Bool(true) => "true".to_string(),
            Value::Bool(false) => "false".to_string(),
            Value::Int(i) => i.to_string(),
            v => v.raw(r).to_lowercase(),
        };
        match s.as_str() {
            "false" | "0" => self.with_attribute("loading", "eager"),
            "true" | "1" => self.with_attribute("loading", "lazy"),
            _ => self.clone(),
        }
    }

    fn opt(v: Option<FileData>) -> Value {
        match v {
            Some(f) => Value::Obj(Rc::new(f)),
            None => Value::Null,
        }
    }
}

/// ImageManipulation::castDimension(): numeric, intval, positive
fn dim(args: &[Value], i: usize, r: &Renderer) -> Option<i64> {
    let v = args.get(i)?;
    let n = match v {
        Value::Int(i) => *i,
        Value::Bool(_) | Value::Null => return None,
        v => {
            let s = v.raw(r);
            let f: f64 = s.trim().parse().ok()?;
            f as i64
        }
    };
    (n >= 1).then_some(n)
}

/// A template argument as json_encode() sees it
fn varg(v: &Value, r: &Renderer) -> VArg {
    match v {
        Value::Int(i) => VArg::Int(*i),
        v => VArg::Str(v.raw(r)),
    }
}

/// Intervention Color::create() for hex strings
fn parse_colour(s: &str) -> Option<Rgba<u8>> {
    let h = s.trim().trim_start_matches('#');
    let hex = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok().map(|v| if n == 1 { v * 17 } else { v });
    match h.len() {
        3 => Some(Rgba([hex(0, 1)?, hex(1, 1)?, hex(2, 1)?, 255])),
        4 => Some(Rgba([hex(0, 1)?, hex(1, 1)?, hex(2, 1)?, hex(3, 1)?])),
        6 => Some(Rgba([hex(0, 2)?, hex(2, 2)?, hex(4, 2)?, 255])),
        8 => Some(Rgba([hex(0, 2)?, hex(2, 2)?, hex(4, 2)?, hex(6, 2)?])),
        _ => None,
    }
}

/// AssetAdminFile.insert_width / insert_height
pub const INSERT_WIDTH: i64 = 600;
/// AssetAdminFile.insert_height
pub const INSERT_HEIGHT: i64 = 400;

/// AssetAdminFile::getInsertDimensions(): the size an image is inserted at, within insert_width x insert_height
pub fn insert_dimensions(width: i64, height: i64) -> Option<(i64, i64)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (max_w, max_h) = (INSERT_WIDTH, INSERT_HEIGHT);
    // Within bounds
    if width < max_w && height < max_h {
        return Some((width, height));
    }
    // Check if sizing by height or width
    if width * max_h < height * max_w {
        Some((((width * max_h) as f64 / height as f64 + 0.5) as i64, max_h))
    } else {
        Some((max_w, ((height * max_w) as f64 / width as f64 + 0.5) as i64))
    }
}

impl ViewData for FileData {
    /// a template step on the record: its database fields only as they are spelled, unless the class has them as
    /// methods (a DBFile variant has getters for its fields)
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if self.is_record && !framework::orm::template_field_methods::template_finds_field(&self.record.class_name, name, orig) {
            return None;
        }
        self.lookup(name, args, r)
    }

    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let (w, h) = (|| dim(args, 0, r), || dim(args, 1, r));
        Some(match name {
            "url" | "link" | "geturl" | "sourceurl" | "getsourceurl" => match self.url() {
                Some(u) => Value::text(u),
                None => Value::Null,
            },
            "absoluteurl" | "absolutelink" | "getabsoluteurl" => match self.url().filter(|u| !u.is_empty()) {
                Some(u) => Value::text(absolute_url(&r.req.absolute_base_url(), &u)),
                None if self.is_record => Value::Null,
                None => Value::text(""),
            },
            "width" | "getwidth" => Value::Int(self.dimensions().0),
            "height" | "getheight" => Value::Int(self.dimensions().1),
            "orientation" | "getorientation" => {
                let (w, h) = self.dimensions();
                Value::Int(if w > h { 2 } else if h > w { 1 } else { 0 })
            }
            "title" | "gettitle" => Value::text(self.title()),
            "filename" | "getfilename" => Value::text(self.filename.as_str()),
            "hash" | "gethash" => Value::text(self.hash.as_str()),
            "variant" | "getvariant" => Value::text(self.variant.as_str()),
            "isimage" | "getisimage" => Value::Bool(self.is_image()),
            "exists" => Value::Bool(self.file_exists()),
            "extension" | "getextension" if self.is_record => Value::text(self.record.extension()),
            "extension" | "getextension" => Value::text(if self.file_exists() {
                self.filename.rsplit('/').next().and_then(|b| b.rsplit_once('.')).map(|e| e.1).unwrap_or("")
            } else {
                ""
            }),
            "basename" | "getbasename" if !self.is_record => Value::text(self.basename()),
            // DBField::getName() of an unnamed DBFile
            "name" | "getname" if !self.is_record => Value::text(""),
            "absolutesize" | "getabsolutesize" => Value::Int(self.path().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len() as i64).unwrap_or(0)),
            "size" | "getsize" => match self.path().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).filter(|l| *l > 0) {
                Some(l) => Value::text(crate::format_size(l)),
                None => Value::Bool(false),
            },
            "attributeshtml" | "getattributeshtml" => {
                let ex: Vec<String> = args.iter().map(|a| a.raw(r)).collect();
                Value::html(self.attributes_html(&ex))
            }
            "islazyloaded" => Value::Bool(self.is_lazy_loaded()),
            "lazyload" => Value::Obj(Rc::new(self.lazy_load(args.first().unwrap_or(&Value::Null), r))),
            "setattribute" => {
                let k = args.first().map(|a| a.raw(r)).unwrap_or_default();
                let v = args.get(1).map(|a| a.raw(r)).unwrap_or_default();
                Value::Obj(Rc::new(self.with_attribute(&k, &v)))
            }
            "tag" | "gettag" | "fortemplate" => Value::html(self.tag(r)),
            "existingonly" => {
                let mut f = self.clone();
                f.allow_generation = false;
                Value::Obj(Rc::new(f))
            }
            "fill" | "thumbnail" => Self::opt(w().zip(h()).and_then(|(w, h)| self.fill(w, h))),
            "fillmax" => Self::opt(w().zip(h()).and_then(|(w, h)| self.fill_max(w, h))),
            "pad" => {
                let bg = args.get(2).map(|a| varg(a, r)).unwrap_or(VArg::Str("FFFFFF".into()));
                let t = match args.get(3) {
                    Some(Value::Int(i)) => *i,
                    Some(v) => v.raw(r).trim().parse().unwrap_or(0),
                    None => 0,
                };
                Self::opt(w().zip(h()).and_then(|(w, h)| self.pad(w, h, bg, t)))
            }
            "resizedimage" => Self::opt(w().zip(h()).and_then(|(w, h)| self.resized_image(w, h))),
            "fit" => Self::opt(w().zip(h()).and_then(|(w, h)| self.fit_impl("Fit", w, h, false))),
            "fitmax" => Self::opt(w().zip(h()).and_then(|(w, h)| self.fit_impl("FitMax", w, h, true))),
            "scalewidth" => Self::opt(w().and_then(|n| self.scale_impl("ScaleWidth", n, true, false))),
            "scalemaxwidth" => Self::opt(w().and_then(|n| self.scale_impl("ScaleMaxWidth", n, true, true))),
            "scaleheight" => Self::opt(w().and_then(|n| self.scale_impl("ScaleHeight", n, false, false))),
            "scalemaxheight" => Self::opt(w().and_then(|n| self.scale_impl("ScaleMaxHeight", n, false, true))),
            "cropwidth" => Self::opt(args.first().and_then(|a| self.crop_impl("CropWidth", varg(a, r), true))),
            "cropheight" => Self::opt(args.first().and_then(|a| self.crop_impl("CropHeight", varg(a, r), false))),
            "quality" => Self::opt(dim(args, 0, r).and_then(|q| self.quality(q))),
            "resampled" => Self::opt(self.resampled()),
            "convert" => Self::opt(args.first().and_then(|a| self.convert(&a.raw(r)))),
            "isanimated" | "getisanimated" => Value::Bool(self.is_animated()),
            // AssetAdminFile (asset-admin extension of File): getInsertWidth(), getInsertHeight()
            "insertwidth" | "getinsertwidth" | "insertheight" | "getinsertheight" if self.is_record => {
                let (w, h) = self.dimensions();
                match insert_dimensions(w, h) {
                    Some((w, _)) if name.contains("width") => Value::Int(w),
                    Some((_, h)) => Value::Int(h),
                    None => Value::Null,
                }
            }
            "removeanimation" => {
                let pos = args.first().map(|a| a.raw(r)).unwrap_or_else(|| "0".into());
                Self::opt(self.remove_animation(&pos))
            }
            "cmsthumbnail" => Self::opt(self.fill(100, 100)),
            "stripthumbnail" => Self::opt(self.fill(50, 50)),
            "thumbnailurl" => match w().zip(h()).and_then(|(w, h)| self.fill(w, h)) {
                Some(t) => Value::text(t.assets().get_as_url(&t.filename, &t.hash, &t.variant, false)),
                None => Value::Null,
            },
            _ => {
                // DBFile fails over to the object it was made from; the record has its own fields
                if let Some(f) = &self.failover {
                    return f.lookup(name, args, r);
                }
                match name {
                    "id" => Value::Int(self.record.id),
                    "classname" => Value::text(self.record.class_name.as_str()),
                    // File.db: Name Varchar(255)
                    "name" => Value::opt_varchar(&self.record.name),
                    "parentid" => Value::Int(self.record.parent_id),
                    "canviewtype" => Value::opt_text(&self.record.can_view_type),
                    "extension" | "getextension" => Value::text(self.record.extension()),
                    _ => return None,
                }
            }
        })
    }

    fn for_template(&self, r: &Renderer) -> String {
        self.tag(r)
    }

    fn exists(&self) -> bool {
        if self.is_record {
            self.record.id > 0
        } else {
            self.file_exists()
        }
    }
}
