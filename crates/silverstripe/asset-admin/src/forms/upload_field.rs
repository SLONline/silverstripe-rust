//! `SilverStripe\AssetAdmin\Forms\UploadField` – the React file upload field (FileHandleField), with the
//! FileUploadReceiver value handling.
//!
//! The framework forms cannot query the ORM: the record's relation (the file IDs that exist and can be
//! viewed), the has_one check and the upload folder come in a [`FileHandleContext`].
//!
//! The `upload` action: [`UploadField::upload`] (the caller does the readonly / disabled and CSRF checks,
//! which end in the controller's error page).
//!
//! The posted IDs are read as Files (the relation class of getRelationAutosetClass() is only used for the
//! files posted without javascript, as in saveTemporaryFile()). A file posted without javascript that cannot
//! be saved is a validation error of the form (PHP throws the ValidationException from setValue()).

use std::rc::Rc;

use framework::control::request::UploadedFile;
use framework::control::Response;
use framework::forms::file_handle_field::{FileHandleContext, StoreHolder};
use framework::orm::DataStore;
use framework::view::Engine;
use framework::forms::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use framework::model::array_data::ArrayData;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;

/// The PHP class name of UploadField.
pub const UPLOAD_FIELD: &str = "SilverStripe\\AssetAdmin\\Forms\\UploadField";
const ANCESTRY: &[&str] = &[UPLOAD_FIELD, form_field::FORM_FIELD];

/// `SilverStripe\AssetAdmin\Forms\UploadField`.
#[derive(Clone)]
pub struct UploadField {
    /// The FormField this field extends.
    pub form_field: FormField,
    /// `$this->items`: the IDs of the selected files
    pub items: Vec<i64>,
    /// `setIsMultiUpload()` (`None`: decided by the relation).
    pub multi_upload: Option<bool>,
    /// `setAllowedMaxFileNumber()`.
    pub allowed_max_file_number: Option<i64>,
    /// `setUploadEnabled()`.
    pub upload_enabled: bool,
    /// `setAttachEnabled()`.
    pub attach_enabled: bool,
    /// `setMaxParallelUploads()` (`$maxParallelUploads`).
    pub max_parallel_uploads: i64,
    /// What the field knows of its relation (has_one, the file IDs, the upload folder).
    pub context: FileHandleContext,
    /// AssetAdmin::getMinimalistObjectFromData() of the files of the context
    pub encoded: std::cell::RefCell<Vec<(i64, PhpValue)>>,
    /// the ValidationException of saveTemporaryFile() while the value was set
    pub upload_errors: Vec<String>,
}

/// The request's data store as the asset files read it
struct Env(Rc<dyn StoreHolder>);

impl assets::FileEnv for Env {
    fn store(&self) -> &DataStore {
        self.0.store()
    }
}

impl UploadField {
    /// UploadField::__construct($name, $title = null, ?SS_List $items = null)
    pub fn new(name: &str, title: Option<PhpValue>, context: FileHandleContext) -> UploadField {
        let mut form_field = FormField::new(name, title);
        form_field.input_type = "file".into();
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_CUSTOM.into());
        form_field.schema_component = Some("UploadField".into());
        UploadField {
            form_field,
            items: vec![],
            multi_upload: None,
            allowed_max_file_number: context.allowed_max_file_number,
            upload_enabled: true,
            attach_enabled: true,
            max_parallel_uploads: 2,
            context,
            encoded: Default::default(),
            upload_errors: vec![],
        }
    }

    /// The FileHandleField service (asset-admin _config/config.yml: Injector FileHandleField: UploadField)
    pub fn create(name: &str, title: Option<PhpValue>, context: FileHandleContext, e: &Engine) -> FieldRc {
        let mut field = UploadField::new(name, title, context);
        let ids = field.context.file_ids.clone();
        field.encode(&ids, e);
        // Form::loadDataFrom($record): setValue(null, $record) reads the relation
        field.set_value(PhpValue::Null);
        form_field::rc(field)
    }

    /// FileUploadReceiver::getItemIDs()
    pub fn get_item_ids(&self) -> Vec<i64> {
        self.items.clone()
    }

    /// AssetAdmin::getMinimalistObjectFromData() of the given files (those not encoded yet)
    fn encode(&self, ids: &[i64], e: &Engine) {
        let Some(env) = self.context.env.clone() else { return };
        let env: Rc<dyn assets::FileEnv> = Rc::new(Env(env));
        for id in ids {
            if self.encoded.borrow().iter().any(|(i, _)| i == id) {
                continue;
            }
            if let Some(file) = assets::File::by_id(env.store(), *id) {
                let data = crate::controller::asset_admin::get_minimalist_object_from_data(env.clone(), file, e);
                self.encoded.borrow_mut().push((*id, data));
            }
        }
    }

    /// getEncodedItems(): the selected files for React
    fn get_encoded_items(&self) -> Vec<PhpValue> {
        let encoded = self.encoded.borrow();
        self.items.iter().filter_map(|id| encoded.iter().find(|(i, _)| i == id).map(|(_, o)| o.clone())).collect()
    }

    /// getIsMultiUpload(): guessed from the record (FileUploadReceiver::getRecord(): the form's record),
    /// disabled for has_one components. A field built for a known has_one without a form record says so in
    /// its context.
    pub fn get_is_multi_upload(&self) -> bool {
        if let Some(m) = self.multi_upload {
            return m;
        }
        if let Some(record) = self.form_field.get_form().and_then(|f| f.get_record()) {
            return framework::orm::data_object_schema::DataObjectSchema::has_one_component(record.class(), &self.form_field.name).is_none();
        }
        !self.context.has_one
    }

    /// getAllowedMaxFileNumber()
    pub fn get_allowed_max_file_number(&self) -> PhpValue {
        self.allowed_max_file_number.map(PhpValue::Int).unwrap_or(PhpValue::Null)
    }

    /// getAllowedMaxFileSize() / 1024 / 1024: Upload_Validator::getLargestAllowedMaxFileSize() is null while
    /// no max file size has been set
    fn max_filesize_mb(&self) -> PhpValue {
        PhpValue::Int(0)
    }
}

/// UploadReceiver::constructUploadReceiver(): an Upload with File.allowed_extensions without ''
fn new_upload() -> assets::upload::Upload {
    let mut validator = assets::upload_validator::UploadValidator::default();
    validator.set_allowed_extensions(&assets::file::ALLOWED_EXTENSIONS.iter().copied().filter(|e| !e.is_empty()).collect::<Vec<_>>());
    assets::upload::Upload::new(validator)
}

impl UploadField {
    /// FileUploadReceiver::extractUploadedFileData(): the files posted without javascript, as
    /// `{$Name}[Uploads][]` (multiple files) or `{$Name}` (a single file)
    fn extract_uploaded_file_data(&self, files: &[(String, UploadedFile)]) -> Vec<UploadedFile> {
        let name = self.get_name();
        let prefix = format!("{name}[Uploads][");
        let uploads: Vec<&UploadedFile> = files.iter().filter(|(n, _)| n.starts_with(&prefix)).map(|(_, f)| f).collect();
        if !uploads.is_empty() {
            // Skip if "empty" file
            return uploads.into_iter().filter(|f| f.error == 0).cloned().collect();
        }
        // Fallback to allow single file uploads (method used by AssetUploadField)
        files.iter().filter(|(n, f)| *n == name && f.error == 0).map(|(_, f)| f.clone()).take(1).collect()
    }

    /// FileUploadReceiver::getRelationAutosetClass(null): the class of the form record's relation
    fn get_relation_autoset_class(&self) -> Option<String> {
        let name = self.get_name();
        let record = self.form_field.get_form().and_then(|f| f.get_record())?;
        if name.is_empty() {
            return None;
        }
        framework::orm::data_object_schema::DataObjectSchema::get_relation_class(record.class(), &name).filter(|c| !c.is_empty())
    }

    /// FileUploadReceiver::saveTemporaryFile(): the uploaded file as a new File (its ID), or the error
    fn save_temporary_file(&self, ds: &DataStore, tmp: &UploadedFile, t: &framework::view::i18n::Translator) -> Result<i64, String> {
        let mut upload = new_upload();
        if tmp.error != 0 {
            upload.validate(tmp, t);
            return Err(upload.errors.join(" \n"));
        }
        // Search for relations that can hold the uploaded files, but don't fallback
        // to default if there is no automatic relation
        let class = self.get_relation_autoset_class().map(|c| {
            // Allow File to be subclassed
            if c == assets::FILE_CLASS {
                assets::upload::get_class_for_file_extension(assets::file::get_file_extension(&tmp.name)).to_string()
            } else {
                c
            }
        });
        // Get the uploaded file into a new file object.
        upload.load_into_file(ds, tmp, class.as_deref(), None, t)?;
        // Check if upload field has an error
        if upload.is_error() {
            return Err(upload.errors.join(" \n"));
        }
        Ok(upload.file.as_ref().map(|f| f.id()).unwrap_or(0))
    }
}

/// The JSON response of the upload action
fn json(status: u16, body: &PhpValue) -> Response {
    Response { status, headers: vec![("content-type", "application/json".into())], body: body.json_encode() }
}

impl UploadField {
    /// UploadField::upload() after the disabled / readonly and CSRF checks: FileUploadReceiver::saveTemporaryFile()
    /// of the posted `Upload`, as a File of `relation_class` (getRelationAutosetClass(null); File takes the
    /// class of the extension), then the AssetAdmin::getObjectFromData() of the file (`encode`).
    pub fn upload(
        &self,
        ds: &DataStore,
        tmp: Option<&UploadedFile>,
        relation_class: Option<&str>,
        t: &framework::view::i18n::Translator,
        encode: &dyn Fn(i64) -> PhpValue,
    ) -> Response {
        let error = |value: String| {
            json(400, &PhpValue::assoc(vec![("message", PhpValue::assoc(vec![("type", PhpValue::str("error")), ("value", PhpValue::Str(value))]))]))
        };
        let mut upload = new_upload();
        let Some(tmp) = tmp else {
            return error(t.t("SilverStripe\\Forms\\FileUploadReceiver.FIELDNOTSET", "File information not found", &[]));
        };
        if tmp.error != 0 {
            upload.validate(tmp, t);
            if upload.errors.is_empty() {
                return Response { status: 500, headers: vec![("content-type", "text/html;charset=utf-8".into())], body: "There has been an error".into() };
            }
            return error(upload.errors.join(" \n"));
        }
        let class = relation_class.map(|c| {
            if c == assets::FILE_CLASS {
                assets::upload::get_class_for_file_extension(assets::file::get_file_extension(&tmp.name))
            } else {
                c
            }
        });
        if let Err(e) = upload.load_into_file(ds, tmp, class, None, t) {
            return error(e);
        }
        if upload.is_error() {
            return error(upload.errors.join(" \n"));
        }
        // an upload without a file name (UPLOAD_ERR_NO_FILE passes validate()): PHP calls isInDB() on null
        let Some(file) = upload.file.as_ref() else {
            return Response { status: 500, headers: vec![("content-type", "text/html;charset=utf-8".into())], body: "There has been an error".into() };
        };
        let mut result = encode(file.id());
        // Don't discard pre-generated client side canvas thumbnail
        if result.get("category").map(|c| c.to_php_string()) == Some("image".into()) {
            result.remove("thumbnail");
        }
        json(200, &PhpValue::list(vec![result]))
    }
}

impl FormFieldTrait for UploadField {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// FileUploadReceiver::setValue($value, $record): an empty value takes the record's relation
    fn set_value(&mut self, value: PhpValue) {
        let files = value.get("Files").filter(|f| f.truthy());
        let ids: Vec<i64> = if !value.truthy() {
            // the record's relation: the context holds the files that exist and can be viewed
            self.context.file_ids.clone()
        } else if let (true, Some(files)) = (value.is_array(), files) {
            // If value is given as an array (such as a posted form), extract File IDs from this:
            // `DataObject::get(File::class)->byIDs($value['Files'])` (default_sort Name), filtered by what
            // is in the database and can be viewed
            let posted: Vec<i64> = if files.is_array() { files.values().iter().map(PhpValue::to_int).collect() } else { vec![files.to_int()] };
            match &self.context.env {
                Some(env) => {
                    let store = env.store();
                    let mut found: Vec<assets::File> = posted.iter().filter_map(|id| assets::File::by_id(store, *id)).collect();
                    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
                    found.dedup_by_key(|f| f.id);
                    found.into_iter().filter(|f| f.can_view(store)).map(|f| f.id).collect()
                }
                None => vec![],
            }
        } else {
            vec![]
        };
        let ids: Vec<i64> = ids.into_iter().filter(|id| *id != 0).collect();
        self.items = ids.clone();
        self.form_field.value = if ids.is_empty() {
            PhpValue::Null
        } else {
            PhpValue::assoc(vec![("Files", PhpValue::list(ids.into_iter().map(PhpValue::Int).collect()))])
        };
    }
    /// FileUploadReceiver::saveInto(): a many_many relation saves the IDs (setByIDList()), a has_one its
    /// `{$name}ID` (and `{$name}Class` of a polymorphic has_one)
    fn save_into(&self, ds: &DataStore, record: &mut framework::orm::data_object::DataObject) -> Result<(), framework::orm::data_object::OrmError> {
        use framework::orm::data_object_schema::DataObjectSchema;
        // Check required relation details are available
        let fieldname = self.get_name();
        if fieldname.is_empty() {
            return Ok(());
        }
        // Get details to save
        let id_list = self.get_item_ids();
        // Check type of relation: RelationList or UnsavedRelationList
        if let Some(list) = record.unsaved_relation(&fieldname) {
            // has_many or many_many of a record that is not written yet
            use framework::orm::relation::Relation;
            return list.set_by_id_list(ds, &id_list);
        }
        if let Some(saved) = framework::forms::multi_select_field::save_relation_ids(ds, record, &fieldname, &id_list) {
            // many_many
            return saved;
        }
        if let Some(mut list) = framework::orm::has_many_list::HasManyList::for_relation(record, &fieldname) {
            // has_many
            use framework::orm::relation::Relation;
            return list.set_by_id_list(ds, &id_list);
        }
        if let Some(class) = DataObjectSchema::has_one_component(record.class(), &fieldname) {
            // Assign has_one ID
            let id = id_list.first().copied().unwrap_or(0);
            record.set(ds, &format!("{fieldname}ID"), PhpValue::Int(id));
            // Polymorphic assignment
            if class == "SilverStripe\\ORM\\DataObject" {
                let file = assets::File::by_id(ds, id);
                let file_class = file.map(|f| f.class_name).unwrap_or_else(|| assets::file::CLASS.to_string());
                record.set(ds, &format!("{fieldname}Class"), if id != 0 { PhpValue::Str(file_class) } else { PhpValue::Null });
            }
        }
        Ok(())
    }
    /// FileUploadReceiver::setValue(): the files posted without javascript are saved (saveTemporaryFile())
    /// and added to the items that exist and can be viewed; a file that cannot be saved is a
    /// ValidationException
    fn receive_uploaded_files(&mut self, files: &[(String, UploadedFile)], loaded: bool) {
        if !loaded {
            return;
        }
        let uploaded = self.extract_uploaded_file_data(files);
        let Some(env) = self.context.env.clone() else { return };
        let t = framework::view::i18n::Translator::default();
        for tmp in uploaded {
            match self.save_temporary_file(env.store(), &tmp, &t) {
                Ok(id) => {
                    let viewable = assets::File::by_id(env.store(), id).is_some_and(|f| f.can_view(env.store()));
                    if id != 0 && viewable && !self.items.contains(&id) {
                        self.items.push(id);
                    }
                }
                Err(error) => {
                    self.upload_errors.push(error);
                    break;
                }
            }
        }
        self.form_field.value = if self.items.is_empty() {
            PhpValue::Null
        } else {
            PhpValue::assoc(vec![("Files", PhpValue::list(self.items.iter().copied().map(PhpValue::Int).collect()))])
        };
    }
    fn saves_relation(&self, record: &framework::orm::data_object::DataObject) -> bool {
        framework::forms::multi_select_field::relation_list(record, &self.get_name()).is_some()
            || framework::orm::data_object_schema::DataObjectSchema::has_many_component(record.class(), &self.get_name()).is_some()
    }
    /// UploadField::validate(): the number of files and their extensions (File.allowed_extensions without '')
    fn validate(&self, t: &framework::view::i18n::Translator) -> framework::forms::validation::ValidationResult {
        let mut result = framework::forms::validation::ValidationResult::new();
        let name = self.get_name();
        for error in &self.upload_errors {
            result.add_error(error, "error");
        }
        // Validate file count
        if let Some(max) = self.allowed_max_file_number.filter(|m| *m != 0) {
            if self.items.len() as i64 > max {
                let message = t.t(&format!("{UPLOAD_FIELD}.ErrorMaxFilesReached"), "You can only upload {count} file.|You can only upload {count} files.", &[("count", max.to_string())]);
                result.add_field_error(&name, &message, "error");
            }
        }
        // Validate file extensions
        let mut invalid: Vec<String> = vec![];
        if let Some(env) = &self.context.env {
            for id in &self.items {
                let Some(file) = assets::File::by_id(env.store(), *id) else { continue };
                let ext = assets::file::get_file_extension(file.name.as_deref().unwrap_or("")).to_lowercase();
                if !assets::file::ALLOWED_EXTENSIONS.iter().any(|e| !e.is_empty() && *e == ext) && !invalid.contains(&ext) {
                    invalid.push(ext);
                }
            }
        }
        for ext in invalid {
            let message = t.t(&format!("{}.INVALIDEXTENSION_SHORT_EXT", assets::file::CLASS), "Extension '{extension}' is not allowed", &[("extension", ext)]);
            result.add_field_error(&name, &message, "error");
        }
        result.combine_and(&form_field::validate(self, t));
        result
    }
    /// UploadField::Type()
    fn type_(&self) -> Option<String> {
        Some("entwine-uploadfield uploadfield".into())
    }
    /// UploadField::getAttributes()
    /// UploadField::performReadonlyTransformation(): a readonly clone
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }
    /// UploadField::performDisabledTransformation(): a disabled clone
    fn perform_disabled_transformation(&self) -> FieldRc {
        let clone = self.clone_field();
        clone.borrow_mut().set_disabled(true);
        clone
    }
    fn get_attributes(&self) -> PhpValue {
        let attributes = PhpValue::assoc(vec![
            ("class", PhpValue::Str(self.extra_class())),
            ("type", PhpValue::str("file")),
            ("multiple", PhpValue::Bool(self.get_is_multi_upload())),
            ("id", PhpValue::Str(self.id())),
        ]);
        attributes.merge(&self.base().attributes)
    }
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        // the posted files (setValue() of a submission) are encoded here, where the engine is known
        self.encode(&self.items, r.engine);
        let items: Vec<Value> = self.items.iter().map(|id| ArrayData::new(vec![("ID", Value::Int(*id))]).value()).collect();
        props.insert("Items".into(), Value::List(std::rc::Rc::new(items)));
        form_field::field(self, r, props)
    }
    /// UploadField::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_data_defaults(self);
        let mut data = defaults.get("data").cloned().unwrap_or_else(PhpValue::arr);
        let upload_link = form_field::link(self, Some("upload"));
        data.set(
            "endpoints",
            PhpValue::assoc(vec![(
                "createFile",
                PhpValue::assoc(vec![
                    ("url", PhpValue::Str(upload_link)),
                    ("method", PhpValue::str("post")),
                    ("payloadFormat", PhpValue::str("urlencoded")),
                ]),
            )]),
        );
        data.set("maxFilesize", self.max_filesize_mb());
        data.set("maxFiles", self.get_allowed_max_file_number());
        data.set("maxParallelUploads", PhpValue::Int(self.max_parallel_uploads));
        data.set("multi", PhpValue::Bool(self.get_is_multi_upload()));
        data.set("parentid", PhpValue::Int(self.context.folder_id));
        data.set("canUpload", PhpValue::Bool(self.upload_enabled));
        data.set("canAttach", PhpValue::Bool(self.attach_enabled));
        defaults.set("data", data);
        defaults
    }
    /// UploadField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut state = form_field::get_schema_state_defaults(self);
        let mut data = state.get("data").cloned().unwrap_or_else(PhpValue::arr);
        data.set("files", PhpValue::list(self.get_encoded_items()));
        state.set("data", data);
        let value = self.get_formatted_value();
        state.set("value", if value.truthy() { value } else { PhpValue::assoc(vec![("Files", PhpValue::arr())]) });
        state
    }
}
