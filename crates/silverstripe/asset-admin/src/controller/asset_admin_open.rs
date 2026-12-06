//! `SilverStripe\AssetAdmin\Controller\AssetAdminOpen` (asset-admin/code/Controller/AssetAdminOpen.php) – read-only file browser.

use std::rc::Rc;

use admin::admin_controller::{json_error_body, AdminClass, AdminRequest, RequiredPermissionCodes, ADMIN_CONTROLLER};
use admin::admin_root_controller::{error_page, exception_response, json_response};
use admin::left_and_main::{add_i18n_javascript, LeftAndMain, LEFT_AND_MAIN};
use assets::File;
use framework::control::{parse_query, Response};
use framework::json::{obj, Json};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::requirements::Requirements;
use framework::view::Engine;

use crate::model::thumbnail_generator::ThumbnailGenerator;

/// The PHP class name of AssetAdminOpen.
pub const ASSET_ADMIN_OPEN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdminOpen";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: ASSET_ADMIN_OPEN,
    parent: LEFT_AND_MAIN,
    url_segment: Some("assets-open"),
    url_rule: "/$Action/$ID",
    menu_title: Some("Files open"),
    menu_icon_class: Some("font-icon-image"),
    required_permission_codes: RequiredPermissionCodes::Disabled,
    ignore_menuitem: true,
    model_class: Some("SilverStripe\\Assets\\Folder"),
    allowed_actions: &["apiRead"],
    url_handlers: &[("GET api/read/$ID!", "apiRead")],
    action: Some(action),
    client_config: Some(client_config),
    init: Some(init),
    ..AdminClass::BASE
};

/// AssetAdminOpen::init()
pub fn init(req: &AdminRequest, engine: &Engine, r: &mut Requirements) {
    add_i18n_javascript("silverstripe/asset-admin:client/lang", &req.locale, engine, r);
    r.javascript("silverstripe/asset-admin:client/dist/js/bundle.js");
    r.css("silverstripe/asset-admin:client/dist/styles/bundle.css", None);
}

/// AssetAdminOpen::getClientConfig() (array_merge)
fn client_config(class: &'static AdminClass, _req: &AdminRequest, config: &mut Json) {
    config.merge(obj([
        ("reactRouter", true.into()),
        (
            "endpoints",
            obj([("read", obj([("url", class.link("api/read").into()), ("method", "get".into()), ("responseFormat", "json".into())]))]),
        ),
    ]));
}

/// UploadField.thumbnail_width / thumbnail_height (uninherited)
const SMALL_THUMBNAIL: (i64, i64) = (60, 60);
/// AssetAdmin.thumbnail_width / thumbnail_height (uninherited)
const THUMBNAIL: (i64, i64) = (352, 264);
/// AssetAdminOpen.page_length
fn page_length() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\AssetAdmin\\Controller\\AssetAdminOpen").get_int("page_length").unwrap_or(0)
}

/// The AssetAdminOpen methods for its url_handlers
pub fn action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    if !action.eq_ignore_ascii_case("apiRead") {
        return None;
    }
    // `api/read/$ID!`
    let id = params.get(2).copied().unwrap_or("");
    Some(match api_read(lam, id, r) {
        Ok(data) => json_response(200, data.encode_unescaped()),
        Err(e) => e.response(lam, r),
    })
}

/// A jsonError() / httpError() thrown by an action
pub enum ActionError {
    /// `jsonError($code)`.
    Json(u16),
    /// jsonError($code, $message)
    JsonMessage(u16, String),
    /// `httpError($code)`.
    Http(u16),
    /// a PHP error (500)
    Fatal,
}

impl ActionError {
    /// The response of the error.
    pub fn response(&self, lam: &Rc<LeftAndMain>, r: &Renderer) -> Response {
        match self {
            ActionError::Json(code) => json_error(r.engine, *code),
            ActionError::JsonMessage(code, message) => json_response(*code, json_error_body(*code, message)),
            ActionError::Http(code) => error_page(lam, r, *code, ""),
            ActionError::Fatal => exception_response(&lam.st),
        }
    }
}

/// AdminController::jsonError() with the default message of the code
pub fn json_error(engine: &Engine, code: u16) -> Response {
    let default = match code {
        400 => Some("Sorry, it seems there was something wrong with the request."),
        401 => Some("Sorry, it seems you are not authorised to access this section or object."),
        403 => Some("Sorry, it seems the action you were trying to perform is forbidden."),
        404 => Some("Sorry, it seems you were trying to access a section or object that doesn't exist."),
        500 => Some("Sorry, it seems there was an internal server error."),
        503 => Some("Sorry, it seems the service is temporarily unavailable."),
        _ => None,
    };
    let message = match default {
        Some(d) => engine.translate(&format!("{ADMIN_CONTROLLER}.ErrorMessage{code}"), d),
        None => engine.t(&format!("{ADMIN_CONTROLLER}.ErrorMessage"), "Sorry, it seems there was a {errorcode} error.", &[("errorcode", code.to_string())]),
    };
    json_response(code, json_error_body(code, &message))
}

/// The GET vars of the request (HTTPRequest::getVars()): `filter[name]=x` as the key `filter` with a map
fn get_vars(lam: &Rc<LeftAndMain>) -> Vec<(String, GetVar)> {
    let mut out: Vec<(String, GetVar)> = vec![];
    for (k, v) in parse_query(lam.st.req.query.as_deref().unwrap_or("")) {
        match k.split_once('[') {
            Some((name, rest)) => {
                let sub = rest.trim_end_matches(']').to_string();
                match out.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, GetVar::Map(m))) => m.push((sub, v)),
                    Some(entry) => entry.1 = GetVar::Map(vec![(sub, v)]),
                    None => out.push((name.to_string(), GetVar::Map(vec![(sub, v)]))),
                }
            }
            None => match out.iter_mut().find(|(n, _)| *n == k) {
                Some(entry) => entry.1 = GetVar::Str(v),
                None => out.push((k, GetVar::Str(v))),
            },
        }
    }
    out
}

#[derive(Clone, Debug)]
enum GetVar {
    Str(String),
    Map(Vec<(String, String)>),
}

fn ctype_digit(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// AssetAdminOpen::getQueryStringValue() for `page`, `sort` and `filter` (all optional)
fn query_string_value(vars: &[(String, GetVar)], key: &str) -> Result<Option<GetVar>, ActionError> {
    let Some((_, value)) = vars.iter().find(|(k, _)| k == key) else { return Ok(None) };
    match (key, value) {
        ("page", GetVar::Str(v)) if !ctype_digit(v) => Err(ActionError::Json(404)),
        // ctype_digit() of an array is false
        ("page", GetVar::Map(_)) => Err(ActionError::Json(404)),
        ("filter", GetVar::Str(_)) => Err(ActionError::Json(404)),
        _ => Ok(Some(value.clone())),
    }
}

/// AssetAdminOpen::apiRead()
fn api_read(lam: &Rc<LeftAndMain>, id: &str, r: &Renderer) -> Result<Json, ActionError> {
    // getIDParam()
    if !ctype_digit(id) {
        return Err(ActionError::Json(404));
    }
    let id: i64 = id.parse().map_err(|_| ActionError::Json(404))?;
    let ds = &lam.st.store;
    if id == 0 {
        // the root folder has an ID of 0
        let root = File { class_name: assets::FOLDER_CLASS.into(), can_view_type: Some("Inherit".into()), can_edit_type: Some("Inherit".into()), ..Default::default() };
        let mut data = get_file_data(lam, Some(&root), false, false, r)?;
        let tmp = get_file_data(lam, None, false, true, r)?;
        data.set("children", tmp.get("children").cloned().unwrap_or(Json::Null));
        return Ok(data);
    }
    // getFileByID()
    let file = File::by_id_in(ds, Stage::Draft, id).ok_or(ActionError::Json(404))?;
    if !file.can_view_in(ds, Stage::Draft) {
        return Err(ActionError::Json(403));
    }
    get_file_data(lam, Some(&file), true, true, r)
}

/// AssetAdminOpen::getFileData()
fn get_file_data(lam: &Rc<LeftAndMain>, file: Option<&File>, include_ancestors: bool, include_children: bool, r: &Renderer) -> Result<Json, ActionError> {
    let ds = &lam.st.store;
    let base = &ds.base_path;
    // ancestors, for the breadcrumbs (root first)
    let mut ancestors = vec![];
    if include_ancestors {
        let mut parent = file.map(|f| f.parent_id).unwrap_or(0);
        for _ in 0..64 {
            let Some(p) = File::by_id_in(ds, Stage::Draft, parent).filter(|_| parent > 0) else { break };
            parent = p.parent_id;
            ancestors.push(get_file_data(lam, Some(&p), false, false, r)?);
        }
        ancestors.reverse();
    }
    let mut children = vec![];
    let mut total_count = 0;
    if include_children {
        let vars = get_vars(lam);
        let (where_sql, params) = filtered_child_files(ds, file, &vars, lam, r)?;
        total_count = count_files(ds, &where_sql, &params);
        let offset = match query_string_value(&vars, "page")? {
            Some(GetVar::Str(p)) if p.parse::<i64>().unwrap_or(0) != 0 => page_length() * (p.parse::<i64>().unwrap_or(0) - 1),
            _ => 0,
        };
        // the sort order (Title ASC as in the UI)
        let (mut sort_field, mut sort_dir) = ("Title".to_string(), "ASC".to_string());
        if let Some(sort) = query_string_value(&vars, "sort")? {
            let GetVar::Str(sort) = sort else { return Err(ActionError::Fatal) };
            let Some((f, d)) = sort.split_once(',') else { return Err(ActionError::Fatal) };
            if !["title", "lastEdited"].contains(&f) || !["asc", "desc"].contains(&d) {
                return Err(ActionError::Json(404));
            }
            (sort_field, sort_dir) = (f.to_string(), d.to_string());
        }
        let page_length = page_length();
        let sql = format!(
            "SELECT {} FROM \"File\" WHERE {where_sql} ORDER BY (CASE WHEN \"ClassName\"='{}' THEN 1 ELSE 0 END) DESC, \"{sort_field}\" {} LIMIT {page_length} OFFSET {offset}",
            columns(),
            assets::FOLDER_CLASS.replace('\\', "\\\\"),
            sort_dir.to_uppercase()
        );
        for child in files(ds, &sql, &params) {
            // remove files we can't view
            if !child.can_view_in(ds, Stage::Draft) {
                continue;
            }
            children.push(get_file_data(lam, Some(&child), false, false, r)?);
        }
    }
    let children_obj = obj([("pageInfo", obj([("totalCount", Json::Int(total_count))])), ("nodes", Json::List(children))]);
    let Some(file) = file else { return Ok(obj([("children", children_obj)])) };
    let is_folder = file.is_folder();
    let in_db = file.id > 0;
    let opt_str = |v: &Option<String>| v.clone().map(Json::from).unwrap_or(Json::Null);
    let generator = ThumbnailGenerator { generates: false, allows_animation: false };
    let thumb = |(w, h): (i64, i64)| generator.generate_thumbnail_link(file, base, w, h).map(Json::from).unwrap_or(Json::Null);
    Ok(obj([
        ("canDelete", file.can_delete(ds).into()),
        ("canEdit", file.can_edit(ds).into()),
        ("canView", file.can_view_in(ds, Stage::Draft).into()),
        ("category", if is_folder { "folder".into() } else { file.app_category().map(Json::from).unwrap_or(Json::Bool(false)) }),
        ("exists", file.exists_record(base).into()),
        ("filename", file.get_filename(ds).map(Json::from).unwrap_or(Json::Null)),
        ("id", Json::Int(file.id)),
        ("lastEdited", opt_str(&file.last_edited)),
        ("name", opt_str(&file.name)),
        ("parentId", if in_db { Json::Int(file.parent_id) } else { Json::Null }),
        ("title", opt_str(&file.title)),
        ("type", if is_folder { "folder" } else { "file" }.into()),
        ("url", if is_folder { Json::Null } else { file.url_for(ds, true).map(Json::from).unwrap_or(Json::Null) }),
        ("visibility", file.visibility(base).map(Json::from).unwrap_or(Json::Null)),
        ("hasRestrictedAccess", file.has_restricted_access(ds).into()),
        ("children", children_obj),
        ("ancestors", Json::List(ancestors)),
        ("draft", file.is_on_draft_only(ds).into()),
        ("extension", file.extension().into()),
        ("published", file.is_published(ds).into()),
        ("modified", file.is_modified_on_draft(ds).into()),
        // Folder::getSize() is null, File::getSize() false without a size
        ("size", if is_folder { Json::Null } else { file.size(base).map(Json::from).unwrap_or(Json::Bool(false)) }),
        ("smallThumbnail", thumb(SMALL_THUMBNAIL)),
        ("thumbnail", thumb(THUMBNAIL)),
        ("version", if in_db { Json::Int(file.version) } else { Json::Null }),
        // File::isTrackedFormUpload() without the userforms extension
        ("isTrackedFormUpload", false.into()),
    ]))
}

fn columns() -> String {
    assets::FILE_COLUMNS.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ")
}

/// The Files of a select of the File columns
fn files(ds: &DataStore, sql: &str, params: &[PhpValue]) -> Vec<File> {
    let rows = ds.prepared(sql, params).unwrap_or_default();
    rows.iter()
        .map(|row| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let s = |k: &str| Some(get(k)).filter(|v| !v.is_null()).map(|v| v.to_php_string());
            File {
                id: get("ID").to_int(),
                class_name: s("ClassName").unwrap_or_default(),
                name: s("Name"),
                title: s("Title"),
                filename: s("FileFilename"),
                hash: s("FileHash"),
                parent_id: get("ParentID").to_int(),
                can_view_type: s("CanViewType"),
                version: get("Version").to_int(),
                can_edit_type: s("CanEditType"),
                last_edited: s("LastEdited"),
                created: s("Created"),
            }
        })
        .collect()
}

fn count_files(ds: &DataStore, where_sql: &str, params: &[PhpValue]) -> i64 {
    ds.prepared(&format!("SELECT COUNT(*) FROM \"File\" WHERE {where_sql}"), params)
        .ok()
        .and_then(|rows| rows.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
        .unwrap_or(0)
}

/// AssetAdminOpen::getFilteredChildFiles(): the WHERE clause of the files of the list
fn filtered_child_files(ds: &DataStore, file: Option<&File>, vars: &[(String, GetVar)], lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<(String, Vec<PhpValue>), ActionError> {
    let parent_id = file.map(|f| f.id).unwrap_or(0);
    let filter = match query_string_value(vars, "filter")? {
        Some(GetVar::Map(m)) if !m.is_empty() => m,
        _ => return Ok(("\"ParentID\" = ?".into(), vec![PhpValue::Int(parent_id)])),
    };
    let mut filter = filter;
    let truthy = |v: &str| !v.is_empty() && v != "0";
    if filter.iter().any(|(k, v)| k == "currentFolderOnly" && truthy(v)) {
        filter.retain(|(k, _)| k != "currentFolderOnly" && k != "recursive" && k != "parentId");
        filter.push(("recursive".into(), "1".into()));
        filter.push(("parentId".into(), parent_id.to_string()));
    }
    filter_files(ds, &filter, lam, r)
}

/// AssetAdminOpen::filterFiles()
fn filter_files(ds: &DataStore, filter: &[(String, String)], _lam: &Rc<LeftAndMain>, _r: &Renderer) -> Result<(String, Vec<PhpValue>), ActionError> {
    let get = |k: &str| filter.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let not_empty = |k: &str| get(k).filter(|v| !v.is_empty() && *v != "0");
    let mut wheres: Vec<String> = vec!["1=1".into()];
    let mut params: Vec<PhpValue> = vec![];
    if let Some(id) = get("id") {
        if !ctype_digit(id) {
            return Err(ActionError::Json(404));
        }
        let id: i64 = id.parse().unwrap_or(0);
        if id > 0 {
            wheres.push("\"ID\" = ?".into());
            params.push(PhpValue::Int(id));
            if count_files(ds, &wheres.join(" AND "), &params) == 0 {
                return Err(ActionError::Http(404));
            }
        } else {
            // an ArrayList with the root folder, which has no alterDataQuery()
            return Err(ActionError::Fatal);
        }
    }
    let mut search = false;
    if let Some(parent) = get("parentId") {
        let recursive = not_empty("recursive").is_some();
        let parent_id = parent.parse::<i64>().unwrap_or(0);
        if !recursive {
            wheres.push("\"ParentID\" = ?".into());
            params.push(PhpValue::Int(parent_id));
        } else if parent_id != 0 {
            let ids = nested_folder_ids(ds, vec![parent_id], 5);
            wheres.push(format!("\"ParentID\" IN ({})", ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ")));
            params.extend(ids.into_iter().map(PhpValue::Int));
        }
        search = true;
    }
    if let Some(name) = not_empty("name") {
        wheres.push("(\"Name\" LIKE ? OR \"Title\" LIKE ?)".into());
        let like = format!("%{}%", like_escape(name));
        params.push(PhpValue::Str(like.clone()));
        params.push(PhpValue::Str(like));
        search = true;
    }
    for (key, col, op, time) in [
        ("lastEditedFrom", "LastEdited", ">=", "00:00:00"),
        ("lastEditedTo", "LastEdited", "<=", "23:59:59"),
        ("createdFrom", "Created", ">=", "00:00:00"),
        ("createdTo", "Created", "<=", "23:59:59"),
    ] {
        if let Some(v) = not_empty(key) {
            // DateField::dataValue() of an ISO date
            let date = if is_iso_date(v) { v.to_string() } else { String::new() };
            wheres.push(format!("\"{col}\" {op} ?"));
            params.push(PhpValue::Str(format!("{date} {time}")));
            search = true;
        }
    }
    if let Some(category) = not_empty("appCategory") {
        let key = |k: &str| k.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
        let Some((_, exts)) = assets::APP_CATEGORIES.iter().rev().find(|(k, _)| key(k) == category) else {
            return Err(ActionError::Json(404));
        };
        wheres.push(format!("({})", exts.iter().map(|_| "\"Name\" LIKE ?").collect::<Vec<_>>().join(" OR ")));
        params.extend(exts.iter().map(|e| PhpValue::Str(format!("%{}", like_escape(e)))));
        search = true;
    }
    if !search {
        if let Some(child) = get("anyChildId") {
            let parent = files(ds, &format!("SELECT {} FROM \"File\" WHERE \"ID\" = ? LIMIT 1", columns()), &[PhpValue::Str(child.into())])
                .first()
                .map(|f| f.parent_id)
                .unwrap_or(0);
            if parent == 0 {
                return Err(ActionError::Fatal);
            }
            wheres.push("\"ID\" = ?".into());
            params.push(PhpValue::Int(parent));
        }
    }
    Ok((wheres.join(" AND "), params))
}

fn is_iso_date(v: &str) -> bool {
    let b = v.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// the LIKE wildcards of a PartialMatch / EndsWith value escaped
fn like_escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// AssetAdminFile::nestedFolderIDs()
fn nested_folder_ids(ds: &DataStore, ids: Vec<i64>, max_depth: i64) -> Vec<i64> {
    if max_depth == 0 || ids.is_empty() {
        return ids;
    }
    let sql = format!(
        "SELECT \"ID\" FROM \"File\" WHERE \"ClassName\" = ? AND \"ParentID\" IN ({})",
        ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ")
    );
    let mut params = vec![PhpValue::Str(assets::FOLDER_CLASS.into())];
    params.extend(ids.iter().map(|i| PhpValue::Int(*i)));
    let children: Vec<i64> = ds.prepared(&sql, &params).unwrap_or_default().iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect();
    if children.is_empty() {
        return ids;
    }
    let mut out = ids;
    out.extend(nested_folder_ids(ds, children, max_depth - 1));
    out
}
