//! `SilverStripe\Assets\Upload` – loads an uploaded file into a new File record: validates it, builds the
//! filename in the upload folder, renames it past existing files, stores it in the asset store and writes
//! the record (File::setFromLocalFile() → File::setFilename() → Folder::find_or_make()).
//!
//! load() overwrites a taken file ID with replace_file (CONFLICT_OVERWRITE). Not ported: loading into an existing record, Versioned archive
//! reading mode in find_or_make(), the onAfterUpload / onAfterLoadIntoFile extension hooks (none are
//! registered).

use framework::control::request::UploadedFile;
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::i18n::Translator;

use crate::file::{self, filter_filename, get_file_extension, get_normalised_file_name, join_paths};
use crate::storage::default_asset_name_generator::DefaultAssetNameGenerator;
use crate::store::AssetStore;
use crate::upload_validator::UploadValidator;

/// Upload.uploads_folder
pub const UPLOADS_FOLDER: &str = "Uploads";

/// File.class_for_file_extension
pub fn get_class_for_file_extension(ext: &str) -> &'static str {
    match ext.to_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "ico" | "webp" => crate::IMAGE_CLASS,
        _ => crate::FILE_CLASS,
    }
}

/// File::getFilePathParts()
fn file_path_parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).filter(|p| !p.is_empty()).collect()
}

/// File::find($filename): the record of the path, walking the folders
pub fn find(ds: &DataStore, filename: &str) -> Result<Option<DataObject>, OrmError> {
    let mut parent = 0;
    let mut item = None;
    for part in file_path_parts(filename) {
        item = DataList::create(file::CLASS).filter("Name", PhpValue::str(part)).filter("ParentID", PhpValue::Int(parent)).first(ds)?;
        match &item {
            Some(i) => parent = i.id(),
            None => break,
        }
    }
    Ok(item)
}

/// Folder::find_or_make($folderPath): finds or creates each folder of the path
pub fn find_or_make_folder(ds: &DataStore, folder_path: &str) -> Result<Option<DataObject>, OrmError> {
    let mut parent = 0;
    let mut item = None;
    for part in file_path_parts(folder_path) {
        let safe = crate::file_name_filter::filter(part, true);
        let found = DataList::create(crate::folder::CLASS)
            .filter("ParentID", PhpValue::Int(parent))
            .filter_any("Name", vec![PhpValue::Str(safe.clone()), PhpValue::str(part)])
            .first(ds)?;
        let folder = match found {
            Some(f) => f,
            None => {
                let mut f = DataObject::create(ds, crate::folder::CLASS);
                f.set(ds, "ParentID", PhpValue::Int(parent));
                f.set(ds, "Name", PhpValue::Str(safe));
                f.set(ds, "Title", PhpValue::str(part));
                f.write(ds)?;
                f
            }
        };
        parent = folder.id();
        item = Some(folder);
    }
    Ok(item)
}

/// File::setFilename(): the folder (find_or_make) and Name of the filename
pub fn set_filename(ds: &DataStore, obj: &mut DataObject, filename: &str) -> Result<(), OrmError> {
    let filename = filter_filename(obj.class(), filename);
    let folder = match obj.get_component(ds, "Parent")? {
        Some(p) if p.is_in_db() => file::get_filename(ds, &p),
        _ => String::new(),
    };
    let trimmed = filename.trim_matches('/');
    let new_folder = match trimmed.rfind('/') {
        Some(i) => trimmed[..i].to_string(),
        None => String::new(),
    };
    if folder != new_folder {
        if new_folder.is_empty() {
            obj.set(ds, "ParentID", PhpValue::Int(0));
        } else if let Some(parent) = find_or_make_folder(ds, &new_folder)? {
            obj.set(ds, "ParentID", PhpValue::Int(parent.id()));
        }
    }
    let base = filename.rsplit('/').next().unwrap_or("").to_string();
    obj.set(ds, "Name", PhpValue::Str(base));
    Ok(())
}

/// `SilverStripe\Assets\Upload`
pub struct Upload {
    /// The validator (`Upload_Validator`).
    pub validator: UploadValidator,
    /// The errors of the last load.
    pub errors: Vec<String>,
    /// `$this->file`: the loaded record
    pub file: Option<DataObject>,
    /// `$replaceFile` (setReplaceFile()): overwrite a file of the same name instead of renaming the upload
    pub replace_file: bool,
    /// Security::getCurrentUser() ID: the owner of a replaced file
    pub current_member_id: Option<i64>,
}

impl Upload {
    /// An upload with the validator.
    pub fn new(validator: UploadValidator) -> Upload {
        Upload { validator, errors: vec![], file: None, replace_file: false, current_member_id: None }
    }

    /// clearErrors()
    pub fn clear_errors(&mut self) {
        self.errors.clear();
    }

    /// validate(): the validator's result and errors
    pub fn validate(&mut self, tmp: &UploadedFile, t: &Translator) -> bool {
        self.validator.clear_errors();
        let valid = self.validator.validate(tmp, t);
        self.errors.extend(self.validator.errors.iter().cloned());
        valid
    }

    /// getValidFilename(): the filtered base name in the folder
    fn get_valid_filename(&mut self, tmp: &UploadedFile, folder_path: Option<&str>, t: &Translator) -> Option<String> {
        self.clear_errors();
        if !self.validate(tmp, t) {
            return None;
        }
        let folder_path = folder_path.filter(|f| !f.is_empty()).unwrap_or(UPLOADS_FOLDER);
        let name = crate::file_name_filter::filter(&tmp.name, false);
        let base = name.rsplit('/').next().unwrap_or("").to_string();
        Some(join_paths(&[folder_path, &base]))
    }

    /// resolveExistingFile(): the record (of `class` or the extension's class) and a free filename
    fn resolve_existing_file(&mut self, ds: &DataStore, filename: &str, class: Option<&str>) -> Result<String, String> {
        if self.file.is_none() {
            let class = class.unwrap_or_else(|| get_class_for_file_extension(get_file_extension(filename)));
            self.file = Some(DataObject::create(ds, class));
        }
        let existing = find(ds, filename).map_err(|e| e.to_string())?;
        // If replacing (or no file exists) confirm this filename is safe
        if self.replace_file || existing.is_none() {
            // If replacing files, make sure to update the OwnerID
            let is_new = self.file.as_ref().is_some_and(|f| !f.is_in_db());
            if let (true, true, Some(mut existing)) = (is_new, self.replace_file, existing) {
                if let Some(id) = self.current_member_id {
                    existing.set(ds, "OwnerID", PhpValue::Int(id));
                }
                self.file = Some(existing);
            }
            // Filename won't change if replacing
            return Ok(filename.to_string());
        }
        let mut tries = 0;
        for new_name in DefaultAssetNameGenerator::new(filename) {
            tries += 1;
            if find(ds, &new_name).map_err(|e| e.to_string())?.is_none() {
                return Ok(new_name);
            }
        }
        Err(format!("Could not rename {filename} with {tries} tries"))
    }

    /// loadIntoFile($tmpFile, $file, $folderPath): Ok(false) when validation failed (see `errors`),
    /// Err with the exception message
    pub fn load_into_file(&mut self, ds: &DataStore, tmp: &UploadedFile, class: Option<&str>, folder_path: Option<&str>, t: &Translator) -> Result<bool, String> {
        let Some(filename) = self.get_valid_filename(tmp, folder_path, t) else { return Ok(false) };
        let filename = self.resolve_existing_file(ds, &filename, class)?;
        let mut obj = self.file.take().expect("file record");
        obj.set(ds, "Title", PhpValue::Str(get_normalised_file_name(&tmp.name)));
        // storeTempFile(): setFromLocalFile with CONFLICT_RENAME, protected
        // CONFLICT_OVERWRITE when replacing files
        file::set_from_string(ds, &mut obj, &tmp.data, &filename, !self.replace_file, false)?;
        obj.write(ds).map_err(|e| e.to_string())?;
        self.file = Some(obj);
        Ok(true)
    }

    /// load($tmpFile, $folderPath): validates the file and stores it in the asset store (protected) without a
    /// record; `replace_file` (CONFLICT_OVERWRITE) overwrites a taken file ID, otherwise it is renamed.
    /// Ok(None) when validation failed (see `errors`), else the tuple (Filename, Hash).
    pub fn load(&mut self, ds: &DataStore, tmp: &UploadedFile, folder_path: Option<&str>, replace_file: bool, t: &Translator) -> Result<Option<(String, String)>, String> {
        let Some(filename) = self.get_valid_filename(tmp, folder_path, t) else { return Ok(None) };
        let store = AssetStore::new(&ds.base_path);
        store.set_from_bytes(&tmp.data, &filename, !replace_file, false).map(Some).ok_or_else(|| format!("Could not save {filename}"))
    }

    /// isError()
    pub fn is_error(&self) -> bool {
        !self.errors.is_empty()
    }
}

/// The Upload of the framework's file fields (FileField: UploadReceiver)
pub struct FormUploadHandler;

fn receiver_upload(receiver: &framework::forms::upload_receiver::UploadReceiver) -> Upload {
    let mut validator = UploadValidator::default();
    validator.allowed_extensions = receiver.allowed_extensions.clone();
    if let Some(max) = receiver.max_file_size {
        validator.allowed_max_file_size = vec![("*".into(), max)];
    }
    Upload::new(validator)
}

impl framework::forms::upload_receiver::UploadHandler for FormUploadHandler {
    fn validate(&self, tmp: &UploadedFile, receiver: &framework::forms::upload_receiver::UploadReceiver, t: &Translator) -> Vec<String> {
        let mut upload = receiver_upload(receiver);
        if upload.validate(tmp, t) {
            vec![]
        } else {
            upload.errors
        }
    }

    /// FileField::saveInto()
    fn save_into(
        &self,
        ds: &DataStore,
        tmp: &UploadedFile,
        record: &mut DataObject,
        name: &str,
        relation_auto_setting: bool,
        receiver: &framework::forms::upload_receiver::UploadReceiver,
    ) -> Result<(), framework::orm::data_object::OrmError> {
        use framework::orm::data_object::OrmError;
        use framework::orm::data_object_schema::DataObjectSchema;
        let file_class = get_class_for_file_extension(get_file_extension(&tmp.name));
        let mut upload = receiver_upload(receiver);
        let mut object_class = None;
        let record_is_file = framework::core::class_info::ClassInfo::ancestry(record.class()).iter().any(|(_, c)| c == crate::FILE_CLASS);
        let class = if relation_auto_setting {
            // assume that the file is connected via a has-one
            object_class = DataObjectSchema::has_one_component(record.class(), name);
            match &object_class {
                Some(c) if c != crate::FILE_CLASS => c.clone(),
                _ => file_class.to_string(),
            }
        } else if record_is_file {
            upload.file = Some(record.clone());
            record.class().to_string()
        } else {
            file_class.to_string()
        };
        let folder = receiver.get_folder_name();
        let loaded = upload.load_into_file(ds, tmp, Some(&class), Some(&folder), &Translator::default()).map_err(OrmError::logic)?;
        if !loaded || upload.is_error() {
            return Ok(());
        }
        if !relation_auto_setting && record_is_file {
            if let Some(file) = upload.file.take() {
                *record = file;
            }
            return Ok(());
        }
        if relation_auto_setting {
            if object_class.is_none() {
                return Ok(());
            }
            let id = upload.file.as_ref().map(DataObject::id).unwrap_or(0);
            record.set(ds, &format!("{name}ID"), PhpValue::Int(id));
        }
        Ok(())
    }
}
