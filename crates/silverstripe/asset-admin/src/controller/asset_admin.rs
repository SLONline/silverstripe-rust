//! `SilverStripe\AssetAdmin\Controller\AssetAdmin` (asset-admin/code/Controller/AssetAdmin.php) – the Files section.

use std::rc::Rc;

use admin::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
use admin::admin_root_controller::json_response;
use admin::left_and_main::LeftAndMain;
use admin::modal_controller;
use assets::File;
use framework::control::Response;
use framework::json::{obj, Json};
use framework::orm::data_object::DataObject;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::dbfield::{date_method, parse_date};
use framework::view::render::Renderer;

use crate::controller::asset_admin_open::{ActionError, ASSET_ADMIN_OPEN};

/// The PHP class name of AssetAdmin.
pub const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";

/// AssetAdmin.page_length
pub fn page_length() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\AssetAdmin\\Controller\\AssetAdmin").get_int("page_length").unwrap_or(0)
}
/// AssetAdmin.bust_cache
pub const BUST_CACHE: bool = true;
/// ImageEditor.backup_original_by_default
pub const BACKUP_ORIGINAL_BY_DEFAULT: bool = true;
/// AssetAdmin.image_retry_min / image_retry_max / image_retry_failure_expiry
pub const IMAGE_RETRY: (i64, i64, i64) = (0, 0, 300);
/// Upload_Validator::getAllowedMaxFileSize() in MB: PHP `upload_max_filesize = 48M`
pub const MAX_FILESIZE_MB: i64 = 48;

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: ASSET_ADMIN,
    parent: ASSET_ADMIN_OPEN,
    url_segment: Some("assets"),
    url_rule: "/$Action/$ID",
    menu_title: Some("Files"),
    menu_icon_class: Some("font-icon-image"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_AssetAdmin"]),
    ignore_menuitem: false,
    model_class: Some("SilverStripe\\Assets\\Folder"),
    allowed_actions: &[
        "legacyRedirectForEditView", "folderCreateForm", "fileEditForm", "fileHistoryForm", "fileInsertForm", "fileEditorLinkForm",
        "schema", "fileSelectForm", "fileSearchForm", "moveForm", "apiCreateFile", "apiDelete", "apiEditImage", "apiHistory",
        "apiReadDescendantCounts", "apiReadLiveOwnerCounts", "apiReadUsage", "apiMove", "apiPublish", "apiUnpublish", "apiUploadFile",
    ],
    url_handlers: &[("EditForm/field/File/item/$FileID/$Action", "legacyRedirectForEditView"), ("show/$FolderID/edit/$FileID", "index"), ("GET api/history", "apiHistory"), ("GET api/readDescendantCounts", "apiReadDescendantCounts"), ("GET api/readLiveOwnerCounts", "apiReadLiveOwnerCounts"), ("GET api/readUsage/$ID!", "apiReadUsage"), ("POST api/delete", "apiDelete"), ("POST api/createFile", "apiCreateFile"), ("POST api/editImage", "apiEditImage"), ("POST api/move", "apiMove"), ("POST api/publish", "apiPublish"), ("POST api/unpublish", "apiUnpublish"), ("POST api/uploadFile", "apiUploadFile")],
    form_methods: &["fileEditForm", "folderCreateForm", "fileInsertForm", "fileEditorLinkForm", "fileSelectForm", "moveForm", "fileHistoryForm", "fileSearchForm"],
    schema_form: Some(schema_form),
    form_submit: Some(form_submit),
    sub_url_handler: Some(sub_url_handler),
    action: Some(action),
    client_config: Some(client_config),
    base_css_classes: Some(base_css_classes),
    preview_panel_base: Some(ASSET_ADMIN),
    lookup: Some(lookup),
    ..AdminClass::BASE
};

/// AssetAdmin::breadcrumbs() returns null
fn lookup(
    _c: &std::rc::Rc<admin::left_and_main::LeftAndMain>,
    name: &str,
    _args: &[framework::view::value::Value],
    _r: &framework::view::render::Renderer,
) -> Option<framework::view::value::Value> {
    match name {
        "breadcrumbs" => Some(framework::view::value::Value::Null),
        _ => None,
    }
}

/// AssetAdmin::baseCSSClasses(): no class namespace
fn base_css_classes(_class: &'static AdminClass) -> String {
    "AssetAdmin LeftAndMain".into()
}

fn endpoint(base: &str, action: &str, method: &str, format_key: &str, format: &str) -> Json {
    obj([
        ("url", framework::control::join_links(&[base, &format!("api/{action}")]).into()),
        ("method", method.into()),
        (format_key, format.into()),
    ])
}

/// AssetAdmin::getClientConfig() (ArrayLib::array_merge_recursive)
fn client_config(class: &'static AdminClass, _req: &AdminRequest, config: &mut Json) {
    let base = class.link("");
    let mut endpoints = config.get("endpoints").cloned().unwrap_or(Json::map());
    for (action, method, key, format) in [
        ("createFile", "post", "payloadFormat", "urlencoded"),
        ("delete", "post", "payloadFormat", "json"),
        ("editImage", "post", "payloadFormat", "json"),
        ("history", "get", "responseFormat", "json"),
        ("move", "post", "payloadFormat", "json"),
        ("publish", "post", "payloadFormat", "json"),
        ("readDescendantCounts", "get", "responseFormat", "json"),
        ("readLiveOwnerCounts", "get", "responseFormat", "json"),
        ("readUsage", "get", "responseFormat", "json"),
        ("unpublish", "post", "payloadFormat", "json"),
        ("uploadFile", "post", "payloadFormat", "urlencoded"),
    ] {
        endpoints.set(action, endpoint(&base, action, method, key, format));
    }
    let schema = |name: &str| obj([("schemaUrl", class.link(&format!("schema/{name}")).into())]);
    // Upload_Validator::getAllowedExtensions(): File.allowed_extensions without the empty one
    let accepted: Vec<String> = assets::file::ALLOWED_EXTENSIONS.iter().filter(|e| !e.is_empty()).map(|e| if e.starts_with('.') { e.to_string() } else { format!(".{e}") }).collect();
    config.merge_recursive(obj([
        ("reactRouter", true.into()),
        ("bustCache", BUST_CACHE.into()),
        ("backupOriginalByDefault", BACKUP_ORIGINAL_BY_DEFAULT.into()),
        ("endpoints", endpoints),
        ("limit", Json::Int(page_length())),
        ("imageRetry", obj([("minRetry", Json::Int(IMAGE_RETRY.0)), ("maxRetry", Json::Int(IMAGE_RETRY.1)), ("expiry", Json::Int(IMAGE_RETRY.2))])),
        // File has the Versioned extension
        ("filesAreVersioned", true.into()),
        (
            "form",
            obj([
                ("fileEditForm", schema("fileEditForm")),
                ("fileInsertForm", schema("fileInsertForm")),
                ("remoteEditForm", obj([("schemaUrl", modal_controller::CLASS.link("remoteEditFormSchema").into())])),
                ("remoteCreateForm", obj([("schemaUrl", modal_controller::CLASS.link("schema/remoteCreateForm").into())])),
                ("fileSelectForm", schema("fileSelectForm")),
                ("fileHistoryForm", schema("fileHistoryForm")),
                ("fileSearchForm", schema("fileSearchForm")),
                ("folderCreateForm", schema("folderCreateForm")),
                ("fileEditorLinkForm", schema("fileEditorLinkForm")),
                ("moveForm", schema("moveForm")),
            ]),
        ),
        (
            "dropzoneOptions",
            obj([("maxFilesize", Json::Int(MAX_FILESIZE_MB)), ("filesizeBase", Json::Int(1024)), ("acceptedFiles", accepted.join(",").into())]),
        ),
        // FileArchiveExtension is not installed
        // class_exists(FileArchiveExtension::class) && File::singleton()->isArchiveFieldEnabled()
        ("archiveFiles", versioned_admin::extensions::file_archive_extension::is_archive_field_enabled().into()),
    ]));
}

/// AssetAdmin::providePermissions()
pub fn provide_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    vec![admin::left_and_main::section_permission(e, &CLASS, "CMS_ACCESS_AssetAdmin", None, 0)]
}

/// File::providePermissions() (silverstripe/assets)
pub fn file_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    vec![framework::security::permission::PermissionDef::new(
        "FILE_EDIT_ALL",
        e.t("SilverStripe\\Assets\\File.EDIT_ALL_DESCRIPTION", "Edit any file", &[]),
        e.t("SilverStripe\\Security\\Permission.CONTENT_CATEGORY", "Content permissions", &[]),
        Some(e.t("SilverStripe\\Assets\\File.EDIT_ALL_HELP", "Edit any file on the site, even if restricted", &[])),
        -100,
    )]
}

/// UploadField.thumbnail_width / thumbnail_height (the small thumbnail)
pub const UPLOAD_FIELD_THUMBNAIL: (i64, i64) = (60, 60);
/// AssetAdmin.thumbnail_width / thumbnail_height
pub const THUMBNAIL: (i64, i64) = (352, 264);

/// AssetAdmin::getMinimalistObjectFromData($file, $thumbnailLinks = true): the file as the React file
/// components read it (`env`: the data store of the request)
pub fn get_minimalist_object_from_data(
    env: std::rc::Rc<dyn assets::FileEnv>,
    file: assets::File,
    e: &framework::view::Engine,
) -> framework::php_serialize::PhpValue {
    use assets::image_manipulation::FileData;
    use framework::php_serialize::PhpValue;

    let store = env.store();
    let data = FileData::new(file.clone(), env.clone());
    let (published, modified, draft) = file.versioned_state(store);
    let opt = |s: &Option<String>| s.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null);
    let extension = file.extension();
    let mut object = PhpValue::assoc(vec![
        ("id", PhpValue::Int(file.id)),
        ("parent", PhpValue::Null),
        ("title", opt(&file.title)),
        // Broken file check
        // (Folder::exists(): isInDB())
        ("exists", PhpValue::Bool(if file.is_folder() { file.id > 0 } else { data.file_exists() })),
        (
            "category",
            if file.class_name == assets::folder::CLASS {
                PhpValue::str("folder")
            } else {
                assets::get_app_category(&extension).map(PhpValue::str).unwrap_or(PhpValue::Bool(false))
            },
        ),
        ("extension", PhpValue::Str(extension.clone())),
        // DBFile::getAbsoluteSize(): 0 without the file
        ("size", PhpValue::Int(data.absolute_size().unwrap_or(0) as i64)),
        ("published", PhpValue::Bool(published)),
        ("modified", PhpValue::Bool(modified)),
        ("draft", PhpValue::Bool(draft)),
        ("hasRestrictedAccess", PhpValue::Bool(file.has_restricted_access(store))),
        // File::isTrackedFormUpload(): no extension sets it
        ("isTrackedFormUpload", PhpValue::Bool(false)),
        (
            "visibility",
            match data.visibility() {
                Some(assets::Visibility::Public) => PhpValue::str("public"),
                Some(assets::Visibility::Protected) => PhpValue::str("protected"),
                None => PhpValue::Null,
            },
        ),
    ]);

    // `$file->Parent()` is an object (an empty Folder without a parent)
    let parent = assets::File::by_id(store, file.parent_id);
    object.set(
        "parent",
        PhpValue::assoc(vec![
            ("id", PhpValue::Int(parent.as_ref().map_or(0, |p| p.id))),
            ("title", parent.as_ref().map_or(PhpValue::Null, |p| opt(&p.title))),
            ("filename", parent.as_ref().map_or(PhpValue::Null, |p| PhpValue::Str(p.folder_filename(store)))),
        ]),
    );

    if data.is_image() {
        // generateThumbnails($file, true)
        let generator = crate::model::thumbnail_generator::ThumbnailGenerator { generates: true, allows_animation: false };
        object.set("smallThumbnail", generator.generate_thumbnail_link_data(&data, UPLOAD_FIELD_THUMBNAIL.0, UPLOAD_FIELD_THUMBNAIL.1));
        object.set("thumbnail", generator.generate_thumbnail_link_data(&data, THUMBNAIL.0, THUMBNAIL.1));
        // Save dimensions
        let (w, h) = data.dimensions();
        object.set("width", PhpValue::Int(w));
        object.set("height", PhpValue::Int(h));
    } else {
        // File::PreviewLink(): the icon, when the file can be viewed
        let icon = if file.is_folder() {
            // Folder::getIcon()
            Some(e.resource_url("vendor/silverstripe/framework/client/images/app_icons/folder_icon_large.png"))
        } else {
            assets::get_icon_for_extension(e, &extension)
        };
        let link = if file.can_view(store) { icon } else { None };
        object.set("thumbnail", link.map(PhpValue::Str).unwrap_or(PhpValue::Null));
    }
    object
}

/// AssetAdmin::getObjectFromData($file): getMinimalistObjectFromData() and the details of the file
pub fn get_object_from_data(lam: &LeftAndMain, file: File, e: &framework::view::Engine) -> PhpValue {
    let env: Rc<dyn assets::FileEnv> = Rc::new(crate::forms::AdminFileEnv(lam.st.clone()));
    let store = &lam.st.store;
    let mut object = get_minimalist_object_from_data(env, file.clone(), e);
    let opt = |s: &Option<String>| s.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null);
    // Slightly more accurate than bulk-usage lookup, but more expensive
    object.set("inUseCount", PhpValue::Int(file.find_owners_count(store)));
    object.set("created", opt(&file.created));
    object.set("lastUpdated", opt(&file.last_edited));
    object.set("owner", PhpValue::Null);
    let filename = file.get_filename(store);
    object.set(
        "type",
        if file.is_folder() { PhpValue::str("folder") } else { PhpValue::Str(assets::file::get_file_type(e, filename.as_deref().unwrap_or(""))) },
    );
    object.set("name", opt(&file.name));
    object.set("filename", opt(&filename));
    // File::getAbsoluteURL()
    let url = file.url_for(store, true).map(|u| framework::control::absolute_url(&lam.st.req.absolute_base_url(), &u));
    object.set("url", opt(&url));
    object.set("canEdit", PhpValue::Bool(file.can_edit(store)));
    object.set("canDelete", PhpValue::Bool(file.can_delete(store)));
    // `$file->Owner()` is an object (an empty Member without an owner)
    let owner_id = file.owner_id(store);
    let owner = store
        .prepared("SELECT \"ID\", \"FirstName\", \"Surname\" FROM \"Member\" WHERE \"ID\" = ?", &[PhpValue::Int(owner_id)])
        .ok()
        .and_then(|r| r.into_iter().next());
    let (id, title) = match owner {
        Some(row) => {
            let get = |i: usize| row.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            // Member::getName()
            let (first, surname) = (get(1), get(2));
            let name = if surname.truthy() {
                PhpValue::Str(format!("{} {}", first.to_php_string(), surname.to_php_string()).trim().to_string())
            } else {
                first
            };
            (get(0).to_int(), name)
        }
        None => (0, PhpValue::Null),
    };
    object.set("owner", PhpValue::assoc(vec![("id", PhpValue::Int(id)), ("title", title)]));
    object
}

/// AssetAdmin.max_history_entries
pub const MAX_HISTORY_ENTRIES: i64 = 100;

/// The AssetAdmin methods for its url_handlers
fn action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    match action.to_ascii_lowercase().as_str() {
        // Form::httpSubmission() of a GET request to the form's own URL (its method is POST)
        "filesearchform" => Some(admin::admin_root_controller::error_response_with_message(lam, r, 405, "This form requires a POST submission")),
        // `show/$FolderID/edit/$FileID`: the index, for React to unpack
        "index" => Some(admin::admin_root_controller::negotiate(lam, r)),
        // LeftAndMain::batchactions(): CMSBatchActionHandler for Folder (DeleteAssets)
        "batchactions" => Some(admin::cms_batch_action_handler::handle(
            lam,
            r.engine,
            crate::batch_action::delete_assets::ACTIONS,
            &params[1.min(params.len())..],
            check_security_token(lam),
        )),
        "legacyredirectforeditview" => Some(legacy_redirect_for_edit_view(lam, params.get(4).copied().unwrap_or(""))),
        "apihistory" => Some(match api_history(lam, r) {
            Ok(body) => json_response(200, body),
            Err(e) => e.response(lam, r),
        }),
        "apireaddescendantcounts" | "apireadliveownercounts" | "apireadusage" => {
            let res = match action.to_ascii_lowercase().as_str() {
                "apireaddescendantcounts" => api_read_descendant_counts(lam),
                "apireadliveownercounts" => api_read_live_owner_counts(lam, r),
                _ => api_read_usage(lam, params.get(2).copied().unwrap_or("")),
            };
            Some(match res {
                // jsonSuccess(200, $data)
                Ok(data) => json_response(200, data.encode_unescaped()),
                Err(e) => e.response(lam, r),
            })
        }
        "apieditimage" => Some(match api_edit_image(lam, r) {
            // jsonSuccess(200, $data)
            Ok(data) => json_response(200, php_to_json(&data).encode_unescaped()),
            Err(e) => e.response(lam, r),
        }),
        "apicreatefile" | "apiuploadfile" => {
            let res = if action.eq_ignore_ascii_case("apicreatefile") { api_create_file(lam, r) } else { api_upload_file(lam, r) };
            Some(match res {
                // a plain HTTPResponse of the JSON
                Ok(body) => Response { status: 200, headers: vec![("content-type", "application/json".into())], body },
                Err(e) => e.response(lam, r),
            })
        }
        "apidelete" | "apimove" | "apipublish" | "apiunpublish" => {
            let res = match action.to_ascii_lowercase().as_str() {
                "apidelete" => api_delete(lam),
                "apimove" => api_move(lam),
                "apipublish" => api_publish(lam, r),
                _ => api_unpublish(lam),
            };
            Some(match res {
                // jsonSuccess(204)
                Ok(()) => json_response(204, String::new()),
                Err(e) => e.response(lam, r),
            })
        }
        _ => None,
    }
}

/// SecurityToken::checkRequest(): the `X-SecurityID` header or the `SecurityID` request var
fn check_security_token(lam: &LeftAndMain) -> bool {
    let st = &lam.st;
    let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
    !st.security_id.is_empty() && token.as_deref() == Some(st.security_id.as_str())
}

/// AssetAdmin::getPostedJsonValue(): AdminController::getPostedJsonValue() (`json_decode()` of the body; a body
/// that is not a JSON array is a TypeError of array_key_exists()), and `ids` must be a non-empty array
fn get_posted_json_value(lam: &LeftAndMain, key: &str) -> Result<PhpValue, ActionError> {
    let value = admin::admin_controller::get_posted_json_value(&lam.st.http.body, key)
        .map_err(|_| ActionError::Fatal)?
        .ok_or(ActionError::Json(400))?;
    if key == "ids" && (!value.is_array() || value.values().is_empty()) {
        return Err(ActionError::Json(400));
    }
    Ok(value)
}

/// The ID a value of an `"ID" IN (…)` filter matches (MySQL casts a string to a number)
fn sql_id(v: &PhpValue) -> Option<i64> {
    match v {
        PhpValue::Int(i) => Some(*i),
        PhpValue::Bool(b) => Some(*b as i64),
        PhpValue::Float(f) if f.fract() == 0.0 => Some(*f as i64),
        PhpValue::Str(s) => {
            let t = s.trim_start();
            let end = t.char_indices().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')) || *c == '.' || *c == 'e' || *c == 'E').count();
            let f = t[..end].parse::<f64>().unwrap_or(0.0);
            (f.fract() == 0.0).then_some(f as i64)
        }
        _ => None,
    }
}

/// AssetAdmin::getFilesByIDs($ids, true, $missingFileErrorCode): the files of the IDs (in the table's order),
/// each of them viewable
fn get_files_by_ids(ds: &DataStore, ids: &PhpValue, include_folders: bool, missing_file_error_code: u16) -> Result<Vec<DataObject>, ActionError> {
    let values = ids.values();
    let mut wanted: Vec<i64> = values.iter().filter_map(sql_id).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut files = vec![];
    for id in wanted {
        if let Some(f) = File::by_id(ds, id) {
            files.push(f);
        }
    }
    if files.len() != values.len() {
        return Err(ActionError::Json(missing_file_error_code));
    }
    let mut out = vec![];
    for f in files {
        if !include_folders && f.is_folder() {
            continue;
        }
        if !f.can_view(ds) {
            return Err(ActionError::Json(403));
        }
        let obj = DataObject::get_by_id(ds, assets::FILE_CLASS, f.id).map_err(|_| ActionError::Fatal)?.ok_or(ActionError::Fatal)?;
        out.push((f, obj));
    }
    Ok(out.into_iter().map(|(_, o)| o).collect())
}

/// The File of a record
fn file_of(ds: &DataStore, obj: &DataObject) -> File {
    File::by_id(ds, obj.id()).unwrap_or_default()
}

/// AssetAdmin::apiDelete()
fn api_delete(lam: &Rc<LeftAndMain>) -> Result<(), ActionError> {
    if !check_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let ids = get_posted_json_value(lam, "ids")?;
    let mut files = get_files_by_ids(ds, &ids, true, 400)?;
    if files.iter().any(|f| !file_of(ds, f).can_delete(ds)) {
        return Err(ActionError::Json(403));
    }
    for file in &mut files {
        versioned::versioned::do_archive(ds, file).map_err(|_| ActionError::Fatal)?;
    }
    Ok(())
}

/// AssetAdmin::apiMove()
fn api_move(lam: &Rc<LeftAndMain>) -> Result<(), ActionError> {
    if !check_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let ids = get_posted_json_value(lam, "ids")?;
    let folder_id = get_posted_json_value(lam, "folderID")?;
    let mut folder = None;
    if !matches!(folder_id, PhpValue::Int(0)) {
        // getFileByID(int $id, true, 400): the int parameter takes an int, float, bool or numeric string
        let id = match &folder_id {
            PhpValue::Int(i) => *i,
            PhpValue::Float(f) => *f as i64,
            PhpValue::Bool(b) => *b as i64,
            PhpValue::Str(s) if folder_id.is_numeric() => PhpValue::str(s.trim()).to_int(),
            _ => return Err(ActionError::Fatal),
        };
        if id == 0 {
            return Err(ActionError::Json(400));
        }
        let f = File::by_id(ds, id).filter(|f| f.is_folder()).ok_or(ActionError::Json(400))?;
        if !f.can_view(ds) {
            return Err(ActionError::Json(403));
        }
        folder = Some(f);
    }
    let mut files = get_files_by_ids(ds, &ids, true, 400)?;
    if files.iter().any(|f| !file_of(ds, f).can_edit(ds)) {
        return Err(ActionError::Json(403));
    }
    for file in &mut files {
        file.set(ds, "ParentID", PhpValue::Int(folder.as_ref().map_or(0, |f| f.id)));
        file.write(ds).map_err(|_| ActionError::Fatal)?;
    }
    Ok(())
}

/// AssetAdmin::apiPublish(): publishRecursive() of the files (folders are left out)
fn api_publish(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<(), ActionError> {
    if !check_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let ids = get_posted_json_value(lam, "ids")?;
    let mut files = get_files_by_ids(ds, &ids, false, 400)?;
    // canPublish(): ADMIN or canEdit()
    if files.iter().any(|f| !file_of(ds, f).can_edit(ds)) {
        return Err(ActionError::Json(403));
    }
    for file in &mut files {
        versioned::recursive_publishable::publish_recursive(ds, file, &r.engine.i18n).map_err(|_| ActionError::Fatal)?;
    }
    Ok(())
}

/// AssetAdmin::apiUnpublish(): doUnpublish() of the files (folders are left out)
fn api_unpublish(lam: &Rc<LeftAndMain>) -> Result<(), ActionError> {
    if !check_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let ids = get_posted_json_value(lam, "ids")?;
    let mut files = get_files_by_ids(ds, &ids, false, 400)?;
    // canUnpublish(): ADMIN or canEdit()
    if files.iter().any(|f| !file_of(ds, f).can_edit(ds)) {
        return Err(ActionError::Json(403));
    }
    for file in &mut files {
        versioned::versioned::do_unpublish(ds, file).map_err(|_| ActionError::Fatal)?;
    }
    Ok(())
}

/// A decoded PHP array as Json (for jsonSuccess(), JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)
fn php_to_json(v: &PhpValue) -> Json {
    match v {
        PhpValue::Null => Json::Null,
        PhpValue::Bool(b) => Json::Bool(*b),
        PhpValue::Int(i) => Json::Int(*i),
        PhpValue::Float(f) => Json::Float(*f),
        PhpValue::Array(_) => {
            let entries = v.entries();
            let is_list = entries.iter().enumerate().all(|(i, (k, _))| *k == framework::php_serialize::Key::Int(i as i64));
            if is_list {
                Json::List(entries.iter().map(|(_, v)| php_to_json(v)).collect())
            } else {
                Json::Map(entries.iter().map(|(k, v)| (match k { framework::php_serialize::Key::Int(n) => n.to_string(), framework::php_serialize::Key::Str(s) => s.clone() }, php_to_json(v))).collect())
            }
        }
        other => Json::Str(other.to_php_string()),
    }
}

/// AdminController::getPostedJsonValue() without the requirement: null for an absent key
fn get_optional_posted_json_value(lam: &LeftAndMain, key: &str) -> Option<PhpValue> {
    let body = String::from_utf8_lossy(&lam.st.http.body);
    PhpValue::json_decode(&body).filter(|d| d.is_array()).and_then(|d| d.get(key).cloned())
}

/// AssetAdmin::apiEditImage(): ImageEditor::editImage() of the posted transforms; the edited file's
/// getObjectFromData() with `backupFilename`
fn api_edit_image(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<PhpValue, ActionError> {
    use crate::model::image_editor::{self, EditArgs, EditError};
    if !check_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let t = &r.engine.i18n;
    let file_id = get_posted_json_value(lam, "fileId")?;
    let flip = get_posted_json_value(lam, "flip")?;
    let rotate = get_posted_json_value(lam, "rotate")?;
    let crop = get_posted_json_value(lam, "crop")?;
    // Absent means "no resize"
    let resize = get_optional_posted_json_value(lam, "resize");
    // Absent falls back to ImageEditor's configured default
    let backup_original = get_optional_posted_json_value(lam, "backupOriginal");
    if matches!(file_id, PhpValue::Bool(_)) || !file_id.is_numeric() {
        return Err(ActionError::Json(400));
    }
    let file = File::by_id(ds, file_id.to_int()).ok_or(ActionError::Json(404))?;
    // The edit replaces the source's own bytes, so canView() is not enough
    if !file.can_edit(ds) {
        return Err(ActionError::Json(403));
    }
    // Permission to create the backup copy in the source's folder, needed only where one is written
    let member = lam.st.member.as_deref();
    if image_editor::will_backup_original(backup_original.as_ref()) {
        let folder = File::by_id(ds, file.parent_id).filter(|_| file.parent_id != 0);
        let can_create = member.is_some_and(|m| m.check(&[assets::EDIT_ALL])) || folder.as_ref().is_some_and(|p| p.can_edit(ds));
        if !can_create {
            return Err(ActionError::Json(403));
        }
    }
    // SVG uploads are plain File records, so they are excluded by the Image check
    let env: Rc<dyn assets::FileEnv> = Rc::new(crate::forms::AdminFileEnv(lam.st.clone()));
    let data = assets::image_manipulation::FileData::new(file.clone(), env);
    if file.class_name != assets::IMAGE_CLASS || !data.is_image() {
        return Err(ActionError::JsonMessage(422, t.t(&format!("{ASSET_ADMIN}.EDIT_IMAGE_NOT_RASTER"), "This file is not an editable raster image", &[])));
    }
    let source = DataObject::get_by_id(ds, assets::FILE_CLASS, file.id).map_err(|_| ActionError::Fatal)?.ok_or(ActionError::Fatal)?;
    let args = EditArgs { flip: Some(&flip), rotate: Some(&rotate), crop: Some(&crop), resize: resize.as_ref(), backup_original: backup_original.as_ref() };
    // Defence-in-depth behind the frontend, which already blocks a second submit while in flight
    let lock_key = format!("edit-{}-{}", member.map_or(0, |m| m.id), file.id);
    if !image_editor::acquire_lock(&lock_key) {
        return Err(ActionError::JsonMessage(409, t.t(&format!("{ASSET_ADMIN}.EDIT_IMAGE_IN_FLIGHT"), "An edit for this image is already being processed", &[])));
    }
    let result = image_editor::edit_image(ds, source, data.dimensions(), &args, t);
    image_editor::release_lock(&lock_key);
    let result = match result {
        Ok(result) => result,
        Err(EditError::Invalid(m)) => return Err(ActionError::JsonMessage(400, m)),
        Err(EditError::Runtime(m)) => return Err(ActionError::JsonMessage(422, m)),
        Err(EditError::Orm(_)) => return Err(ActionError::Fatal),
    };
    let edited = File::by_id(ds, result.image.id()).ok_or(ActionError::Fatal)?;
    let mut data = get_object_from_data(lam, edited, r.engine);
    // backupFilename is always present, null when no backup was written
    data.set("backupFilename", result.backup_filename.map(PhpValue::Str).unwrap_or(PhpValue::Null));
    Ok(data)
}

/// AssetAdmin::getUpload(): an Upload of File.allowed_extensions (without '')
fn get_upload() -> assets::upload::Upload {
    let mut validator = assets::upload_validator::UploadValidator::default();
    validator.set_allowed_extensions(&assets::file::ALLOWED_EXTENSIONS.iter().copied().filter(|e| !e.is_empty()).collect::<Vec<_>>());
    assets::upload::Upload::new(validator)
}

/// The CSRF check of the upload endpoints: the token is sent in the POST body, not the header
fn check_posted_security_token(lam: &LeftAndMain) -> bool {
    let token = lam.st.http.post_var("SecurityID").filter(|t| !t.is_empty() && t != "0");
    !lam.st.security_id.is_empty() && token.as_deref() == Some(lam.st.security_id.as_str())
}

/// AssetAdmin::apiCreateFile(): a new File (of the extension's class) of the posted `Upload` in the folder
/// `ParentID`, renamed on conflict; the JSON list of its getObjectFromData($file, false)
fn api_create_file(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<String, ActionError> {
    let ds = &lam.st.store;
    let t = &r.engine.i18n;
    let mut upload = get_upload();
    if !check_posted_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    // Check parent record: Folder::get()->byID() of a numeric, non-empty ParentID
    let parent = lam
        .st
        .http
        .post_var("ParentID")
        .filter(|p| PhpValue::str(p).truthy() && PhpValue::str(p).is_numeric())
        .and_then(|p| File::by_id(ds, PhpValue::str(p.trim()).to_int()))
        .filter(File::is_folder);
    // Upload::validate() of a missing file: a TypeError
    let tmp = lam.st.http.uploaded_file("Upload").ok_or(ActionError::Fatal)?;
    if !upload.validate(&tmp, t) {
        let message = upload.errors.first().cloned().unwrap_or_default();
        return Err(ActionError::JsonMessage(400, message));
    }
    let class = assets::upload::get_class_for_file_extension(assets::file::get_file_extension(&tmp.name));
    // File::canCreate(null, ['Parent' => $parent]): FILE_EDIT_ALL, or the parent can be edited
    let member = lam.st.member.as_deref();
    let can_create = member.is_some_and(|m| m.check(&[assets::EDIT_ALL])) || parent.as_ref().is_some_and(|p| p.can_edit(ds));
    if !can_create {
        return Err(ActionError::JsonMessage(403, t.t(&format!("{ASSET_ADMIN}.CreatePermissionDenied"), "You do not have permission to add files", &[])));
    }
    let folder = parent.as_ref().map(|p| p.folder_filename(ds)).unwrap_or_else(|| "/".into());
    match upload.load_into_file(ds, &tmp, Some(class), Some(&folder), t) {
        Ok(true) => {}
        Ok(false) => return Err(ActionError::JsonMessage(400, t.t(&format!("{ASSET_ADMIN}.LoadIntoFileFailed"), "Failed to load file", &[]))),
        Err(_) => return Err(ActionError::Fatal),
    }
    let mut file = upload.file.take().ok_or(ActionError::Fatal)?;
    file.set(ds, "ParentID", PhpValue::Int(parent.as_ref().map_or(0, |p| p.id)));
    file.write(ds).map_err(|_| ActionError::Fatal)?;
    let file = File::by_id(ds, file.id()).ok_or(ActionError::Fatal)?;
    let is_image = assets::image_manipulation::FileData::new(file.clone(), Rc::new(crate::forms::AdminFileEnv(lam.st.clone()))).is_image();
    let mut object = get_object_from_data(lam, file, r.engine);
    // $thumbnailLinks = false: the thumbnails are generated, without their links
    if is_image {
        object.remove("smallThumbnail");
        object.remove("thumbnail");
    }
    Ok(PhpValue::list(vec![object]).json_encode())
}

/// AssetAdmin::apiUploadFile(): stores the posted `Upload` as the new content of the file `ID` (in its folder,
/// named `Name` when the extension is the same, otherwise a free name), overwriting on conflict; the tuple
fn api_upload_file(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<String, ActionError> {
    let ds = &lam.st.store;
    let t = &r.engine.i18n;
    let mut upload = get_upload();
    if !check_posted_security_token(lam) {
        return Err(ActionError::Json(400));
    }
    let http = &lam.st.http;
    let invalid = || ActionError::JsonMessage(400, t.t(&format!("{ASSET_ADMIN}.INVALID_REQUEST"), "Invalid request", &[]));
    let id = http.post_var("ID").filter(|v| PhpValue::str(v).truthy());
    let mut tmp = http.uploaded_file("Upload").ok_or(ActionError::Fatal)?;
    let name = http.post_var("Name");
    let (Some(id), Some(name)) = (id, name) else { return Err(invalid()) };
    if !PhpValue::str(&tmp.name).truthy() {
        return Err(invalid());
    }
    // File::get()->byID()
    let file = sql_id(&PhpValue::str(&id))
        .and_then(|id| File::by_id(ds, id))
        .ok_or_else(|| ActionError::JsonMessage(404, t.t(&format!("{ASSET_ADMIN}.FILE_NOT_FOUND"), "File not found", &[])))?;
    let folder = match File::by_id(ds, file.parent_id).filter(|_| file.parent_id != 0) {
        Some(p) => p.folder_filename(ds),
        None => "/".into(),
    };
    // If extension is the same, attempt to reuse existing name
    if assets::file::get_file_extension(&tmp.name) == assets::file::get_file_extension(&name) {
        tmp.name = name;
    } else {
        // If we are allowing this upload to rename the underlying record, do a uniqueness check
        for candidate in assets::storage::default_asset_name_generator::DefaultAssetNameGenerator::new(&tmp.name) {
            if assets::upload::find(ds, &assets::file::join_paths(&[&folder, &candidate])).map_err(|_| ActionError::Fatal)?.is_none() {
                tmp.name = candidate;
                break;
            }
        }
    }
    if !upload.validate(&tmp, t) {
        let message = upload.errors.first().cloned().unwrap_or_default();
        return Err(ActionError::JsonMessage(400, message));
    }
    let tuple = upload.load(ds, &tmp, Some(&folder), true, t).map_err(|e| ActionError::JsonMessage(400, e))?;
    if upload.is_error() {
        return Err(ActionError::JsonMessage(400, upload.errors.join(" \n")));
    }
    // a false result: `$tuple['Filename']` of false
    let Some((filename, hash)) = tuple else { return Err(ActionError::Fatal) };
    let base = filename.rsplit('/').next().unwrap_or("").to_string();
    Ok(PhpValue::assoc(vec![("Filename", PhpValue::Str(filename)), ("Variant", PhpValue::str("")), ("Hash", PhpValue::Str(hash)), ("Name", PhpValue::Str(base))]).json_encode())
}

/// AssetAdminOpen::getQueryStringValue($request, 'ids'): an array (`ids[]=` / `ids[k]=`) of digit strings, each
/// above 0
fn query_string_ids(lam: &LeftAndMain) -> Result<Vec<String>, ActionError> {
    let mut ids: Option<Vec<(String, String)>> = None;
    let mut is_string = false;
    for (k, v) in framework::control::parse_query_pairs(lam.st.req.query.as_deref().unwrap_or("")) {
        match k.split_once('[') {
            Some(("ids", rest)) => {
                if is_string {
                    ids = None;
                    is_string = false;
                }
                let list = ids.get_or_insert_with(Vec::new);
                let sub = rest.split(']').next().unwrap_or("").to_string();
                if sub.is_empty() {
                    let next = list.iter().filter_map(|(k, _)| k.parse::<i64>().ok()).max().map_or(0, |m| m + 1);
                    list.push((next.to_string(), v));
                } else if let Some(e) = list.iter_mut().find(|(k, _)| *k == sub) {
                    e.1 = v;
                } else {
                    list.push((sub, v));
                }
            }
            // a string replaces an earlier array
            // a string replaces an earlier array (and is not an array)
            None if k == "ids" => {
                ids = Some(vec![]);
                is_string = true;
            }
            _ => {}
        }
    }
    let ids = ids.ok_or(ActionError::Json(404))?;
    if is_string {
        return Err(ActionError::Json(404));
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if ids.iter().any(|(_, v)| !digits(v) || PhpValue::str(v).to_int() <= 0) {
        return Err(ActionError::Json(404));
    }
    Ok(ids.into_iter().map(|(_, v)| v).collect())
}

/// AssetAdminOpen::getFileByID($id, false, 404) of a draft File
fn get_file_by_id(ds: &DataStore, id: i64) -> Result<File, ActionError> {
    if id == 0 {
        return Err(ActionError::Json(404));
    }
    let file = File::by_id_in(ds, Stage::Draft, id).ok_or(ActionError::Json(404))?;
    if !file.can_view(ds) {
        return Err(ActionError::Json(403));
    }
    Ok(file)
}

/// The IDs of the draft files of some parents (`File::get()->filter('ParentID', $ids)->column('ID')`)
fn child_ids(ds: &DataStore, parents: &[i64], folders_only: bool) -> Vec<i64> {
    if parents.is_empty() {
        return vec![];
    }
    let marks = vec!["?"; parents.len()].join(", ");
    let class = if folders_only { format!(" AND \"ClassName\" IN ('{}')", assets::FOLDER_CLASS.replace('\\', "\\\\")) } else { String::new() };
    let params: Vec<PhpValue> = parents.iter().map(|i| PhpValue::Int(*i)).collect();
    ds.prepared(&format!("SELECT \"ID\" FROM \"File\" WHERE \"ParentID\" IN ({marks}){class}"), &params)
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
        .collect()
}

/// AssetAdminFile::getDescendantFileCount()
fn descendant_file_count(ds: &DataStore, folder_id: i64) -> i64 {
    // getDescendantFileIDs([$ID]) (max depth 10)
    let mut ids = vec![folder_id];
    let mut level = vec![folder_id];
    for _ in 0..10 {
        level = child_ids(ds, &level, false);
        if level.is_empty() {
            break;
        }
        ids.extend(&level);
    }
    let marks = vec!["?"; ids.len()].join(", ");
    let mut params: Vec<PhpValue> = ids.iter().map(|i| PhpValue::Int(*i)).collect();
    params.push(PhpValue::str(assets::FOLDER_CLASS));
    ds.prepared(&format!("SELECT COUNT(*) FROM \"File\" WHERE \"ID\" IN ({marks}) AND \"ClassName\" != ?"), &params)
        .ok()
        .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
        .unwrap_or(0)
}

/// AssetAdminFile::getFilesInUse()->count(): for a folder, the file links of the files in it and its
/// subfolders (nestedFolderIDs, max depth 5); an empty list for a file
fn files_in_use_count(ds: &DataStore, file: &File) -> i64 {
    if !file.is_folder() {
        return 0;
    }
    let mut parents = vec![file.id];
    let mut level = vec![file.id];
    for _ in 0..5 {
        level = child_ids(ds, &level, true);
        if level.is_empty() {
            break;
        }
        parents.extend(&level);
    }
    let marks = vec!["?"; parents.len()].join(", ");
    let params: Vec<PhpValue> = parents.iter().map(|i| PhpValue::Int(*i)).collect();
    ds.prepared(
        &format!("SELECT COUNT(*) FROM \"File\" INNER JOIN \"FileLink\" ON \"File\".\"ID\" = \"FileLink\".\"LinkedID\" WHERE \"File\".\"ParentID\" IN ({marks})"),
        &params,
    )
    .ok()
    .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
    .unwrap_or(0)
}

/// AssetAdmin::apiReadDescendantCounts()
fn api_read_descendant_counts(lam: &Rc<LeftAndMain>) -> Result<Json, ActionError> {
    let ds = &lam.st.store;
    let mut data = vec![];
    for id in query_string_ids(lam)? {
        let id = PhpValue::str(&id).to_int();
        let file = get_file_by_id(ds, id)?;
        let (count, kind) = if file.is_folder() { (descendant_file_count(ds, id), "folder") } else { (0, "file") };
        data.push(obj([("id", id.into()), ("type", kind.into()), ("count", count.into())]));
    }
    Ok(Json::List(data))
}

/// AssetAdmin::apiReadLiveOwnerCounts()
fn api_read_live_owner_counts(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<Json, ActionError> {
    let ds = &lam.st.store;
    let ids = query_string_ids(lam)?;
    let files = get_files_by_ids(ds, &PhpValue::list(ids.iter().map(|i| PhpValue::str(i)).collect()), true, 404)?;
    let mut data = vec![];
    if !files.is_empty() {
        // Versioned::get_by_stage(File::class, LIVE)->filter(['ID' => $fileIDs]) (default sort Name)
        let marks = vec!["?"; files.len()].join(", ");
        let params: Vec<PhpValue> = files.iter().map(|f| PhpValue::Int(f.id())).collect();
        let rows = ds.prepared(&format!("SELECT \"ID\", \"Title\" FROM \"File_Live\" WHERE \"ID\" IN ({marks}) ORDER BY \"Name\" ASC"), &params).unwrap_or_default();
        for row in rows {
            let id = row.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            let title = row.get(1).map(|(_, v)| v.to_php_string()).unwrap_or_default();
            // findOwners(false): the direct owners, the FileLinks of the file (File owned_by BackLinks)
            let count = ds
                .prepared("SELECT COUNT(*) FROM \"FileLink\" WHERE \"LinkedID\" = ?", &[PhpValue::Int(id)])
                .ok()
                .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
                .unwrap_or(0);
            let message = r.engine.t(
                &format!("{ASSET_ADMIN}.OWNER_WARNING"),
                "File \"{file}\" is used in {count} place|File \"{file}\" is used in {count} places.",
                &[("file", title), ("count", count.to_string())],
            );
            data.push(obj([("id", id.into()), ("count", count.into()), ("message", message.into())]));
        }
    }
    Ok(Json::List(data))
}

/// AssetAdmin::apiReadUsage()
fn api_read_usage(lam: &Rc<LeftAndMain>, id: &str) -> Result<Json, ActionError> {
    let ds = &lam.st.store;
    // (int) $request->param('ID')
    let file = get_file_by_id(ds, PhpValue::str(id).to_int())?;
    Ok(obj([("count", files_in_use_count(ds, &file).into())]))
}

/// is_numeric()
fn is_numeric(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']).trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    !t.is_empty() && t.parse::<f64>().is_ok_and(f64::is_finite) && !t.contains(['x', 'X', 'n', 'N', 'i', 'I'])
}

/// AssetAdmin::apiHistory()
fn api_history(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<String, ActionError> {
    let file_id = lam.st.get_var("fileId").unwrap_or_default();
    if file_id.is_empty() || file_id == "0" || !is_numeric(&file_id) {
        return Err(ActionError::Json(400));
    }
    let ds = &lam.st.store;
    let id = file_id.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0);
    let file = File::by_id_in(ds, Stage::Draft, id).ok_or(ActionError::Json(404))?;
    if !file.can_view_in(ds, Stage::Draft) {
        return Err(ActionError::Json(403));
    }
    // Versioned::get_all_versions($class, $fileId)->limit(max_history_entries)->sort('Version', 'DESC')
    let mut versions = versioned::versioned::get_all_versions(ds, &file.class_name, file.id).unwrap_or_default();
    versions.sort_by_key(|v| std::cmp::Reverse(v.get_field("Version").to_int()));
    versions.truncate(MAX_HISTORY_ENTRIES as usize);
    let col = |row: &DataObject, k: &str| row.get_field(k);
    let opt = |row: &DataObject, k: &str| Some(col(row, k)).filter(|v| !v.is_null()).map(|v| v.to_php_string());
    // the next older version of each version
    let numbers: Vec<i64> = versions.iter().map(|v| col(v, "Version").to_int()).collect();
    let older = |v: i64| numbers.iter().position(|n| *n == v).and_then(|i| numbers.get(i + 1)).copied();
    let live = version_number(ds, "File_Live", file.id);
    let draft = version_number(ds, "File", file.id);
    let can_view_non_live = lam.st.member.as_deref().is_some_and(|m| m.check(versioned::versioned::NON_LIVE_PERMISSIONS));
    let mut authors: Vec<(i64, Option<String>)> = vec![];
    let mut output = vec![];
    for row in &versions {
        let version = col(row, "Version").to_int();
        let record = File {
            id: file.id,
            class_name: opt(row, "ClassName").unwrap_or_default(),
            name: opt(row, "Name"),
            title: opt(row, "Title"),
            filename: opt(row, "FileFilename"),
            hash: opt(row, "FileHash"),
            parent_id: col(row, "ParentID").to_int(),
            can_view_type: opt(row, "CanViewType"),
            can_edit_type: opt(row, "CanEditType"),
            version,
            ..Default::default()
        };
        let author_id = col(row, "AuthorID").to_int();
        let author = if author_id != 0 {
            if !authors.iter().any(|(id, _)| *id == author_id) {
                authors.push((author_id, member_name(ds, author_id)));
            }
            authors.iter().find(|(id, _)| *id == author_id).and_then(|(_, n)| n.clone())
        } else {
            None
        };
        // Versioned::canViewVersioned(): the live version, synchronised stages or the non-live permissions
        let versioned_ok = live == version || draft == live || can_view_non_live;
        let checked = File { version: if versioned_ok { live } else { -1 }, ..record.clone() };
        if !checked.can_view_in(ds, Stage::Draft) {
            continue;
        }
        let summary = match older(version) {
            Some(to) => {
                let s = humanized_changes(&record, versions.iter().find(|v| col(v, "Version").to_int() == to), r);
                if s.is_empty() {
                    r.engine.translate(&format!("{ASSET_ADMIN}.SAVEDFILE"), "Saved file")
                } else {
                    s
                }
            }
            None => r.engine.translate(&format!("{ASSET_ADMIN}.UPLOADEDFILE"), "Uploaded file"),
        };
        let last_edited = opt(row, "LastEdited").as_deref().and_then(parse_date);
        let date = |m: &str| last_edited.and_then(|d| date_method(&d, true, m, &[], r)).map(|v| Json::from(v.raw(r))).unwrap_or(Json::Null);
        output.push(obj([
            ("versionid", Json::Int(version)),
            ("date_ago", date("ago")),
            ("date_formatted", date("nice")),
            ("status", if col(row, "WasPublished").to_int() != 0 { r.engine.translate(&format!("{ASSET_ADMIN}.PUBLISHED"), "Published") } else { String::new() }.into()),
            ("author", author.unwrap_or_else(|| r.engine.translate(&format!("{ASSET_ADMIN}.UNKNOWN"), "Unknown")).into()),
            ("summary", summary.into()),
        ]));
    }
    Ok(Json::List(output).encode())
}

/// Versioned::get_versionnumber_by_stage()
fn version_number(ds: &DataStore, table: &str, id: i64) -> i64 {
    ds.prepared(&format!("SELECT \"Version\" FROM \"{table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(id)])
        .ok()
        .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
        .unwrap_or(0)
}

/// Member::getName() of a member ID (None when there is no such member)
fn member_name(ds: &DataStore, id: i64) -> Option<String> {
    let rows = ds.prepared("SELECT \"FirstName\", \"Surname\" FROM \"Member\" WHERE \"ID\" = ?", &[PhpValue::Int(id)]).ok()?;
    let row = rows.first()?;
    let get = |i: usize| row.get(i).map(|(_, v)| if v.is_null() { String::new() } else { v.to_php_string() }).unwrap_or_default();
    let (first, surname) = (get(0), get(1));
    Some(if surname.is_empty() { first } else { format!("{first} {surname}").trim().to_string() })
}

/// AssetAdminFile::humanizedChanges($from, $to) of a version (`$from`) and the version before it (`$to`): the
/// changed ParentID, Title and Name (DataDifferencer::changedFieldNames() in toMap() order)
fn humanized_changes(from: &File, to: Option<&DataObject>, r: &Renderer) -> String {
    let Some(to) = to else { return String::new() };
    let to_val = |k: &str| Some(to.get_field(k)).filter(|v| !v.is_null()).map(|v| v.to_php_string()).unwrap_or_default();
    let mut out = vec![];
    // the record's fields in toMap() order: Name, Title, ParentID
    if from.name.clone().unwrap_or_default() != to_val("Name") {
        out.push(r.engine.translate("SilverStripe\\AssetAdmin\\Controller\\AssetAdminFile.RENAMEDFILE", "Renamed file to ") + from.filename.as_deref().unwrap_or(""));
    }
    if from.title.clone().unwrap_or_default() != to_val("Title") {
        out.push(r.engine.translate("SilverStripe\\AssetAdmin\\Controller\\AssetAdminFile.RENAMEDTITLE", "Updated title to ") + from.title.as_deref().unwrap_or(""));
    }
    if from.parent_id.to_string() != to_val("ParentID") {
        out.push(r.engine.translate("SilverStripe\\AssetAdmin\\Controller\\AssetAdminFile.MOVEDFOLDER", "Moved file"));
    }
    out.join(", ")
}

/// FormSchemaController::schema() of the forms AssetAdmin builds: `getFileEditForm($itemID)`,
/// `getFolderCreateForm($itemID)`
fn schema_form(lam: &Rc<LeftAndMain>, form_name: &str, item_id: Option<&str>, r: &Renderer) -> Result<Rc<framework::forms::form::Form>, Response> {
    // `if ($itemID)`: a falsy ID ("" or "0") calls the method without it
    let item_id = item_id.filter(|i| !i.is_empty() && *i != "0");
    if form_name.eq_ignore_ascii_case("folderCreateForm") {
        // getFolderCreateForm($parentId = 0)
        return Ok(get_folder_create_form(lam, item_id.map(PhpValue::str).unwrap_or(PhpValue::Int(0)), r));
    }
    use crate::forms::asset_form_factory::{TYPE_INSERT_LINK, TYPE_INSERT_MEDIA, TYPE_SELECT};
    if form_name.eq_ignore_ascii_case("fileHistoryForm") {
        // AssetAdmin::schema(): getFileHistoryForm(['RecordID' => $ItemID, 'RecordVersion' => $OtherItemID]) of the
        // URL's params (`schema/$FormName/$ItemID/$OtherItemID`)
        let url = lam.st.req.url.clone();
        let parts: Vec<&str> = url.trim_matches('/').split('/').collect();
        let at = parts.iter().position(|p| p.eq_ignore_ascii_case("schema")).map_or(parts.len(), |i| i + 2);
        let item = parts.get(at).copied().filter(|p| !p.is_empty());
        let version = parts.get(at + 1).copied().filter(|p| !p.is_empty());
        return get_file_history_form(lam, item, version, r);
    }
    if form_name.eq_ignore_ascii_case("fileSearchForm") {
        // getFileSearchform(): fileSearchForm() (the item ID is not used)
        return Ok(get_file_search_form(lam, r));
    }
    if form_name.eq_ignore_ascii_case("moveForm") {
        // getMoveForm(): the request's ItemID param
        return Ok(get_move_form(lam, item_id, r));
    }
    // getFileEditForm() and the others without the ID argument are an ArgumentCountError
    let Some(id) = item_id else { return Err(admin::admin_root_controller::exception_response(&lam.st)) };
    match form_name.to_ascii_lowercase().as_str() {
        "fileinsertform" => get_abstract_file_form(lam, id, "fileInsertForm", TYPE_INSERT_MEDIA, r),
        // getFileEditorLinkForm(): the insert form, named fileInsertForm
        "fileeditorlinkform" => get_abstract_file_form(lam, id, "fileInsertForm", TYPE_INSERT_LINK, r),
        "fileselectform" => get_abstract_file_form(lam, id, "fileSelectForm", TYPE_SELECT, r),
        _ => get_file_edit_form(lam, id, r),
    }
}

/// AssetAdmin::getFolderCreateForm($parentId): the FolderCreateFormFactory form, its request handler with the
/// parent ID
/// AssetAdmin::getFileHistoryForm($context)
pub fn get_file_history_form(lam: &Rc<LeftAndMain>, id: Option<&str>, version_id: Option<&str>, r: &Renderer) -> Result<Rc<framework::forms::form::Form>, Response> {
    use crate::forms::asset_form_factory::{AssetRecord, Context, TYPE_ADMIN};
    // isset($context['RecordID']) / isset($context['RecordVersion']): an InvalidArgumentException
    let (Some(id), Some(version_id)) = (id, version_id) else { return Err(admin::admin_root_controller::exception_response(&lam.st)) };
    let not_found = || crate::controller::asset_admin_open::json_error(r.engine, 404);
    if !PhpValue::str(id).truthy() || !PhpValue::str(version_id).truthy() {
        return Err(not_found());
    }
    let store = &lam.st.store;
    // Versioned::get_version(File::class, $id, $versionId)
    let obj = versioned::versioned::get_version(store, assets::FILE_CLASS, PhpValue::str(id).to_int(), PhpValue::str(version_id).to_int())
        .ok()
        .flatten()
        .ok_or_else(not_found)?;
    let file = file_of_version(&obj);
    if !file.can_view(store) {
        let singular = r.engine.translate(&format!("{}.SINGULARNAME", obj.class()), obj.class().rsplit('\\').next().unwrap_or(""));
        let message = r.engine.t(
            &format!("{ASSET_ADMIN}.ErrorItemPermissionDenied"),
            "You don't have the necessary permissions to modify {ObjectTitle}",
            &[("ObjectTitle", singular)],
        );
        return Err(json_response(403, admin::admin_controller::json_error_body(403, &message)));
    }
    let record = AssetRecord { obj, file };
    let cx = Context { lam, r, record: Some(&record), type_: TYPE_ADMIN, require_link_text: false, file_selected: false };
    // LeftAndMainFormRequestHandler::create($form, [$id, $versionId])
    let action = framework::control::join_links(&[&CLASS.link("fileHistoryForm"), id, version_id]);
    Ok(crate::forms::file_history_form_factory::get_form(&cx, &record, "fileHistoryForm", &action))
}

/// The assets read model of a version record
fn file_of_version(obj: &DataObject) -> File {
    let s = |k: &str| Some(obj.get_field(k)).filter(|v| !v.is_null()).map(|v| v.to_php_string());
    File {
        id: obj.id(),
        class_name: obj.class().to_string(),
        name: s("Name"),
        title: s("Title"),
        filename: s("FileFilename"),
        hash: s("FileHash"),
        parent_id: obj.get_field("ParentID").to_int(),
        can_view_type: s("CanViewType"),
        version: obj.get_field("Version").to_int(),
        can_edit_type: s("CanEditType"),
        last_edited: s("LastEdited"),
        created: s("Created"),
    }
}

/// AssetAdmin::fileSearchForm()
pub fn get_file_search_form(lam: &Rc<LeftAndMain>, r: &Renderer) -> Rc<framework::forms::form::Form> {
    use crate::forms::asset_form_factory::{Context, TYPE_ADMIN};
    let cx = Context { lam, r, record: None, type_: TYPE_ADMIN, require_link_text: false, file_selected: false };
    crate::forms::file_search_form_factory::get_form(&cx, "fileSearchForm", &CLASS.link("fileSearchForm"))
}

/// AssetAdmin::getMoveForm()
pub fn get_move_form(lam: &Rc<LeftAndMain>, item_id: Option<&str>, r: &Renderer) -> Rc<framework::forms::form::Form> {
    use crate::forms::asset_form_factory::{Context, TYPE_ADMIN};
    let cx = Context { lam, r, record: None, type_: TYPE_ADMIN, require_link_text: false, file_selected: false };
    // LeftAndMainFormRequestHandler::create($form, [$id])
    let action = framework::control::join_links(&[&CLASS.link("moveForm"), item_id.unwrap_or("")]);
    // (int) $context['FolderID']
    let folder_id = item_id.map_or(0, |i| PhpValue::str(i).to_int());
    crate::forms::move_form_factory::get_form(&cx, "moveForm", folder_id, &action)
}

/// `getFolderCreateForm($parentId)`.
pub fn get_folder_create_form(lam: &Rc<LeftAndMain>, parent_id: PhpValue, r: &Renderer) -> Rc<framework::forms::form::Form> {
    use crate::forms::asset_form_factory::{get_form, Context, TYPE_ADMIN};
    let cx = Context { lam, r, record: None, type_: TYPE_ADMIN, require_link_text: false, file_selected: false };
    let action = framework::control::join_links(&[&CLASS.link("folderCreateForm"), &parent_id.to_php_string()]);
    let factory = crate::forms::folder_create_form_factory::FolderCreateFormFactory { parent_id };
    get_form(&factory, &cx, "folderCreateForm", &action)
}

/// `fileEditForm($request)` / `folderCreateForm($request)` submitted (`admin/assets/fileEditForm/$ID`): the
/// form, Form::httpSubmission(), then the AssetAdmin action save / publish / unpublish / createfolder
/// `<form>/$ID/field/$FieldName/…` of the controller's forms
fn sub_url_handler(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<Response> {
    if !params.get(2).is_some_and(|p| p.eq_ignore_ascii_case("field")) {
        return None;
    }
    form_submit(lam, action, params, r, session)
}

fn form_submit(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<Response> {
    use framework::forms::form_request_handler::FormRequestHandler;
    let edit = action.eq_ignore_ascii_case("fileEditForm");
    let id = params.get(1).copied().filter(|p| !p.is_empty());
    let engine = r.engine;
    let form = if action.eq_ignore_ascii_case("moveForm") {
        // moveForm(): getMoveForm() with the request's ItemID (the URL has no such param: null)
        get_move_form(lam, None, r)
    } else if !edit && !action.eq_ignore_ascii_case("folderCreateForm") {
        return None;
    } else if edit {
        // `if (!$id) jsonError(400)`
        let Some(id) = id.filter(|i| PhpValue::str(*i).truthy()) else { return Some(crate::controller::asset_admin_open::json_error(engine, 400)) };
        match get_file_edit_form(lam, id, r) {
            Ok(form) => form,
            Err(res) => return Some(res),
        }
    } else {
        // `if (!isset($id)) jsonError(400)`
        let Some(id) = id else { return Some(crate::controller::asset_admin_open::json_error(engine, 400)) };
        get_folder_create_form(lam, PhpValue::str(id), r)
    };
    // $ID/field/$FieldName!/…: FormRequestHandler::handleField(), then the field's action
    if params.get(2).is_some_and(|p| p.eq_ignore_ascii_case("field")) {
        return field_request(lam, &form, &params[3..], r);
    }
    // checkAccessAction() of the controller for its own methods: none of them is in allowed_actions
    let check: Rc<dyn Fn(&str) -> Option<bool>> = Rc::new(|f: &str| {
        const METHODS: [&str; 4] = ["save", "publish", "unpublish", "createfolder"];
        METHODS.contains(&f.to_ascii_lowercase().as_str()).then_some(false)
    });
    let handler = FormRequestHandler::new(form.clone()).with_controller(ASSET_ADMIN, check);
    // httpError() of the form's request handler: the plain response
    let sub = match handler.http_submission(&lam.st.http, session, &engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(res) => return Some(res),
    };
    let not_found = || framework::forms::form_request_handler::http_error(404, "Could not find a suitable form-action callback function");
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) {
        return Some(not_found());
    }
    let res = match func.to_ascii_lowercase().as_str() {
        "save" => save_or_publish(lam, r, &form, &sub.vars, false),
        "publish" => save_or_publish(lam, r, &form, &sub.vars, true),
        "unpublish" => unpublish(lam, r, &sub.vars),
        "createfolder" => createfolder(lam, r, &form, &sub.vars),
        "delete" => return Some(left_and_main_delete(lam, r, &sub.vars, session)),
        _ => return Some(not_found()),
    };
    Some(res.unwrap_or_else(|e| e.response(lam, r)))
}

/// LeftAndMain::delete($data, $form): the record of the model class (Folder) is deleted (on the current stage)
/// FormRequestHandler::handleField() of a form of the controller and the field's own URL action (a
/// TreeDropdownField's `tree`)
fn field_request(lam: &Rc<LeftAndMain>, form: &Rc<framework::forms::form::Form>, params: &[&str], r: &Renderer) -> Option<Response> {
    use framework::forms::form_request_handler::FormRequestHandler;
    use framework::forms::tree_dropdown_field::TreeDropdownField;
    let handler = FormRequestHandler::new(form.clone());
    // no such field: the null result of the action is an empty response, or "I can't handle sub-URLs" when the
    // URL goes on
    let Some(field) = params.first().and_then(|n| handler.handle_field(n)) else {
        return Some(if params.len() <= 1 {
            Response { status: 200, headers: vec![("content-type", "text/html; charset=utf-8".into())], body: String::new() }
        } else {
            admin::admin_root_controller::plain_error(404, admin::admin_root_controller::SUB_URLS_ERROR)
        });
    };
    // the field's index action
    let action = params.get(1).copied().unwrap_or("index");
    let f = field.borrow();
    if let Some(table) = f.as_dyn().downcast_ref::<admin::forms::used_on_table::UsedOnTable>().filter(|_| action.eq_ignore_ascii_case("usage")) {
        // UsedOnTable::usage() of the form's record (the file)
        let ds = &lam.st.store;
        let record = table.record.as_ref().and_then(|(id, class)| DataObject::get_by_id(ds, class, *id).ok().flatten());
        let can_view = record.as_ref().is_some_and(|r| File::by_id_in(ds, Stage::Draft, r.id()).is_some_and(|f| f.can_view(ds)));
        return Some(admin::forms::used_on_table::usage(&lam.st, r.engine, record.as_ref(), can_view));
    }
    let tree = f.as_dyn().downcast_ref::<TreeDropdownField>().filter(|_| action.eq_ignore_ascii_case("tree"));
    let Some(tree) = tree else {
        return Some(admin::admin_root_controller::plain_error(404, &format!("Action '{action}' isn't available on this handler.")));
    };
    let var = |name: &str| lam.st.get_var(name);
    // Hierarchy.node_threshold_leaf
    let mut res = tree.tree(&var, params.get(2).copied(), 250, r);
    res.headers.push(("cache-control", admin::admin_root_controller::NO_CACHE.into()));
    Some(res)
}

fn left_and_main_delete(lam: &Rc<LeftAndMain>, r: &Renderer, data: &PhpValue, session: &mut framework::control::session::Session) -> Response {
    let store = &lam.st.store;
    let id = data.get("ID").cloned().unwrap_or(PhpValue::Null);
    let record = File::by_id(store, id.to_int()).filter(File::is_folder);
    if record.as_ref().is_some_and(|f| !f.can_delete(store)) {
        return admin::admin_root_controller::permission_failure(lam, true, r.engine, session);
    }
    let Some(record) = record else {
        return framework::forms::form_request_handler::http_error(404, &format!("Bad record ID #{}", id.to_int()));
    };
    let deleted = DataObject::get_by_id(store, assets::FOLDER_CLASS, record.id).ok().flatten().map(|mut obj| obj.delete(store));
    if !matches!(deleted, Some(Ok(()))) {
        return admin::admin_root_controller::exception_response(&lam.st);
    }
    let mut res = admin::admin_root_controller::negotiate(lam, r);
    // the X-Status header is on the controller's response, which only the pjax fragments answer with (the
    // default negotiation renders a new response)
    if lam.st.header("x-pjax").is_some() {
        res.headers.push(("x-status", framework::control::rawurlencode(&r.engine.translate("SilverStripe\\Admin\\LeftAndMain.DELETED", "Deleted."))));
    }
    res
}

/// The record of the `ID` of the submitted data: `$data['ID']` must be numeric, the File must exist
fn posted_record(lam: &LeftAndMain, data: &PhpValue) -> Result<DataObject, ActionError> {
    let id = data.get("ID").filter(|v| v.is_numeric()).ok_or(ActionError::Json(400))?;
    let id = match id {
        PhpValue::Str(s) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        v => v.to_int(),
    };
    DataObject::get_by_id(&lam.st.store, assets::FILE_CLASS, id).map_err(|_| ActionError::Fatal)?.ok_or(ActionError::Json(404))
}

/// AssetAdmin::saveOrPublish()
fn save_or_publish(lam: &Rc<LeftAndMain>, r: &Renderer, form: &framework::forms::form::Form, data: &PhpValue, do_publish: bool) -> Result<Response, ActionError> {
    let store = &lam.st.store;
    let mut record = posted_record(lam, data)?;
    let file = file_of(store, &record);
    // canPublish(): ADMIN or canEdit()
    if !file.can_edit(store) {
        return Err(ActionError::Json(401));
    }
    // check File extension
    if let Some(filename) = data.get("FileFilename").filter(|v| v.truthy()) {
        let extension = assets::file::get_file_extension(&filename.to_php_string()).to_string();
        let new_class = assets::file::get_class_for_file_extension(&extension);
        let current_class = record.class().to_string();
        // the class does not change to a parent class, unless it is the generic File
        let is_a = framework::orm::data_object_schema::DataObjectSchema::ancestry(&current_class).iter().any(|c| c == new_class);
        if !is_a || (current_class != new_class && new_class == assets::FILE_CLASS) {
            // DataObject::newClassInstance(); the allowed category of the new extension is that of the file
            let mut instance = DataObject::hydrated(new_class, record.record().clone());
            instance.set(store, "ClassName", PhpValue::str(new_class));
            instance.populate_defaults(store);
            instance.force_change();
            record = instance;
        }
    }
    let err = |_: framework::orm::data_object::OrmError| ActionError::Fatal;
    form.save_into(store, &mut record).map_err(err)?;
    record.write(store).map_err(err)?;
    // Publish this record and owned objects
    if do_publish {
        versioned::recursive_publishable::publish_recursive(store, &mut record, &r.engine.i18n).map_err(err)?;
    }
    get_record_updated_response(lam, r, record.id())
}

/// AssetAdmin::unpublish()
fn unpublish(lam: &Rc<LeftAndMain>, r: &Renderer, data: &PhpValue) -> Result<Response, ActionError> {
    let store = &lam.st.store;
    let mut record = posted_record(lam, data)?;
    // canUnpublish(): ADMIN or canEdit()
    if !file_of(store, &record).can_edit(store) {
        return Err(ActionError::Json(401));
    }
    versioned::versioned::do_unpublish(store, &mut record).map_err(|_| ActionError::Fatal)?;
    get_record_updated_response(lam, r, record.id())
}

/// AssetAdmin::getRecordUpdatedResponse(): the regenerated edit form with the record data
fn get_record_updated_response(lam: &Rc<LeftAndMain>, r: &Renderer, id: i64) -> Result<Response, ActionError> {
    let form = match get_file_edit_form(lam, &id.to_string(), r) {
        Ok(form) => form,
        Err(res) => return Ok(res),
    };
    let file = File::by_id(&lam.st.store, id).ok_or(ActionError::Fatal)?;
    let schema_id = framework::control::join_links(&[&CLASS.link("schema/fileEditForm"), &id.to_string()]);
    let record = get_object_from_data(lam, file, r.engine);
    Ok(admin::form_schema_controller::get_schema_response(&schema_id, lam.st.header("x-formschema-request"), Some(&form), None, vec![("record", record)]))
}

/// AssetAdmin::createfolder()
fn createfolder(lam: &Rc<LeftAndMain>, r: &Renderer, form: &framework::forms::form::Form, data: &PhpValue) -> Result<Response, ActionError> {
    let store = &lam.st.store;
    // intval($data['ParentID'])
    let parent_id = data.get("ParentID").map(PhpValue::to_int).unwrap_or(0);
    let mut parent = None;
    if parent_id != 0 {
        // Folder::get()->byID(): an InvalidArgumentException when it is not found
        parent = Some(File::by_id(store, parent_id).filter(File::is_folder).ok_or(ActionError::Fatal)?);
    }
    // Folder::singleton()->canCreate($member, ['Parent' => $parent]): FILE_EDIT_ALL, or the parent can be edited
    let member = lam.st.member.as_deref();
    let can_create = member.is_some_and(|m| m.check(&[assets::EDIT_ALL])) || parent.as_ref().is_some_and(|p| p.can_edit(store));
    if !can_create {
        return Err(ActionError::Fatal);
    }
    let mut folder = DataObject::create(store, assets::FOLDER_CLASS);
    let err = |_: framework::orm::data_object::OrmError| ActionError::Fatal;
    form.save_into(store, &mut folder).map_err(err)?;
    folder.write(store).map_err(err)?;
    let id = folder.id();
    let create_form = get_folder_create_form(lam, PhpValue::Int(id), r);
    // Return the record data in the same response as the schema to save a postback
    let file = File::by_id(store, id).ok_or(ActionError::Fatal)?;
    let record = get_object_from_data(lam, file, r.engine);
    let schema_id = framework::control::join_links(&[&CLASS.link("schema/folderCreateForm"), &id.to_string()]);
    Ok(admin::form_schema_controller::get_schema_response(&schema_id, lam.st.header("x-formschema-request"), Some(&create_form), None, vec![("record", record)]))
}

/// AssetAdmin::getFileEditForm(): the admin form of the file, notifying of unsaved changes
pub fn get_file_edit_form(lam: &Rc<LeftAndMain>, id: &str, r: &Renderer) -> Result<Rc<framework::forms::form::Form>, Response> {
    let form = get_abstract_file_form(lam, id, "fileEditForm", crate::forms::asset_form_factory::TYPE_ADMIN, r)?;
    form.set_notify_unsaved_changes(true);
    Ok(form)
}

/// AssetAdmin::getAbstractFileForm() of a form type (`$context['Type']`)
fn get_abstract_file_form(lam: &Rc<LeftAndMain>, id: &str, name: &str, type_: &'static str, r: &Renderer) -> Result<Rc<framework::forms::form::Form>, Response> {
    use crate::forms::asset_form_factory::{get_form, AssetRecord, Context};
    let store = &lam.st.store;
    let record = id.trim().parse::<i64>().ok().and_then(|id| AssetRecord::by_id(store, id));
    let Some(record) = record else { return Err(crate::controller::asset_admin_open::json_error(r.engine, 404)) };
    if !record.file.can_view(store) {
        let singular = r.engine.translate(&format!("{}.SINGULARNAME", record.class()), record.class().rsplit('\\').next().unwrap_or(""));
        let message = r.engine.t(
            &format!("{ASSET_ADMIN}.ErrorItemPermissionDenied"),
            "You don't have the necessary permissions to modify {ObjectTitle}",
            &[("ObjectTitle", singular)],
        );
        return Err(json_response(403, admin::admin_controller::json_error_body(403, &message)));
    }
    // isset($request->getVar('requireLinkText')), isset($request->getVar('fileSelected'))
    let require_link_text = lam.st.get_var("requireLinkText").is_some();
    let file_selected = lam.st.get_var("fileSelected").is_some();
    let cx = Context { lam, r, record: Some(&record), type_, require_link_text, file_selected };
    let factory = crate::forms::get_form_factory(&record);
    // LeftAndMainFormRequestHandler::create($form, [$id]): the form's link has the ID
    let action = framework::control::join_links(&[&CLASS.link(name), id]);
    let form = get_form(factory.as_ref(), &cx, name, &action);
    // Configure form to respond to validation errors with form schema if requested via react
    let weak = Rc::downgrade(&form);
    let schema_id = framework::control::join_links(&[&CLASS.link("schema"), name, id]);
    let header = lam.st.header("x-formschema-request").map(str::to_string);
    form.set_validation_response_callback(Some(Rc::new(move |errors: &framework::forms::validation::ValidationResult| {
        let form = weak.upgrade()?;
        Some(admin::form_schema_controller::get_schema_response(&schema_id, header.as_deref(), Some(&form), Some(errors), vec![]))
    })));
    Ok(form)
}

/// AssetAdmin::legacyRedirectForEditView(): the SS3-style detail view `EditForm/field/File/item/$FileID` redirects to
/// getFileEditLink() of the file (`show/<ParentID>/edit/<ID>`), else to Link()
fn legacy_redirect_for_edit_view(lam: &Rc<LeftAndMain>, file_id: &str) -> Response {
    let id = PhpValue::str(file_id);
    let file = if id.is_numeric() { framework::orm::data_object::DataObject::get_by_id(&lam.st.store, "SilverStripe\\Assets\\File", id.to_int()).ok().flatten() } else { None };
    let link = match file {
        Some(f) if f.is_in_db() => framework::control::join_links(&[&lam.link("show"), &f.get_field("ParentID").to_int().to_string(), "edit", &f.id().to_string()]),
        _ => lam.link(""),
    };
    admin::admin_root_controller::admin_redirect(lam, &link, vec![])
}
