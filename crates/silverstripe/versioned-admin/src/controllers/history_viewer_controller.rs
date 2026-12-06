//! `SilverStripe\VersionedAdmin\Controllers\HistoryViewerController` (versioned-admin/src/Controllers/HistoryViewerController.php)

use std::rc::Rc;
use std::sync::RwLock;

use admin::admin_controller::{json_error_body, AdminClass, AdminRequest, RequiredPermissionCodes};
use admin::admin_root_controller::json_response;
use admin::form_schema_controller::FORM_SCHEMA_CONTROLLER;
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::json::{obj, obj as obj_json, Json};
use framework::orm::data_object::DataObject;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::Stage;
use framework::php_serialize::PhpValue;
use framework::view::Engine;
use versioned::versioned as v;

/// The PHP class name of HistoryViewerController.
pub const HISTORY_VIEWER_CONTROLLER: &str = "SilverStripe\\VersionedAdmin\\Controllers\\HistoryViewerController";

/// HistoryViewerController::$formNames
const FORM_NAMES: &[&str] = &["versionForm", "compareForm"];

/// The admin class of the history viewer form schema endpoint (`admin/historyviewer`).
pub static CLASS: AdminClass = AdminClass {
    class: HISTORY_VIEWER_CONTROLLER,
    parent: FORM_SCHEMA_CONTROLLER,
    url_segment: Some("historyviewer"),
    url_rule: "/$Action",
    url_priority: 10,
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    allowed_actions: &["versionForm", "compareForm", "schema", "apiRevert", "apiRead"],
    client_config: Some(client_config),
    url_handler: Some(url_handler),
    ..AdminClass::BASE
};

/// HistoryViewerController::getClientConfig()
fn client_config(class: &'static AdminClass, _req: &AdminRequest, config: &mut Json) {
    for name in FORM_NAMES {
        config.set_path(&["form", name], obj([("schemaUrl", class.link(&format!("schema/{name}")).into())]));
    }
    config.set("endpoints", obj([("revert", class.link("api/revert").into()), ("read", class.link("api/read").into())]));
}

/// HistoryViewerField.default_page_size
fn default_page_size() -> usize {
    framework::core::config::config::Config::for_class("SilverStripe\\VersionedAdmin\\Forms\\HistoryViewerField").get_int("default_page_size").unwrap_or(0) as usize
}

/// The methods of a versioned record class the history API calls (`canView()`, `canEdit()`,
/// `AbsoluteLink()`); the module of the class registers them (PHP: methods of the record)
pub trait HistoryRecord: Sync {
    /// `$record->canView()` for the current member.
    fn can_view(&self, st: &AdminRequest, record: &DataObject) -> bool;
    /// `$record->canEdit()` for the current member.
    fn can_edit(&self, st: &AdminRequest, record: &DataObject) -> bool;
    /// `AbsoluteLink()` of a version record (None when the class has no such method)
    fn absolute_link(&self, st: &AdminRequest, record: &DataObject) -> Option<String>;
    /// The version record as DataObjectVersionFormFactory reads it (getCMSFields(), loadDataFrom()); None when
    /// the class's form is not ported
    fn version_record(&self, _st: &Rc<AdminRequest>, _record: &DataObject) -> Option<Box<dyn admin::left_and_main::EditFormRecord>> {
        None
    }
    /// doRestoreToStage() of an archived record (its latest version), else writeToStage(DRAFT): the draft record
    fn restore_to_draft(&self, st: &AdminRequest, record: &mut DataObject) -> Result<Option<DataObject>, framework::orm::data_object::OrmError> {
        v::write_to_stage(&st.store, record, Stage::Draft)?;
        v::get_by_stage(record.class(), Stage::Draft).by_id(&st.store, record.id())
    }
    /// canCreate() of the class (without a context)
    fn can_create(&self, _st: &AdminRequest, _record: &DataObject) -> bool {
        false
    }
    /// CMSEditLink() of a record (None: the class has none)
    fn cms_edit_link(&self, _record: &DataObject) -> Option<String> {
        None
    }
    /// CMSEditLink() of a record in a request (a class whose link is absolute: Director::absoluteURL())
    fn cms_edit_link_in(&self, _st: &AdminRequest, record: &DataObject) -> Option<String> {
        self.cms_edit_link(record)
    }
    /// i18n_singular_name() of the class
    fn i18n_singular_name(&self, engine: &Engine, class: &str) -> String {
        let short = class.rsplit('\\').next().unwrap_or(class);
        engine.translate(&format!("{class}.SINGULARNAME"), short)
    }
}

static RECORDS: RwLock<Vec<(&'static str, &'static dyn HistoryRecord)>> = RwLock::new(Vec::new());

/// register the record methods of a class (and its subclasses)
pub fn register_record(class: &'static str, methods: &'static dyn HistoryRecord) {
    RECORDS.write().unwrap().push((class, methods));
}

/// The registered record methods of a class or of its nearest registered ancestor.
pub fn record_methods(class: &str) -> Option<&'static dyn HistoryRecord> {
    let ancestry = DataObjectSchema::ancestry(class);
    let r = RECORDS.read().unwrap();
    ancestry.iter().rev().find_map(|c| r.iter().find(|(k, _)| k == c).map(|(_, m)| *m))
}

/// DataObject::canView() / canEdit() default: Permission::check('ADMIN')
fn can(st: &AdminRequest, record: &DataObject, edit: bool) -> bool {
    match record_methods(record.class()) {
        Some(m) if edit => m.can_edit(st, record),
        Some(m) => m.can_view(st, record),
        None => st.member.as_deref().is_some_and(|m| m.has_permission(&["ADMIN"])),
    }
}

/// AdminController::jsonError(): the default message of the code
fn json_error(code: u16) -> Response {
    let msg = match code {
        400 => "Sorry, it seems there was something wrong with the request.".to_string(),
        401 => "Sorry, it seems you are not authorised to access this section or object.".to_string(),
        403 => "Sorry, it seems the action you were trying to perform is forbidden.".to_string(),
        404 => "Sorry, it seems you were trying to access a section or object that doesn't exist.".to_string(),
        500 => "Sorry, it seems there was an internal server error.".to_string(),
        503 => "Sorry, it seems the service is temporarily unavailable.".to_string(),
        c => format!("Sorry, it seems there was a {c} error."),
    };
    json_response(code, json_error_body(code, &msg))
}

/// AdminController::jsonSuccess()
fn json_success(code: u16, data: Option<Json>) -> Response {
    admin::admin_controller::json_success(code, data)
}

/// getDataObject(): the first version of the record (Err = the error response)
fn get_data_object(st: &AdminRequest, id: i64, data_class: &str, missing: u16) -> Result<DataObject, Response> {
    if id == 0 {
        return Err(json_error(missing));
    }
    if data_class.is_empty() || DataObjectSchema::spec(data_class).is_none() {
        return Err(json_error(400));
    }
    // the all_versions mode only changes the query of a versioned class
    if v::versioned_of(data_class).is_none() {
        return match DataObject::get_by_id(&st.store, data_class, id) {
            Ok(Some(_)) => Err(json_error(400)),
            _ => Err(json_error(missing)),
        };
    }
    let obj = v::get_all_versions(&st.store, data_class, id).ok().and_then(|l| l.into_iter().next());
    obj.ok_or_else(|| json_error(missing))
}

/// `'GET api/read' => 'apiRead'`, `'POST api/revert' => 'apiRevert'`, and schema() of the forms of the
/// controller (`schema/versionForm`, `schema/compareForm`)
pub fn url_handler(lam: &Rc<LeftAndMain>, params: &[&str], engine: &Engine) -> Option<Response> {
    let st = &lam.st;
    if params.len() >= 2 && params[0].eq_ignore_ascii_case("schema") && FORM_NAMES.contains(&params[1]) {
        let mut res = generate_schema_for_form(lam, params[1], engine).unwrap_or_else(|e| e);
        res.headers.retain(|(k, _)| *k != "x-ss-exception");
        return Some(res);
    }
    // parent::schema() for the other forms (`schema/$FormName/$ItemID/$OtherItemID`)
    if !params.is_empty() && params.len() <= 4 && params[0].eq_ignore_ascii_case("schema") {
        let url = st.req.url.clone();
        return Some(match admin::form_schema_controller::schema(&CLASS, params.get(1).copied(), &url, st.header("x-formschema-request"), admin::left_and_main::has_form) {
            admin::form_schema_controller::SchemaResult::Ok(body) => json_response(200, body),
            admin::form_schema_controller::SchemaResult::Error(code, msg) => json_response(code, json_error_body(code, msg)),
        });
    }
    if params.len() != 2 || !params[0].eq_ignore_ascii_case("api") {
        return None;
    }
    let method = st.http.method.to_ascii_uppercase();
    match (method.as_str(), params[1].to_ascii_lowercase().as_str()) {
        ("GET", "read") => Some(api_read(st).unwrap_or_else(|e| e)),
        ("POST", "revert") => Some(api_revert(st).unwrap_or_else(|e| e)),
        _ => None,
    }
}

/// apiRead(): a page of the versions of a record, latest first
fn api_read(st: &AdminRequest) -> Result<Response, Response> {
    let int = |s: Option<String>| PhpValue::str(s.unwrap_or_default()).to_int();
    let id = int(st.get_var("id"));
    let data_class = st.get_var("dataClass").unwrap_or_default();
    let page = match int(st.get_var("page")) {
        0 => 1,
        p => p,
    };
    let obj = get_data_object(st, id, &data_class, 404)?;
    if !can(st, &obj, false) {
        return Err(json_error(403));
    }
    let ds = &st.store;
    let mut list = v::get_all_versions(ds, &data_class, obj.id()).map_err(|_| json_error(500))?;
    let total = list.len();
    list.reverse();
    let offset = (default_page_size() as i64 * (page - 1)).max(0) as usize;
    let live = v::get_versionnumber_by_stage(ds, obj.class(), Stage::Live, obj.id()).unwrap_or(None);
    let draft = v::get_versionnumber_by_stage(ds, obj.class(), Stage::Draft, obj.id()).unwrap_or(None);
    let staged = v::versioned_of(obj.class()).is_some_and(|x| x.has_stages());
    let mut versions = vec![];
    for record in list.into_iter().skip(offset).take(default_page_size()) {
        let version = record.get_field("Version").to_int();
        let member = |key: &str| -> Json {
            let mid = record.get_field(key).to_int();
            let row = if mid == 0 {
                None
            } else {
                ds.prepared("SELECT \"FirstName\", \"Surname\" FROM \"Member\" WHERE \"ID\" = ?", &[PhpValue::Int(mid)]).ok().and_then(|r| r.into_iter().next())
            };
            let field = |f: &str| -> Json {
                match &row {
                    None => Json::str(""),
                    Some(r) => match r.iter().find(|(k, _)| k == f).map(|(_, v)| v) {
                        Some(PhpValue::Null) | None => Json::Null,
                        Some(v) => Json::Str(v.to_php_string()),
                    },
                }
            };
            obj_json([("firstName", field("FirstName")), ("surname", field("Surname"))])
        };
        let link = record_methods(record.class()).and_then(|m| m.absolute_link(st, &record)).unwrap_or_default();
        // isLiveVersion(): the version on live (on draft for classes without stages)
        let live_version = if staged { live } else { draft };
        versions.push(obj_json([
            ("version", Json::Int(version)),
            ("absoluteLink", Json::Str(link)),
            ("author", member("AuthorID")),
            ("publisher", member("PublisherID")),
            ("deleted", record.get_field("WasDeleted").truthy().into()),
            ("draft", record.get_field("WasDraft").truthy().into()),
            ("published", record.get_field("WasPublished").truthy().into()),
            ("liveVersion", (live_version == Some(version)).into()),
            ("latestDraftVersion", (draft == Some(version)).into()),
            ("lastEdited", Json::Str(record.get_field("LastEdited").to_php_string())),
        ]));
    }
    let data = obj_json([("pageInfo", obj_json([("totalCount", Json::Int(total as i64))])), ("versions", Json::List(versions))]);
    Ok(json_success(200, Some(data)))
}

/// apiRevert(): roll the record back to a version (rollbackRecursive)
fn api_revert(st: &AdminRequest) -> Result<Response, Response> {
    // SecurityToken::checkRequest()
    let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
    if st.security_id.is_empty() || token.as_deref() != Some(st.security_id.as_str()) {
        return Err(json_error(400));
    }
    // getPostedJsonValue(): a body that is not a JSON object is a TypeError in PHP
    let Some(data) = PhpValue::json_decode(&String::from_utf8_lossy(&st.http.body)).filter(|d| matches!(d, PhpValue::Array(_))) else {
        return Err(admin::admin_root_controller::exception_response(st));
    };
    let posted = |key: &str| data.get(key).cloned().ok_or_else(|| json_error(400));
    let id = posted("id")?.to_int();
    let data_class = posted("dataClass")?.to_php_string();
    let to_version = posted("toVersion")?.to_int();
    let obj = get_data_object(st, id, &data_class, 400)?;
    if !can(st, &obj, true) {
        return Err(json_error(403));
    }
    let ds = &st.store;
    if v::get_at_version(ds, &obj, Some(v::VersionRef::Number(to_version))).ok().flatten().is_none() {
        return Err(json_error(400));
    }
    // Versioned::get_latest_version($dataClass, $id)
    let latest = v::get_including_deleted_by_ids(ds, &data_class, &[id], None).ok().and_then(|l| l.into_iter().next());
    let Some(mut record) = latest else { return Err(admin::admin_root_controller::exception_response(st)) };
    if versioned::recursive_publishable::rollback_recursive(ds, &mut record, Some(v::VersionRef::Number(to_version))).is_err() {
        return Err(admin::admin_root_controller::exception_response(st));
    }
    Ok(json_success(204, None))
}

/// An uncaught InvalidArgumentException (or other error) of schema()
fn exception(st: &AdminRequest) -> Response {
    admin::admin_root_controller::exception_response(st)
}

/// validateInput(): every required context value must be non-empty (`empty()`)
fn validate_input(st: &AdminRequest, names: &[&str]) -> Result<Vec<String>, Response> {
    names
        .iter()
        .map(|n| st.get_var(n).filter(|v| !v.is_empty() && v != "0").ok_or_else(|| exception(st)))
        .collect()
}

/// A versioned DataObject class (Versioned::get_version() of anything else fails)
fn versioned_class(st: &AdminRequest, class: &str) -> Result<(), Response> {
    if DataObjectSchema::spec(class).is_none() || v::versioned_of(class).is_none() {
        return Err(exception(st));
    }
    Ok(())
}

/// getRecordVersion(): the version with a canView() check
fn get_record_version(st: &AdminRequest, engine: &Engine, class: &str, id: &str, version: &str) -> Result<DataObject, Response> {
    let id = PhpValue::str(id).to_int();
    let version = PhpValue::str(version).to_int();
    let Some(record) = v::get_version(&st.store, class, id, version).map_err(|_| exception(st))? else {
        return Err(json_error(404));
    };
    if !can(st, &record, false) {
        let name = record_methods(record.class()).map(|m| m.i18n_singular_name(engine, record.class())).unwrap_or_default();
        let msg = engine.t(
            &format!("{HISTORY_VIEWER_CONTROLLER}.ErrorItemViewPermissionDenied"),
            "You don't have the necessary permissions to view {ObjectTitle}",
            &[("ObjectTitle", name)],
        );
        return Err(json_response(403, json_error_body(403, &msg)));
    }
    Ok(record)
}

/// The record as of a date: Versioned::reading_archived_date() (draft) and byID()
fn get_record_by_date(st: &AdminRequest, class: &str, id: &str, date: &str) -> Result<Option<DataObject>, Response> {
    let base_class = DataObjectSchema::base_data_class(class);
    let base = format!("{}_Versions", DataObjectSchema::table_name(&base_class));
    let mode = v::VersionedMode::Archive { date: date.to_string(), stage: Stage::Draft };
    let found = v::select_versions(&st.store, class, &mode, &format!("\"{base}\".\"RecordID\" = ?"), vec![PhpValue::Int(PhpValue::str(id).to_int())], None)
        .map_err(|_| exception(st))?;
    Ok(found.into_iter().next())
}

/// DBDatetime::setValue() of the RecordDate var: the date as `Y-m-d H:i:s`, None when it can't be parsed
fn parse_record_date(value: Option<String>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    let now = chrono::Local::now().naive_local();
    framework::php_ops::strtotime(&value, now).map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// removeUnrenderableFields(): fields with neither a schema type nor a component
fn remove_unrenderable_fields(form: &framework::forms::form::Form) {
    let fields = form.fields();
    let mut to_remove = vec![];
    fields.recursive_walk(&mut |f| {
        let data = f.borrow().get_schema_data();
        let empty = |k: &str| !data.get(k).is_some_and(|v| v.truthy());
        if empty("schemaType") && empty("component") {
            to_remove.push(f.borrow().get_name());
        }
    });
    for name in to_remove {
        fields.remove_by_name(&name, false);
    }
}

/// scaffoldForm(): DataObjectVersionFormFactory::getForm() with LeftAndMainFormRequestHandler($form, $extra)
fn scaffold_form(lam: &Rc<LeftAndMain>, name: &str, record: &DataObject, extra: Vec<String>, r: &framework::view::render::Renderer) -> Result<Rc<framework::forms::form::Form>, Response> {
    let st = &lam.st;
    let Some(version_record) = record_methods(record.class()).and_then(|m| m.version_record(st, record)) else {
        return Err(exception(st));
    };
    Ok(crate::forms::data_object_version_form_factory::get_form(version_record.as_ref(), name, &CLASS.link(""), extra, &st.security_id, r))
}

/// generateSchemaForForm(): the schema response of versionForm or compareForm
fn generate_schema_for_form(lam: &Rc<LeftAndMain>, form_name: &str, engine: &Engine) -> Result<Response, Response> {
    let st = &lam.st;
    let mut globals = admin::template_globals::AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
    globals.security_id = st.security_id.clone();
    // the DataStore that DataLists of the templates query ($List)
    let _store = st.store.enter();
    let r = framework::view::render::Renderer::new(engine, &st.req, &globals);
    let form = if form_name == "versionForm" {
        // getVersionForm(): by date when RecordDate parses, else by version
        match parse_record_date(st.get_var("RecordDate")) {
            Some(date) => {
                let ctx = validate_input(st, &["RecordClass", "RecordID", "RecordDate"])?;
                versioned_class(st, &ctx[0])?;
                match get_record_by_date(st, &ctx[0], &ctx[1], &date)? {
                    Some(record) => Some(scaffold_form(lam, form_name, &record, vec![ctx[0].clone(), ctx[1].clone()], &r)?),
                    None => None,
                }
            }
            None => {
                let ctx = validate_input(st, &["RecordClass", "RecordID", "RecordVersion"])?;
                versioned_class(st, &ctx[0])?;
                let record = get_record_version(st, engine, &ctx[0], &ctx[1], &ctx[2])?;
                Some(scaffold_form(lam, form_name, &record, vec![ctx[0].clone(), ctx[1].clone()], &r)?)
            }
        }
    } else {
        // getCompareForm()
        let ctx = validate_input(st, &["RecordClass", "RecordID", "RecordVersionFrom", "RecordVersionTo"])?;
        versioned_class(st, &ctx[0])?;
        let record_from = get_record_version(st, engine, &ctx[0], &ctx[1], &ctx[2])?;
        let record_to = get_record_version(st, engine, &ctx[0], &ctx[1], &ctx[3])?;
        let form = scaffold_form(lam, form_name, &record_to, ctx.clone(), &r)?;
        // Enable the "compare mode" diff view
        form.fields();
        form.transform(crate::forms::diff_transformation::transform);
        let from = record_methods(record_from.class()).and_then(|m| m.version_record(st, &record_from)).ok_or_else(|| exception(st))?;
        form.load_data_from(&from.load_data(), framework::forms::form::MERGE_AS_INTERNAL_VALUE, &[]);
        Some(form)
    };
    if let Some(form) = &form {
        remove_unrenderable_fields(form);
    }
    // getSchemaResponse(): the parts of the X-Formschema-Request header
    let header = st.header("x-formschema-request").unwrap_or("").to_string();
    let parts: Vec<&str> = header.split(',').map(str::trim).collect();
    let schema_id = st.req.url.trim_start_matches('/').to_string();
    let data = framework::forms::schema::form_schema::FormSchema::get_multipart_schema(&parts, &schema_id, form.as_deref(), None).map_err(|_| exception(st))?;
    Ok(json_response(200, data.json_encode()))
}
