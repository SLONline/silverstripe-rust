//! `SilverStripe\Assets\File` – the ORM class (table `File`, Versioned, Hierarchy, InheritedPermissions,
//! AssetControlExtension). Reading files for the frontend goes through the `File` read model in lib.rs.
//! Write hooks: onBeforeWrite (owner, name from the title, FileNameFilter, unique name in the folder,
//! title, updateFilesystem), validate() (allowed extension), onAfterDelete (updateDependantObjects).
//! Rust differences:
//! - the DBFile composite `File` is declared as its three columns FileHash, FileFilename, FileVariant;
//! - the generated column IsFolder is left out (it is never written, a SELECT * still reads it);
//! - i18n_singular_name() is the short class name (no translations);
//! - setFilename() after a copy that cleaned the name only renames (no Folder::find_or_make), the
//!   names reaching it are already filtered so the path never changes folder.

use framework::forms::validation::ValidationResult;
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, DataObjectSchema, Lit, DATA_OBJECT};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

use crate::file_name_filter;
use crate::storage::default_asset_name_generator::DefaultAssetNameGenerator;
use crate::store::AssetStore;

/// The PHP class name of File.
pub const CLASS: &str = "SilverStripe\\Assets\\File";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("File"),
    db: &[
        ("Name", "Varchar(255)"),
        ("Title", "Varchar(255)"),
        ("FileHash", "Varchar(255)"),
        ("FileFilename", "Varchar(255)"),
        ("FileVariant", "Varchar(255)"),
        ("ShowInSearch", "Boolean(1)"),
    ],
    has_one: &[("Parent", CLASS), ("Owner", "SilverStripe\\Security\\Member")],
    has_many: &[("BackLinks", "SilverStripe\\Assets\\Shortcodes\\FileLink.Linked")],
    defaults: &[("ShowInSearch", Lit::Int(1))],
    extensions: &[
        framework::orm::hierarchy::hierarchy::CLASS,
        framework::security::inherited_permissions_extension::CLASS,
        "SilverStripe\\Versioned\\Versioned",
        crate::asset_control_extension::CLASS,
    ],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// File.file_types (assets/_config/filetypes.yml)
pub const FILE_TYPES: &[(&str, &str)] = &[
    ("gif", "GIF image - good for diagrams"),
    ("jpg", "JPEG image - good for photos"),
    ("jpeg", "JPEG image - good for photos"),
    ("png", "PNG image - good general-purpose format"),
    ("ico", "Icon image"),
    ("tiff", "Tagged image format"),
    ("doc", "Word document"),
    ("xls", "Excel spreadsheet"),
    ("ppt", "PowerPoint presentation"),
    ("docx", "Word document"),
    ("xlsx", "Excel spreadsheet"),
    ("pptx", "PowerPoint presentation"),
    ("zip", "ZIP compressed file"),
    ("gz", "GZIP compressed file"),
    ("dmg", "Apple disk image"),
    ("pdf", "Adobe Acrobat PDF file"),
    ("mp3", "MP3 audio file"),
    ("wav", "WAV audio file"),
    ("avi", "AVI video file"),
    ("mpg", "MPEG video file"),
    ("mpeg", "MPEG video file"),
    ("js", "Javascript file"),
    ("css", "CSS file"),
    ("html", "HTML file"),
    ("htm", "HTML file"),
    ("webp", "WEBP Image"),
    ("brf", "Braille ASCII file"),
];

/// File::get_file_type($filename): the translated description of the extension, or "unknown"
pub fn get_file_type(e: &framework::view::Engine, filename: &str) -> String {
    let ext = get_file_extension(filename).to_lowercase();
    match FILE_TYPES.iter().find(|(x, _)| *x == ext) {
        Some((_, d)) => {
            let mut c = ext.chars();
            let ucfirst = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            e.translate(&format!("{CLASS}.{ucfirst}Type"), d)
        }
        None => "unknown".into(),
    }
}

/// File.allowed_extensions (File::getAllowedExtensions(); '' allows files without extension)
pub const ALLOWED_EXTENSIONS: &[&str] = &[
    "", "ace", "arc", "arj", "asf", "au", "avi", "bmp", "brf", "bz2", "cab", "cda", "csv", "dmg", "doc", "docx", "dotx", "flv", "gif", "gz",
    "hqx", "ico", "jpeg", "jpg", "kml", "m4a", "m4v", "mid", "midi", "mkv", "mov", "mp3", "mp4", "mpa", "mpeg", "mpg", "ogg", "ogv",
    "pages", "pcx", "pdf", "png", "pps", "ppt", "pptx", "potx", "ra", "ram", "rm", "rtf", "sit", "sitx", "tar", "tgz", "tif", "tiff",
    "txt", "wav", "webm", "webp", "wma", "wmv", "xls", "xlsx", "xltx", "zip", "zipx",
];

/// Whether `class` is Folder or a subclass of it.
pub fn is_folder(class: &str) -> bool {
    DataObjectSchema::ancestry(class).iter().any(|c| c == crate::folder::CLASS)
}

/// File::get_file_extension() – pathinfo() extension
pub fn get_file_extension(filename: &str) -> &str {
    file_name_filter::pathinfo(filename).1.unwrap_or("")
}

/// File::getNormalisedFileName(): dashes and underscores to spaces, extension removed
pub fn get_normalised_file_name(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(i) if !name[i + 1..].is_empty() => &name[..i],
        _ => name,
    };
    stem.replace(['-', '_'], " ").trim().to_string()
}

/// File::join_paths()
pub fn join_paths(parts: &[&str]) -> String {
    parts.iter().map(|p| p.trim_matches([' ', '\\', '/'])).filter(|p| !p.is_empty() && *p != "0").collect::<Vec<_>>().join("/")
}

/// filterFilename(): FileNameFilter (FolderNameFilter for folders) on each path part
pub fn filter_filename(class: &str, name: &str) -> String {
    let folder = is_folder(class);
    name.split(['/', '\\']).filter(|p| !p.is_empty()).map(|p| file_name_filter::filter(p, folder)).collect::<Vec<_>>().join("/")
}

/// DBFile::validateFilename(): the error when the extension is not allowed (apply_restrictions_to_admin)
pub fn validate_filename(filename: &str) -> Option<String> {
    if filename.is_empty() {
        return None;
    }
    let ext = get_file_extension(filename).to_lowercase();
    (!ALLOWED_EXTENSIONS.contains(&ext.as_str())).then(|| format!("Extension '{ext}' is not allowed"))
}

/// i18n_singular_name()
fn singular_name(class: &str) -> String {
    class.rsplit('\\').next().unwrap_or(class).to_string()
}

/// `$file->exists()`: a folder in the DB, a file whose asset exists in the store
fn record_exists(ds: &DataStore, obj: &DataObject) -> bool {
    if !obj.is_in_db() {
        return false;
    }
    if is_folder(obj.class()) {
        return true;
    }
    let f = obj.get_str("FileFilename");
    !f.is_empty() && AssetStore::new(&ds.base_path).exists(&f, &obj.get_str("FileHash"), &obj.get_str("FileVariant"))
}

/// getFilename(): a folder's generated path with a trailing slash, a file's DBFile Filename
pub fn get_filename(ds: &DataStore, obj: &DataObject) -> String {
    if is_folder(obj.class()) {
        format!("{}/", generate_filename(ds, obj))
    } else {
        obj.get_str("FileFilename")
    }
}

/// generateFilename(): the parent's filename joined with Name
pub fn generate_filename(ds: &DataStore, obj: &DataObject) -> String {
    let name = obj.get_str("Name");
    if let Ok(Some(parent)) = obj.get_component(ds, "Parent") {
        if record_exists(ds, &parent) {
            return join_paths(&[&get_filename(ds, &parent), &name]);
        }
    }
    name
}

/// File::setFromString() (DBFile::setFromString() → AssetStore::setFromString()): stores `data` as `filename`
/// (CONFLICT_RENAME with `rename`, else overwrite; the protected store unless `public`), sets the DBFile
/// tuple and setFilename() to the stored name. Err with the DBFile::assertFilenameValid() message.
/// The record is not written.
pub fn set_from_string(ds: &DataStore, obj: &mut DataObject, data: &[u8], filename: &str, rename: bool, public: bool) -> Result<Option<(String, String)>, String> {
    if let Some(e) = validate_filename(filename) {
        return Err(e);
    }
    let Some((stored, hash)) = AssetStore::new(&ds.base_path).set_from_bytes(data, filename, rename, public) else { return Ok(None) };
    obj.set(ds, "FileFilename", PhpValue::Str(stored.clone()));
    obj.set(ds, "FileHash", PhpValue::Str(hash.clone()));
    obj.set(ds, "FileVariant", PhpValue::Null);
    crate::upload::set_filename(ds, obj, &stored).map_err(|e| e.to_string())?;
    Ok(Some((stored, hash)))
}

/// File::setFromLocalFile(): the file at `path` as `filename` (its base name when none is given)
pub fn set_from_local_file(ds: &DataStore, obj: &mut DataObject, path: &std::path::Path, filename: Option<&str>, rename: bool, public: bool) -> Result<Option<(String, String)>, String> {
    let filename = match filename.filter(|f| !f.is_empty()) {
        Some(f) => f.to_string(),
        None => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    if let Some(e) = validate_filename(&filename) {
        return Err(e);
    }
    let Ok(data) = std::fs::read(path) else { return Ok(None) };
    set_from_string(ds, obj, &data, &filename, rename, public)
}

/// File::setFromStream()
pub fn set_from_stream(ds: &DataStore, obj: &mut DataObject, stream: &mut impl std::io::Read, filename: &str, rename: bool, public: bool) -> Result<Option<(String, String)>, String> {
    if let Some(e) = validate_filename(filename) {
        return Err(e);
    }
    let mut data = vec![];
    if stream.read_to_end(&mut data).is_err() {
        return Ok(None);
    }
    set_from_string(ds, obj, &data, filename, rename, public)
}

/// File::renameFile(): setFilename() and write(); the new filename
pub fn rename_file(ds: &DataStore, obj: &mut DataObject, new_name: &str) -> Result<String, OrmError> {
    crate::upload::set_filename(ds, obj, new_name)?;
    obj.write(ds)?;
    Ok(get_filename(ds, obj))
}

/// File::copyFile(): the file and its variants copied to the filtered new name (the record is unchanged)
pub fn copy_file(ds: &DataStore, obj: &DataObject, new_name: &str) -> Option<String> {
    let new_name = filter_filename(obj.class(), new_name);
    let filename = obj.get_str("FileFilename");
    if filename.is_empty() {
        return None;
    }
    AssetStore::new(&ds.base_path).copy(&filename, &obj.get_str("FileHash"), &new_name)
}

/// updateFilesystem(): on draft, copy the file to the path the record now generates
fn update_filesystem(ds: &DataStore, obj: &mut DataObject) -> Result<bool, OrmError> {
    let filename = obj.get_str("FileFilename");
    let hash = obj.get_str("FileHash");
    let store = AssetStore::new(&ds.base_path);
    if filename.is_empty() || !store.exists(&filename, &hash, &obj.get_str("FileVariant")) {
        return Ok(false);
    }
    // Avoid moving files on live; Rely on this being done on stage prior to publish.
    if ds.get_stage() != Stage::Draft {
        return Ok(false);
    }
    let path_after = generate_filename(ds, obj);
    if path_after == filename {
        return Ok(false);
    }
    // re-validate the resolved path (and DBFile::copyFile() asserts it again)
    if let Some(e) = validate_filename(&path_after) {
        let mut r = ValidationResult::new();
        r.add_error(&e, "error");
        return Err(OrmError::validation_plain(r));
    }
    let Some(new_path) = store.copy(&filename, &hash, &path_after) else { return Ok(false) };
    if new_path != path_after {
        // setFilename(): the name part (see the module doc)
        let base = new_path.rsplit('/').next().unwrap_or("").to_string();
        obj.set(ds, "Name", PhpValue::Str(filter_filename(obj.class(), &base)));
    }
    obj.set(ds, "FileFilename", PhpValue::Str(new_path));
    Ok(true)
}

/// updateDependantObjects(): re-sync the link tracking of the records linking to this file
fn update_dependant_objects(ds: &DataStore, obj: &DataObject) -> Result<(), OrmError> {
    if ds.get_stage() == Stage::Live {
        return Ok(());
    }
    // BackLinkTracking(): the parents of the FileLink rows that link to this file
    let links = DataList::create(crate::shortcodes::file_link::CLASS).filter("LinkedID", PhpValue::Int(obj.id())).to_vec(ds)?;
    for link in links {
        let class = link.get_str("ParentClass");
        let id = link.get_field("ParentID").to_int();
        if class.is_empty() || DataObjectSchema::spec(&class).is_none() {
            continue;
        }
        let Some(mut item) = DataObject::get_by_id(ds, &class, id)? else { continue };
        crate::shortcodes::file_link_tracking::sync_link_tracking(ds, &mut item)?;
        if item.is_changed(None, framework::orm::data_object::CHANGE_STRICT) {
            item.write(ds)?;
        }
    }
    Ok(())
}

/// The File ORM hooks.
pub struct File;

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: File = File;

impl DataObjectHooks for File {
    /// File.owned_by
    fn owned_by(&self) -> &'static [&'static str] {
        &["BackLinks"]
    }
    /// File.db: `File` is the DBFile composite, `IsFolder` a generated column
    fn schema_db(&self) -> Option<&'static [(&'static str, &'static str)]> {
        Some(&[
            ("Name", "Varchar(255)"),
            ("Title", "Varchar(255)"),
            ("File", "DBFile"),
            ("ShowInSearch", "Boolean(1)"),
            (
                "IsFolder",
                "Generated(\n    \"Boolean\",\n    \"CASE WHEN \\\"ClassName\\\"='SilverStripe\\\\\\\\Assets\\\\\\\\Folder' THEN 1 ELSE 0 END\",\n    \"STORED\"\n)",
            ),
        ])
    }

    fn default_sort_config(&self) -> Option<&'static str> {
        Some("\"Name\"")
    }

    fn indexes(&self) -> &'static [(&'static str, framework::orm::data_object_schema::IndexConfig)] {
        use framework::orm::data_object_schema::IndexConfig;
        &[
            ("FileHash", IndexConfig::True),
            ("default_asset_sort", IndexConfig::Spec { ty: Some("index"), columns: Some(&["ParentID", "IsFolder DESC", "Title"]) }),
        ]
    }

    fn default_sort(&self) -> Option<&'static str> {
        Some("Name")
    }

    fn validate_replaces_parent(&self) -> bool {
        true
    }

    /// File::validate() (Folder::validate() has no filename check)
    fn validate(&self, _ds: &DataStore, obj: &DataObject, result: &mut ValidationResult) {
        if is_folder(obj.class()) {
            return;
        }
        let name = obj.get_str("Name");
        let name = if name.is_empty() { obj.get_str("FileFilename") } else { name };
        if let Some(e) = validate_filename(&name) {
            result.add_error(&e, "error");
        }
    }

    fn extensions_after(&self, hook: &str) -> bool {
        hook == "onBeforeWrite"
    }

    fn on_before_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // Set default owner
        if !obj.is_in_db() && obj.get_field("OwnerID").to_int() == 0 {
            if let Some(m) = ds.viewer.as_ref().filter(|m| m.id > 0) {
                obj.set(ds, "OwnerID", PhpValue::Int(m.id));
            }
        }
        let current = obj.get_str("Name");
        let title = obj.get_str("Title");
        let mut changed = obj.is_changed(Some("Name"), framework::orm::data_object::CHANGE_STRICT)
            || obj.is_changed(Some("ParentID"), framework::orm::data_object::CHANGE_STRICT);
        // Name can't be blank, default to Title or singular name
        let mut name = if current.is_empty() { if title.is_empty() { singular_name(obj.class()) } else { title.clone() } } else { current.clone() };
        name = filter_filename(obj.class(), &name);
        if name != current || obj.get_field("Name").is_null() {
            changed = true;
        }
        // Check for duplicates when the name has changed (or is set for the first time)
        if changed {
            let parent = obj.get_field("ParentID").to_int();
            for new_name in DefaultAssetNameGenerator::new(&name) {
                let existing = DataList::create(CLASS)
                    .filter("Name", PhpValue::Str(new_name.clone()))
                    .filter("ParentID", PhpValue::Int(parent))
                    .exclude("ID", PhpValue::Int(obj.id()))
                    .first(ds)?;
                if existing.is_none() {
                    name = new_name;
                    break;
                }
            }
        }
        obj.set_field("Name", PhpValue::Str(name.clone()));
        if title.is_empty() {
            obj.set_field("Title", PhpValue::Str(get_normalised_file_name(&name)));
        }
        // Propagate changes to the AssetStore and update the DBFile field (Folder: no-op)
        if !is_folder(obj.class()) {
            update_filesystem(ds, obj)?;
        }
        Ok(())
    }

    fn on_after_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        update_dependant_objects(ds, obj)
    }
}

/// File.class_for_file_extension
pub const CLASS_FOR_FILE_EXTENSION: &[(&str, &str)] = &[
    ("jpg", crate::IMAGE_CLASS),
    ("jpeg", crate::IMAGE_CLASS),
    ("png", crate::IMAGE_CLASS),
    ("gif", crate::IMAGE_CLASS),
    ("bmp", crate::IMAGE_CLASS),
    ("ico", crate::IMAGE_CLASS),
    ("webp", crate::IMAGE_CLASS),
];

/// File::get_class_for_file_extension(): the class of the extension, or File (`*`)
pub fn get_class_for_file_extension(ext: &str) -> &'static str {
    let ext = ext.to_lowercase();
    CLASS_FOR_FILE_EXTENSION.iter().find(|(e, _)| *e == ext).map(|(_, c)| *c).unwrap_or(CLASS)
}
