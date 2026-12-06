//! `SilverStripe\CMS\Controllers\CMSMain` (cms/code/Controllers/CMSMain.php) – the Pages section.

use std::collections::HashMap;
use std::rc::Rc;

use admin::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
use admin::left_and_main::{add_i18n_javascript, menu_title, LeftAndMain, LEFT_AND_MAIN};
use framework::array_data::ArrayData;
use framework::control::{build_query, join_links, parse_query};
use framework::forms::label_field::LabelField;
use framework::forms::{Form, FormField};
use framework::json::Json;
use framework::php_serialize::PhpValue;
use framework::search::search_context_form::{SearchContextForm, SearchContextFormRef};
use framework::view::render::Renderer;
use framework::view::requirements::Requirements;
use framework::view::value::{Value, ViewData};
use framework::view::Engine;

use crate::controllers::{cms_page_edit_controller, cms_page_settings_controller};
use admin::admin_root_controller::{error_response, html_response, render_main};
use crate::forms::cms_main_add_form::CMSMainAddForm;
use framework::forms::form_request_handler::FormRequestHandler;
use framework::forms::tree_dropdown_field::TreeDropdownField;
use framework::forms::grid_field_form_field::GridFieldFormField;
use framework::forms::form_field::FieldRc;
use admin::batch_actions_form::batch_actions_form;
use framework::control::Response;
use framework::forms::FormRef;

/// The PHP class name of CMSMain.
pub const CMS_MAIN: &str = "SilverStripe\\CMS\\Controllers\\CMSMain";

/// CMSMain::CMS_RECORD_ICONS_ID
pub const CMS_RECORD_ICONS_ID: &str = "CMSRecordIcons";

/// CMSMain allowed_actions
pub const ALLOWED_ACTIONS: &[&str] = &[
    "add", "AddForm", "archive", "deleteitems", "DeleteItemsForm", "dialog", "duplicate", "duplicatewithchildren", "publishall",
    "publishitems", "PublishItemsForm", "submit", "EditForm", "schema", "getSearchForm", "TreeAsUL", "getshowdeletedsubtree",
    "savetreenode", "getsubtree", "updatetreenodes", "batchactions", "treeview", "listview", "ListViewForm", "childfilter",
];

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: CMS_MAIN,
    parent: LEFT_AND_MAIN,
    url_segment: Some("pages"),
    url_priority: 39,
    menu_title: Some("Pages"),
    menu_priority: 10.0,
    menu_icon_class: Some("font-icon-sitemap"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    model_class: Some("SilverStripe\\CMS\\Model\\SiteTree"),
    allowed_actions: ALLOWED_ACTIONS,
    init: Some(init),
    lookup: Some(lookup),
    edit_form: Some(edit_form),
    record_edit_form: Some(record_edit_form),
    action: Some(action),
    form_submit: Some(form_submit),
    pjax: Some(pjax),
    ..AdminClass::BASE
};

/// The PHP class name of SiteTree.
pub const SITE_TREE: &str = "SilverStripe\\CMS\\Model\\SiteTree";

/// DataObject::i18n_singular_name() / i18n_plural_name() of the SiteTree classes
pub fn i18n_singular_name(engine: &Engine, class: &str) -> String {
    let default = match class {
        "SilverStripe\\ErrorPage\\ErrorPage" => "Error Page",
        "SilverStripe\\CMS\\Model\\RedirectorPage" => "Redirector Page",
        "SilverStripe\\CMS\\Model\\VirtualPage" => "Virtual Page",
        _ => "Page",
    };
    engine.translate(&format!("{class}.SINGULARNAME"), default)
}

/// The plural name of a class (`<class>.PLURALNAME` translation, or its default).
pub fn i18n_plural_name(engine: &Engine, class: &str) -> String {
    let default = match class {
        "SilverStripe\\ErrorPage\\ErrorPage" => "Error Pages",
        "SilverStripe\\CMS\\Model\\RedirectorPage" => "Redirector Pages",
        "SilverStripe\\CMS\\Model\\VirtualPage" => "Virtual Pages",
        _ => "Pages",
    };
    engine.translate(&format!("{class}.PLURALNAME"), default)
}

/// CMSMain::TreeIsFiltered(): `!empty($request->getVar('q'))` – a non-empty string, or an array
/// (`q[…]`, even with empty values)
pub fn tree_is_filtered(c: &LeftAndMain) -> bool {
    parse_query(c.st.req.query.as_deref().unwrap_or("")).iter().any(|(k, v)| (k == "q" && !v.is_empty() && v != "0") || k.starts_with("q["))
}

/// CMSMain::LinkWithSearch(): keeps the `q` and `ParentID` request vars
pub fn link_with_search(c: &LeftAndMain, link: &str) -> String {
    let vars = parse_query(c.st.req.query.as_deref().unwrap_or(""));
    let q: Vec<(String, String)> = vars.iter().filter(|(k, _)| k.starts_with("q[")).cloned().collect();
    let parent = vars.iter().find(|(k, _)| k == "ParentID").map(|(_, v)| v.clone());
    let has = !q.is_empty() || parent.as_deref().is_some_and(|p| !p.is_empty() && p != "0");
    if !has {
        return join_links(&[link]);
    }
    let mut params = q;
    if let Some(p) = parent {
        params.push(("ParentID".into(), p));
    }
    join_links(&[link, &format!("?{}", build_query(&params))])
}

/// CMSMain::Link()
fn cms_link(action: &str) -> String {
    CLASS.link(action)
}

/// CMSMain::LinkListViewChildren()
pub fn link_list_view_children(parent_id: &str) -> String {
    format!("{}?ParentID={parent_id}", cms_link(""))
}

/// CMSMain::LinkRecordEdit()
pub fn link_record_edit(c: &LeftAndMain, id: Option<String>) -> String {
    let id = id.filter(|i| !i.is_empty() && i != "0").or_else(|| c.current_record_id().map(|i| i.to_string())).unwrap_or_default();
    link_with_search(c, &join_links(&[&cms_page_edit_controller::CLASS.link("show"), &id]))
}

/// CMSMain::currentRecord() (the page with currentRecordID())
fn current_record(c: &LeftAndMain) -> Option<Rc<cms_main_tree::TreePage>> {
    c.current_record_id().and_then(|id| cms_main_tree::record(&c.st.store, id).filter(|_| id > 0))
}

/// The current record as the CMSMain templates see it
struct CurrentRecordView(Vec<(&'static str, String, String)>);

impl framework::view::value::ViewData for CurrentRecordView {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            // DataObject::getStatusFlagMarkup()
            "statusflagmarkup" | "getstatusflagmarkup" => {
                let css = args.first().map(|a| a.raw(r)).unwrap_or_default();
                Some(Value::html(::reports::report::status_flag_markup(&self.0, &css)))
            }
            _ => None,
        }
    }
}

/// CMSMain::Breadcrumbs()
fn breadcrumbs(c: &LeftAndMain, engine: &Engine, unlinked: bool) -> Vec<Value> {
    let crumb = |title: String, link: Option<String>| {
        ArrayData::new([("Title", Value::text(title)), ("Link", link.map(Value::text).unwrap_or(Value::Bool(false)))]).value()
    };
    if !c.action.borrow().eq_ignore_ascii_case("index") {
        if let Some(record) = current_record(c) {
            // buildEditFormBreadcrumb(): each ancestor (root first) links to its own edit form
            return cms_main_tree::ancestors(&c.st.store, &record)
                .iter()
                .rev()
                .map(|a| {
                    let title = a.menu_title.clone().filter(|m| !m.is_empty()).or(a.title.clone()).unwrap_or_default();
                    crumb(title, (!unlinked).then(|| link_record_edit(c, Some(a.id.to_string()))))
                })
                .collect();
        }
    }
    let mut items = vec![crumb(menu_title(&CLASS, engine, true), (!unlinked).then(|| cms_link("")))];
    let vars = parse_query(c.st.req.query.as_deref().unwrap_or(""));
    let get_var = |name: &str| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).filter(|v| !v.is_empty() && v != "0");
    if tree_is_filtered(c) {
        items.push(crumb(engine.translate(&format!("{CMS_MAIN}.SEARCHRESULTS"), "Search results"), (!unlinked).then(|| cms_link(""))));
    } else if let Some(parent) = get_var("ParentID") {
        // buildListViewBreadcrumb(): the list view of each ancestor (root first)
        let parent_id = parent.trim().parse::<i64>().unwrap_or(0);
        if let Some(rec) = cms_main_tree::page(&c.st.store, parent_id) {
            let mut params: Vec<(String, String)> = ["view", "q"].iter().filter_map(|k| get_var(k).map(|v| (k.to_string(), v))).collect();
            for a in cms_main_tree::ancestors(&c.st.store, &rec).iter().rev() {
                params.retain(|(k, _)| k != "ParentID");
                params.push(("ParentID".into(), a.id.to_string()));
                let title = a.menu_title.clone().filter(|m| !m.is_empty()).or(a.title.clone()).unwrap_or_default();
                items.push(crumb(title, Some(join_links(&[&cms_link(""), &format!("?{}", build_query(&params))]))));
            }
        }
        // the parent is the "current" record of this view
        c.record_id.set(Some(parent_id));
    }
    items
}

const CMS_PAGE_HISTORY_VIEWER_CONTROLLER: &str = "SilverStripe\\VersionedAdmin\\Controllers\\CMSPageHistoryViewerController";

/// CMSMain::getSearchForm()
fn search_form(c: &LeftAndMain, engine: &Engine) -> SearchContextForm {
    let filters: Vec<(String, Json)> = parse_query(c.st.req.query.as_deref().unwrap_or(""))
        .into_iter()
        .filter_map(|(k, v)| k.strip_prefix("q[").and_then(|k| k.strip_suffix(']')).map(|k| (k.to_string(), Json::str(v))))
        .collect();
    let placeholder = engine.t(
        "SilverStripe\\ORM\\Search\\SearchContextForm.FILTERLABELTEXT",
        "Search \"{model}\"",
        &[("model", i18n_plural_name(engine, SITE_TREE))],
    );
    SearchContextForm::new(format!("{}_SearchForm", c.class.short_name()), c.link("SearchForm/schema"), "q", filters, vec![], placeholder)
}

/// Template methods of CMSMain
fn lookup(c: &Rc<LeftAndMain>, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let engine = r.engine;
    let arg = |i: usize| args.get(i).map(|a| a.raw(r));
    Some(match name {
        "treeisfiltered" => Value::Bool(tree_is_filtered(c)),
        "searchform" | "getsearchform" => Value::Obj(Rc::new(SearchContextFormRef(Rc::new(search_form(c, engine))))),
        "recordlist" => Value::html(c.render_with(&c.get_templates_with_suffix("_RecordList"), r, HashMap::new()).unwrap_or_default()),
        "linkrecords" => Value::text(cms_link("")),
        "linkrecordswithsearch" => Value::text(link_with_search(c, &cms_link(""))),
        "linktreeview" => Value::text(cms_link("")),
        "linklistview" => Value::text(link_with_search(c, &cms_link("listview"))),
        "linklistviewchildren" => Value::text(link_list_view_children(&arg(0).unwrap_or_default())),
        "linklistviewroot" => Value::text(link_list_view_children("0")),
        "linktreeviewdeferred" => Value::text(c.link("treeview")),
        "linklistviewdeferred" => Value::text(c.link("listview")),
        "linkrecordedit" => Value::text(link_record_edit(c, arg(0))),
        "linkwithsearch" => Value::text(link_with_search(c, &arg(0).unwrap_or_default())),
        "linkrecordadd" => {
            let mut link = c.link("add");
            if let Some(extra) = arg(0).filter(|e| !e.is_empty()) {
                link = join_links(&[&link, &extra]);
            }
            if let Some(ph) = arg(1).filter(|e| !e.is_empty()) {
                link.push(if link.contains('?') { '&' } else { '?' });
                link.push_str(&ph);
            }
            Value::text(link)
        }
        "breadcrumbs" => Value::List(Rc::new(breadcrumbs(c, engine, args.first().is_some_and(|a| a.truthy())))),
        "breadcrumbsbacklink" | "getbreadcrumbsbacklink" => {
            let b = breadcrumbs(c, engine, false);
            if b.len() < 2 {
                Value::text(cms_link(""))
            } else {
                b[b.len() - 2].call("link", &[], r).unwrap_or(Value::Null)
            }
        }
        "viewstate" => {
            let a = c.action.borrow().to_ascii_lowercase();
            match a.as_str() {
                "listview" | "treeview" => Value::text(a),
                _ => Value::text(arg(0).unwrap_or_else(|| "treeview".into())),
            }
        }
        "extratreetools" => Value::text(""),
        "showswitchview" => Value::Bool(true),
        "cmstreetitle" | "getcmstreetitle" => Value::text(cms_main_tree::cms_tree_title(&c.st.store, engine)),
        "addform" => Value::html(CMSMainAddForm::new(c, engine).form.for_template(r)),
        "listviewform" => Value::Obj(Rc::new(FormRef(Rc::new(crate::controllers::cms_main_list_view::list_view_form(c, r))))),
        "treeasul" => Value::html(cms_main_tree::tree_for(c, None, None, r)),
        "treehints" => Value::text(cms_main_tree::tree_hints(c, engine)),
        "batchactionsform" => Value::Obj(Rc::new(FormRef(Rc::new(batch_actions_form(c, &batch_action_list(c, engine), crate::controllers::left_and_main_batch_actions_extension::LeftAndMainBatchActionsExtension::update_batch_actions_form(), r))))),
        // getRecord('singleton'): the model singleton
        "getrecord" if arg(0).as_deref() == Some("singleton") => {
            ArrayData::new([("i18n_singular_name", Value::text(i18n_singular_name(engine, SITE_TREE)))]).value()
        }
        "tabidentifier" | "gettabidentifier" => Value::text("edit"),
        // currentRecord(): its truthiness and StatusFlagMarkup() (CMSBreadcrumbs.ss) are used by the templates
        "currentrecord" | "getcurrentrecord" => match current_record(c) {
            Some(page) => Value::Obj(Rc::new(CurrentRecordView(page.status_flags(engine)))),
            None => Value::Bool(false),
        },
        "linkrecordsettings" => match c.current_record_id() {
            Some(id) => Value::text(link_with_search(c, &join_links(&[&cms_page_settings_controller::CLASS.link("show"), &id.to_string()]))),
            None => Value::Null,
        },
        // LinkRecordHistory(): CMSPageHistoryViewerController (versioned-admin)
        "linkrecordhistory" => match (c.current_record_id(), admin::admin_controller::get(CMS_PAGE_HISTORY_VIEWER_CONTROLLER)) {
            (Some(id), Some(h)) => Value::text(link_with_search(c, &join_links(&[&h.link("show"), &id.to_string()]))),
            _ => Value::Null,
        },
        _ => return None,
    })
}

/// CMSMain::init() batch actions: CMSBatchActionHandler::batchActionList() (url segment, title)
fn batch_action_list(c: &LeftAndMain, engine: &Engine) -> Vec<(String, String)> {
    [
        ("archive", "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Archive.TITLE", "Unpublish and archive"),
        ("unpublish", "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Unpublish.UNPUBLISH_PAGES", "Unpublish"),
        ("publish", "SilverStripe\\CMS\\BatchActions\\CMSBatchAction_Publish.PUBLISH_PAGES", "Publish"),
    ]
    .iter()
    .map(|(seg, key, def)| (join_links(&[&c.link("batchactions"), seg]), engine.translate(key, def)))
    .collect()
}

/// CMSMain::getResponseNegotiator(): the ListViewForm fragment
fn pjax(c: &Rc<LeftAndMain>, fragment: &str, r: &Renderer) -> Option<Json> {
    match fragment {
        "ListViewForm" => Some(Json::Str(FormRef(Rc::new(crate::controllers::cms_main_list_view::list_view_form(c, r))).for_template(r))),
        _ => None,
    }
}

/// The CMSMain actions that only read
fn action(c: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    match action.to_ascii_lowercase().as_str() {
        // show(): LeftAndMain::getEditForm() returns Security::permissionFailure() (an HTTPResponse) for a
        // record the member can't view; the negotiator's form fragments then call forTemplate() on it – an
        // uncaught Error (500)
        "show" => {
            let id = params.get(1).and_then(|p| p.parse::<i64>().ok())?;
            let pjax = c.st.header("x-pjax").unwrap_or("");
            let uses_form = !c.st.is_ajax() || pjax.is_empty() || pjax.split(',').any(|f| matches!(f.trim(), "CurrentForm" | "Content"));
            let record = crate::model::site_tree_cms_fields::SiteTreeRecord::load(c, id)?;
            (uses_form && !record.can_view()).then(|| admin::admin_root_controller::exception_response(&c.st))
        }
        "treeview" => {
            if let Some(id) = params.get(1).filter(|p| !p.is_empty()) {
                c.record_id.set(Some(id.parse::<i64>().unwrap_or(0)));
            }
            let html = c.render_with(&c.get_templates_with_suffix("_TreeView"), r, HashMap::new()).unwrap_or_default();
            Some(html_response(200, html))
        }
        "getsubtree" => Some(html_response(200, cms_main_tree::getsubtree(c, r))),
        "updatetreenodes" => Some(admin::admin_root_controller::json_response(200, cms_main_tree::updatetreenodes(c, r))),
        // listview(): renderWith(_ListView)
        "listview" => {
            let html = c.render_with(&c.get_templates_with_suffix("_ListView"), r, HashMap::new()).unwrap_or_default();
            Some(html_response(200, html))
        }
        // add(): the AddForm, inside the CMS page unless ajax
        "add" => {
            let form = CMSMainAddForm::new(c, r.engine);
            let html = form.form.for_template(r);
            if c.st.is_ajax() {
                return Some(html_response(200, html));
            }
            let overlay = HashMap::from([("content".to_string(), Value::html(html))]);
            Some(html_response(200, render_main(c, r, overlay)))
        }
        "childfilter" => Some(childfilter(c, r)),
        // ListViewForm/field/Record: FormRequestHandler::handleField(), then GridField::index() –
        // gridFieldAlterAction() without a security token (disableSecurityToken()): the form, or the field
        // holder for `X-Pjax: CurrentField`
        "listviewform" if params.len() > 1 => {
            let not_available = |a: &str| Some(error_response(c, r, 404, &format!("Action '{a}' isn't available on this handler.")));
            if !params[1].eq_ignore_ascii_case("field") {
                return not_available(params[1]);
            }
            let name = params.get(2)?;
            if !name.eq_ignore_ascii_case("Record") {
                return (params.len() == 3).then(|| html_response(200, String::new()));
            }
            if let Some(a) = params.get(3) {
                // no GridField_URLHandler among the components: RequestHandler::handleAction()
                if !matches!(a.to_ascii_lowercase().as_str(), "index" | "gridfieldalteraction") {
                    return not_available(a);
                }
            }
            let (form, holder) = crate::controllers::cms_main_list_view::list_view(c, r);
            let body = if c.st.header("x-pjax") == Some("CurrentField") { holder } else { FormRef(Rc::new(form)).for_template(r) };
            Some(html_response(200, body))
        }
        // LeftAndMain::batchactions(): CMSBatchActionHandler for the SiteTree actions
        "batchactions" => Some(admin::cms_batch_action_handler::handle(
            c,
            r.engine,
            crate::batch_actions::ACTIONS,
            &params[1.min(params.len())..],
            check_security_token(c),
        )),
        // AddForm/field/$FieldName!/tree: FormRequestHandler::handleField(), then the field's tree action
        "addform" if params.len() > 1 => {
            // RequestHandler::handleAction() of FormRequestHandler / the field: an unknown action
            let not_available = |a: &str| Some(error_response(c, r, 404, &format!("Action '{a}' isn't available on this handler.")));
            if !params[1].eq_ignore_ascii_case("field") {
                return not_available(params[1]);
            }
            let form = CMSMainAddForm::new(c, r.engine);
            let handler = FormRequestHandler::new(form.form.clone());
            // FormRequestHandler::handleField(): no field – the null result of the action is an empty response, or
            // "I can't handle sub-URLs" when the URL goes on
            let Some(field) = params.get(2).and_then(|n| handler.handle_field(n)) else {
                return (params.len() == 3).then(|| html_response(200, String::new()));
            };
            let f = field.borrow();
            let tree = f.as_dyn().downcast_ref::<TreeDropdownField>()?;
            match params.get(3) {
                Some(a) if a.eq_ignore_ascii_case("tree") => {}
                Some(a) => return not_available(a),
                None => return None,
            }
            let var = |name: &str| c.st.get_var(name);
            let mut res = tree.tree(&var, params.get(4).copied(), cms_main_tree::NODE_THRESHOLD_LEAF, r);
            res.headers.push(("vary", "X-Forwarded-Protocol".into()));
            res.headers.push(("cache-control", admin::admin_root_controller::NO_CACHE.into()));
            Some(res)
        }
        // EditForm/$ID/field/$FieldName!/…: CMSMain::EditForm() sets the record, getEditForm() (the settings
        // form of CMSPageSettingsController), then LeftAndMainFormRequestHandler::handleField()
        "editform" if params.len() > 2 => edit_form_field(c, &params[1..], r),
        _ => None,
    }
}

/// The request of a field of the record's edit form: `$ID/field/$FieldName!/$Action/…` (TreeDropdownField /
/// TreeMultiselectField `tree`, SearchableMultiDropdownField `search`)
fn edit_form_field(c: &Rc<LeftAndMain>, params: &[&str], r: &Renderer) -> Option<Response> {
    use framework::forms::searchable_multi_dropdown_field::SearchableMultiDropdownField;
    use framework::forms::tree_multiselect_field::TreeMultiselectField;
    // RequestHandler::handleAction() of FormRequestHandler / the field: an unknown action
    let not_available = |a: &str| Some(error_response(c, r, 404, &format!("Action '{a}' isn't available on this handler.")));
    c.record_id.set(Some(params[0].parse::<i64>().unwrap_or(0)));
    let form = c.get_record_edit_form(r)?;
    if !params[1].eq_ignore_ascii_case("field") {
        return not_available(params[1]);
    }
    let handler = FormRequestHandler::new(form.clone());
    // FormRequestHandler::handleField(): no field – the null result of the action is an empty response, or
    // "I can't handle sub-URLs" when the URL goes on
    let Some(field) = params.get(2).and_then(|n| handler.handle_field(n)) else {
        return (params.len() == 3).then(|| html_response(200, String::new()));
    };
    // GridField::index(): the field URL itself
    if params.len() == 3 && field.borrow().as_dyn().downcast_ref::<GridFieldFormField>().is_some() {
        return Some(grid_field_index(c, &form, &field, r));
    }
    let action = params.get(3).copied()?;
    let f = field.borrow();
    let any = f.as_dyn();
    let var = |name: &str| c.st.get_var(name);
    let tree = any.downcast_ref::<TreeDropdownField>().or_else(|| any.downcast_ref::<TreeMultiselectField>().map(|m| &m.tree_dropdown_field));
    if let Some(tree) = tree {
        if !action.eq_ignore_ascii_case("tree") {
            return not_available(action);
        }
        let mut res = tree.tree(&var, params.get(4).copied(), cms_main_tree::NODE_THRESHOLD_LEAF, r);
        res.headers.push(("cache-control", admin::admin_root_controller::NO_CACHE.into()));
        return Some(res);
    }
    if let Some(upload) = any.downcast_ref::<asset_admin::forms::upload_field::UploadField>() {
        if !action.eq_ignore_ascii_case("upload") {
            return not_available(action);
        }
        return Some(upload_field_upload(c, upload, r));
    }
    if any.downcast_ref::<crate::forms::site_tree_url_segment_field::SiteTreeURLSegmentField>().is_some() {
        if !action.eq_ignore_ascii_case("suggest") {
            return not_available(action);
        }
        let id = params[0].parse::<i64>().unwrap_or(0);
        return Some(match crate::forms::site_tree_url_segment_field::SiteTreeURLSegmentField::suggest(&c.st.store, id, var("value").as_deref(), &r.engine.i18n) {
            Ok(json) => {
                let mut res = html_response(200, json);
                res.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("content-type"));
                res.headers.push(("content-type", "application/json".into()));
                res
            }
            Err(message) => error_response(c, r, 405, &message),
        });
    }
    if let Some(search) = any.downcast_ref::<SearchableMultiDropdownField>() {
        if !action.eq_ignore_ascii_case("search") {
            return not_available(action);
        }
        let mut res = search.search(var("term").as_deref(), check_security_token(c));
        res.headers.push(("cache-control", admin::admin_root_controller::NO_CACHE.into()));
        return Some(res);
    }
    not_available(action)
}

/// UploadField::upload() of a field of the edit form: 403 for a disabled or readonly field, 400 for a failed
/// CSRF check (the CMS error page), then the upload as a File of the record's relation class.
fn upload_field_upload(c: &Rc<LeftAndMain>, field: &asset_admin::forms::upload_field::UploadField, r: &Renderer) -> Response {
    use framework::forms::form_field::FormFieldTrait;
    if field.is_disabled() || field.is_readonly() {
        return error_response(c, r, 403, "");
    }
    if !check_security_token(c) {
        return error_response(c, r, 400, "");
    }
    // getRelationAutosetClass(null): the record's getRelationClass($name)
    let name = field.get_name();
    let relation_class = current_record(c).and_then(|record| {
        let class = record.class_name.clone();
        framework::orm::data_object_schema::DataObjectSchema::has_one_component(&class, &name)
            .or_else(|| framework::orm::data_object_schema::DataObjectSchema::has_many_component(&class, &name).map(|(c, _)| c))
    });
    let store = &c.st.store;
    let tmp = c.st.http.uploaded_file("Upload");
    let encode = |id: i64| match assets::File::by_id(store, id) {
        Some(file) => asset_admin::controller::asset_admin::get_object_from_data(c, file, r.engine),
        None => PhpValue::Null,
    };
    field.upload(store, tmp.as_ref(), relation_class.as_deref(), &r.engine.i18n, &encode)
}

/// GridField::index() → gridFieldAlterAction() of a GridField in the edit form (the lazy loading of the
/// "Dependent pages" list): the CSRF check, the posted GridState, then the field (`X-Pjax: CurrentField`) or the form.
/// Not ported: the alter actions (`action_gridFieldAlterAction?StateID=…` of the StateStore), the disabled
/// transformation of a readonly state.
fn grid_field_index(c: &Rc<LeftAndMain>, form: &Rc<framework::forms::form::Form>, field: &FieldRc, r: &Renderer) -> Response {
    if !check_security_token(c) {
        let message = r.engine.t(
            "SilverStripe\\Forms\\Form.CSRF_FAILED_MESSAGE",
            "There seems to have been a technical problem. Please click the back button, refresh your browser, and try again.",
            &[],
        );
        return error_response(c, r, 400, &message);
    }
    let name = field.borrow().get_name();
    let current_field = c.st.header("x-pjax") == Some("CurrentField");
    {
        let mut f = field.borrow_mut();
        let gf = f.downcast_mut::<GridFieldFormField>().expect("a GridField");
        gf.posted_state = c.st.http.request_var(&format!("{name}[GridState]"));
        gf.pjax_header = c.st.header("x-pjax").map(str::to_string);
    }
    let body = if current_field { field.borrow().field_holder(r, Default::default()) } else { form.for_template(r) };
    html_response(200, body)
}

/// Form::httpSubmission() of the AddForm (`admin/pages/AddForm`), then its action doAdd / doCancel
fn form_submit(c: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<Response> {
    // savetreenode is a plain action, dispatched here because its permission failure needs the session
    if action.eq_ignore_ascii_case("savetreenode") {
        return Some(savetreenode(c, r, session));
    }
    if action.eq_ignore_ascii_case("duplicate") || action.eq_ignore_ascii_case("duplicatewithchildren") {
        return Some(duplicate(c, r, params, action.eq_ignore_ascii_case("duplicatewithchildren"), session));
    }
    if action.eq_ignore_ascii_case("editform") {
        return edit_form_submit(c, params, r, session);
    }
    if !action.eq_ignore_ascii_case("addform") || params.len() > 1 {
        return None;
    }
    let form = CMSMainAddForm::new(c, r.engine);
    let handler = FormRequestHandler::new(form.form.clone());
    let sub = match handler.http_submission(&c.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        // httpError(): the CMS error page
        Err(res) if res.status >= 400 => return Some(error_response(c, r, res.status, &res.body)),
        Err(res) => return Some(res),
    };
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) {
        return Some(error_response(c, r, 404, "Could not find a suitable form-action callback function"));
    }
    Some(match func.to_ascii_lowercase().as_str() {
        "doadd" => form.do_add(c, &sub.vars, r.engine, session),
        _ => form.do_cancel(c),
    })
}

/// CMSMain::EditForm($request) submitted (`admin/pages/edit/EditForm/$ID`): Form::httpSubmission(), then
/// the action save / publish / unpublish / archive / delete
fn edit_form_submit(c: &Rc<LeftAndMain>, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<Response> {
    // EditForm/$ID/field/$FieldName!/…: the field's handler (a POST to UploadField::upload())
    if params.len() > 3 {
        return edit_form_field(c, &params[1..], r);
    }
    // the ID of the URL is the current record
    if let Some(id) = params.get(1) {
        c.record_id.set(Some(PhpValue::str(*id).to_int()));
    }
    // getEditForm() of the controller (CMSPageSettingsController: the settings fields); without a record the
    // EmptyForm (no fields or actions to submit)
    let get_edit_form = c.class.record_edit_form.unwrap_or(record_edit_form);
    let form = get_edit_form(c, r).unwrap_or_else(|| {
        framework::forms::form::Form::new(
            &[],
            "EditForm",
            None,
            None,
            None,
            Some(framework::forms::form::SecurityToken { name: "SecurityID".into(), value: c.st.security_id.clone() }),
        )
    });
    // checkAccessAction() of the controller for its own methods: the action handlers are CMSMain's, and of
    // them only `archive` is in CMSMain's allowed_actions
    let check: Rc<dyn Fn(&str) -> Option<bool>> = Rc::new(|f: &str| {
        const METHODS: [&str; 9] = ["save", "revert", "delete", "archive", "publish", "unpublish", "rollback", "dorollback", "restore"];
        let f = f.to_ascii_lowercase();
        METHODS.contains(&f.as_str()).then(|| f == "archive")
    });
    // LeftAndMain::getEditForm(): setValidationResponseCallback() – for an ajax request the negotiated response
    // with the validated form and the ValidationResult
    let failed: Rc<std::cell::RefCell<Option<framework::forms::validation::ValidationResult>>> = Rc::default();
    if c.st.is_ajax() {
        let keep = failed.clone();
        form.set_validation_response_callback(Some(Rc::new(move |result: &framework::forms::validation::ValidationResult| {
            *keep.borrow_mut() = Some(result.clone());
            Some(Response { status: 200, headers: vec![], body: String::new() })
        })));
    }
    let handler = FormRequestHandler::new(form.clone()).with_controller(&c.class.class, check);
    let sub = match handler.http_submission(&c.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(_) if failed.borrow().is_some() => {
            let result = failed.borrow().clone().expect("the validation result");
            form.load_messages_from(&result);
            let html = form.for_template(r);
            let validation = format!(
                "<script type=\"application/json\">{{\"isValid\":{},\"messages\":{}}}</script>",
                result.is_valid(),
                result.get_messages().json_encode()
            );
            use framework::control::pjax_response_negotiator::{respond, Negotiated};
            use framework::json::Json;
            return Some(match respond(c.st.header("x-pjax"), c.st.is_ajax(), true, |f| match f {
                "CurrentForm" => Some(Json::Str(html.clone())),
                "ValidationResult" => Some(Json::Str(validation.clone())),
                _ => c.pjax_fragment(f, r),
            }) {
                Negotiated::Default => admin::admin_root_controller::html_response(200, admin::admin_root_controller::render_main(c, r, Default::default())),
                Negotiated::Json(body) => admin::admin_root_controller::json_response(200, body),
                Negotiated::Error(code, msg) => error_response(c, r, code, &msg),
            });
        }
        Err(res) if res.status >= 400 => return Some(error_response(c, r, res.status, &res.body)),
        Err(res) => return Some(res),
    };
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) {
        return Some(error_response(c, r, 404, "Could not find a suitable form-action callback function"));
    }
    let data_id = sub.vars.get("ID").map(|v| v.to_php_string());
    let res = match func.to_ascii_lowercase().as_str() {
        "revert" => edit_form_revert(c, r, data_id.as_deref(), session),
        // rollback(): doRollback() of the current record without a version (the VersionID URL param)
        "rollback" => do_rollback(c, r, c.record_id.get().unwrap_or(0), None, session),
        "restore" => edit_form_restore(c, r, data_id.as_deref()),
        _ => {
            let data_id = data_id.unwrap_or_default();
            match func.to_ascii_lowercase().as_str() {
        "save" => edit_form_save(c, r, &form, &data_id, false, session),
        "publish" => edit_form_save(c, r, &form, &data_id, true, session),
        "unpublish" | "archive" | "delete" => edit_form_remove(c, r, &func.to_ascii_lowercase(), &data_id, session),
        _ => Err((500, String::new())),
            }
        }
    };
    Some(match res {
        Ok(res) => res,
        Err((code, msg)) => error_response(c, r, code, &msg),
    })
}

/// The X-Status header of an action and the negotiated response (`getResponseNegotiator()->respond()`)
fn respond_with_status(c: &Rc<LeftAndMain>, r: &Renderer, message: &str) -> Response {
    let mut res = admin::admin_root_controller::negotiate(c, r);
    res.headers.push(("x-status", framework::control::rawurlencode(message)));
    res
}

/// The response of an action that sets `X-Pjax: Content` on the request and the response (duplicate,
/// doRollback): the negotiated Content fragment of the current record, with the X-Status header
fn respond_content_with_status(c: &Rc<LeftAndMain>, r: &Renderer, message: &str) -> Response {
    use framework::control::pjax_response_negotiator::{respond, Negotiated};
    let mut res = match respond(Some("Content"), c.st.is_ajax(), true, |f| c.pjax_fragment(f, r)) {
        Negotiated::Default => html_response(200, render_main(c, r, HashMap::new())),
        Negotiated::Json(body) => admin::admin_root_controller::json_response(200, body),
        Negotiated::Error(code, msg) => error_response(c, r, code, &msg),
    };
    res.headers.push(("x-status", framework::control::rawurlencode(message)));
    res.headers.push(("x-pjax", "Content".to_string()));
    res
}

/// CMSMain::duplicate() / duplicatewithchildren() (`admin/pages/duplicate/$ID`): a copy of the page (and
/// its children) – after the original's siblings, or under the `parentID` GET var
fn duplicate(c: &Rc<LeftAndMain>, r: &Renderer, params: &[&str], with_children: bool, session: &mut framework::control::session::Session) -> Response {
    use crate::model::site_tree::SiteTree;
    let store = &c.st.store;
    // Protect against CSRF on destructive action
    if !check_security_token(c) {
        return error_response(c, r, 400, "");
    }
    let id = params.get(1).copied().unwrap_or("");
    let method = if with_children { "duplicatewithchildren" } else { "duplicate" };
    if matches!(id, "" | "0") || !PhpValue::str(id).is_numeric() {
        return html_response(400, format!("CMSMain::{method}() Bad ID: '{id}'"));
    }
    let n = PhpValue::str(id).to_int();
    let err = |e: framework::orm::data_object::OrmError| error_response(c, r, 500, &e.message);
    let record = match framework::orm::data_object::DataObject::get_by_id(store, SITE_TREE, n) {
        Ok(rec) => rec.filter(|rec| rec.id() != 0),
        Err(e) => return err(e),
    };
    // canCreate(null, ['Parent' => getParent() ?? SiteTree::create()])
    if let Some(rec) = &record {
        let parent = cms_main_tree::page(store, rec.get_field("ParentID").to_int());
        if !cms_main_tree::can_create(store, c.st.member.as_deref(), parent.as_deref()) {
            return admin::admin_root_controller::permission_failure(c, false, r.engine, session);
        }
    }
    let Some(record) = record else { return error_response(c, r, 404, &format!("Bad record ID #{id}")) };
    let new_record = if with_children {
        SiteTree::duplicate_with_children(store, &record)
    } else {
        SiteTree::duplicate(store, &record).and_then(|mut new| {
            // ParentID can be hard-set in the URL. This is useful for pages with multiple parents
            if let Some(parent_id) = c.st.http.get_var("parentID").filter(|p| PhpValue::str(p).is_numeric()) {
                new.set(store, "ParentID", PhpValue::Str(parent_id));
                new.write(store)?;
            }
            Ok(new)
        })
    };
    let new_record = match new_record {
        Ok(new) => new,
        Err(e) => return err(e),
    };
    cms_main_tree::flush_cache(store);
    c.record_id.set(Some(n));
    let message = if with_children {
        record_message(r, "DUPLICATED_RECORD_WITH_CHILDREN", "Duplicated {name} \"{title}\" and children", &new_record)
    } else {
        record_message(r, "DUPLICATED_RECORD", "Duplicated {name} \"{title}\"", &new_record)
    };
    respond_content_with_status(c, r, &message)
}

/// CMSMain::doRollback(): the latest version back to a version (rollbackRecursive()), or without one to
/// the live record (doRevertToLive(), then publishRecursive())
fn do_rollback(c: &Rc<LeftAndMain>, r: &Renderer, id: i64, version: Option<i64>, session: &mut framework::control::session::Session) -> Result<Response, (u16, String)> {
    let store = &c.st.store;
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    let record = versioned::versioned::get_latest_version(store, SITE_TREE, id).map_err(err)?;
    if let Some(rec) = &record {
        let can_edit = cms_main_tree::page(store, rec.id())
            .or_else(|| cms_main_tree::page_not_on_draft(store, rec.id(), false))
            .is_some_and(|p| cms_main_tree::can_edit(store, c.st.member.as_deref(), &p));
        if !can_edit {
            return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
        }
    }
    let Some(mut record) = record else { return Err((500, String::new())) };
    let message = match version.filter(|v| *v != 0) {
        Some(v) => {
            versioned::recursive_publishable::rollback_recursive(store, &mut record, Some(versioned::versioned::VersionRef::Number(v))).map_err(err)?;
            r.engine.t(&format!("{LEFT_AND_MAIN}.ROLLEDBACK_VERSION"), "Rolled back to version #{version}.", &[("version", v.to_string())])
        }
        None => {
            versioned::versioned::do_revert_to_live(store, &mut record).map_err(err)?;
            versioned::recursive_publishable::publish_recursive(store, &mut record, crate::batch_actions::translator(r.engine)).map_err(err)?;
            r.engine.translate(&format!("{LEFT_AND_MAIN}.ROLLEDBACK_PUBLISHED"), "Rolled back to published version.")
        }
    };
    cms_main_tree::flush_cache(store);
    Ok(respond_content_with_status(c, r, &message))
}

/// `{name} "{title}"` messages of LeftAndMain (SAVED_RECORD, PUBLISHED_RECORD …)
fn record_message(r: &Renderer, key: &str, default: &str, record: &framework::orm::data_object::DataObject) -> String {
    r.engine.t(
        &format!("{LEFT_AND_MAIN}.{key}"),
        default,
        &[("name", i18n_singular_name(r.engine, record.class())), ("title", record.get_str("Title"))],
    )
}

/// CMSMain::save() (publish(): with `$data['publish']`)
fn edit_form_save(
    c: &Rc<LeftAndMain>,
    r: &Renderer,
    form: &Rc<framework::forms::form::Form>,
    id: &str,
    publish: bool,
    session: &mut framework::control::session::Session,
) -> Result<Response, (u16, String)> {
    use crate::model::site_tree_cms_fields::SiteTreeRecord;
    let store = &c.st.store;
    // Existing or new record? (new records are created by the AddForm; `new-…` IDs are not ported)
    if id.starts_with("new") {
        return Err((400, String::new()));
    }
    let n = PhpValue::str(id).to_int();
    let Some(record) = SiteTreeRecord::load(c, n) else { return Err((404, format!("Bad record ID #{id}"))) };
    // Check edit permissions
    if !record.can_edit() {
        return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
    }
    // Check publishing permissions
    if publish && !record.can_publish() {
        return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
    }
    let mut obj = record.obj.clone();
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    // writeWithoutVersion()
    if obj.get_str("ObsoleteClassName").is_empty() {
        versioned::versioned::set_next_write_without_version(&mut obj, true);
        obj.write(store).map_err(err)?;
    }
    // save form data into record (a ClassName change is the settings form's: newClassInstance() not ported)
    form.save_into(store, &mut obj).map_err(err)?;
    obj.write(store).map_err(err)?;
    let message = if publish {
        versioned::recursive_publishable::publish_recursive(store, &mut obj, crate::batch_actions::translator(r.engine)).map_err(err)?;
        record_message(r, "PUBLISHED_RECORD", "Published {name} \"{title}\"", &obj)
    } else {
        record_message(r, "SAVED_RECORD", "Saved {name} \"{title}\"", &obj)
    };
    cms_main_tree::flush_cache(store);
    Ok(respond_with_status(c, r, &message))
}

/// CMSMain::revert(): roll the draft back to the live record (doRevertToLive())
fn edit_form_revert(c: &Rc<LeftAndMain>, r: &Renderer, id: Option<&str>, session: &mut framework::control::session::Session) -> Result<Response, (u16, String)> {
    let store = &c.st.store;
    let Some(id) = id else { return Err((400, "Please pass an ID in the form content".into())) };
    let id = PhpValue::str(id).to_int();
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    if versioned::versioned::get_latest_version(store, SITE_TREE, id).map_err(err)?.is_none() {
        return Err((400, format!("Record #{id} not found")));
    }
    let record = versioned::versioned::get_by_stage(SITE_TREE, framework::orm::Stage::Live).by_id(store, id).map_err(err)?;
    // a user can restore a record without publication rights, as it just adds a new draft state
    // (this action should just be available when the record has been "deleted from draft")
    if record.is_some() {
        let can_edit = cms_main_tree::page_not_on_draft(store, id, true).is_some_and(|p| cms_main_tree::can_edit(store, c.st.member.as_deref(), &p));
        if !can_edit {
            return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
        }
    }
    let Some(mut record) = record.filter(|r| r.id() != 0) else { return Err((404, format!("Bad record ID #{id}"))) };
    versioned::versioned::do_revert_to_live(store, &mut record).map_err(err)?;
    cms_main_tree::flush_cache(store);
    Ok(respond_with_status(c, r, &record_message(r, "RESTORED_RECORD", "Restored {name} \"{title}\"", &record)))
}

/// CMSMain::restore(): restore an archived record (its latest version) to draft (doRestoreToStage())
fn edit_form_restore(c: &Rc<LeftAndMain>, r: &Renderer, id: Option<&str>) -> Result<Response, (u16, String)> {
    let store = &c.st.store;
    let plain = |body: String| admin::admin_root_controller::html_response(400, body);
    let Some(id) = id.filter(|id| PhpValue::str(*id).is_numeric()) else { return Ok(plain("Please pass an ID in the form content".into())) };
    let id = PhpValue::str(id).to_int();
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    let Some(mut restored) = versioned::versioned::get_latest_version(store, SITE_TREE, id).map_err(err)? else {
        return Ok(plain(format!("Record #{id} not found")));
    };
    let restored = crate::model::site_tree::SiteTree::do_restore_to_stage(store, &mut restored).map_err(err)?.unwrap_or(restored);
    cms_main_tree::flush_cache(store);
    Ok(respond_with_status(c, r, &record_message(r, "RESTORED_RECORD", "Restored {name} \"{title}\"", &restored)))
}

/// CMSMain::unpublish() / archive() / delete()
fn edit_form_remove(c: &Rc<LeftAndMain>, r: &Renderer, action: &str, id: &str, session: &mut framework::control::session::Session) -> Result<Response, (u16, String)> {
    use crate::model::site_tree_cms_fields::SiteTreeRecord;
    let store = &c.st.store;
    let n = PhpValue::str(id).to_int();
    let Some(record) = SiteTreeRecord::load(c, n) else {
        let id = if action == "unpublish" { n.to_string() } else { id.to_string() };
        return Err((404, format!("Bad record ID #{id}")));
    };
    let allowed = match action {
        "unpublish" => record.can_unpublish(),
        _ => record.can_delete(),
    };
    if !allowed {
        return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
    }
    let mut obj = record.obj.clone();
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    let message = match action {
        "unpublish" => {
            versioned::versioned::do_unpublish(store, &mut obj).map_err(err)?;
            record_message(r, "UNPUBLISHED_RECORD", "Unpublished {name} \"{title}\"", &obj)
        }
        "archive" => {
            versioned::versioned::do_archive(store, &mut obj).map_err(err)?;
            record_message(r, "ARCHIVED_RECORD", "Archived {name} \"{title}\"", &obj)
        }
        _ => {
            obj.delete(store).map_err(err)?;
            record_message(r, "ARCHIVED_RECORD", "Archived {name} \"{title}\"", &obj)
        }
    };
    cms_main_tree::flush_cache(store);
    Ok(respond_with_status(c, r, &message))
}

/// SecurityToken::checkRequest(): the `X-SecurityID` header or the `SecurityID` request var
pub fn check_security_token(c: &LeftAndMain) -> bool {
    let st = &c.st;
    let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
    !st.security_id.is_empty() && token.as_deref() == Some(st.security_id.as_str())
}

/// CMSMain::savetreenode(): move a page in the tree (ParentID, then the sort order of its siblings)
fn savetreenode(c: &Rc<LeftAndMain>, r: &Renderer, session: &mut framework::control::session::Session) -> Response {
    let engine = r.engine;
    let store = &c.st.store;
    let member = c.st.member.as_deref();
    if !check_security_token(c) {
        return error_response(c, r, 400, "");
    }
    // canOrganiseTree(): Permission::check('SITETREE_REORGANISE')
    if !member.is_some_and(|m| m.check(&["SITETREE_REORGANISE"])) {
        let msg = engine.translate(&format!("{CMS_MAIN}.CANT_REORGANISE2"), "You do not have permission to rearange the tree. Your change was not saved.");
        return error_response(c, r, 403, &msg);
    }
    let var = |n: &str| c.st.http.request_var(n);
    let is_numeric = |v: &Option<String>| v.as_deref().is_some_and(|s| PhpValue::str(s).is_numeric());
    let (id, parent_id) = (var("ID"), var("ParentID"));
    if !is_numeric(&id) || !is_numeric(&parent_id) {
        return error_response(c, r, 400, "");
    }
    let parent_id = parent_id.unwrap_or_default();
    let id = PhpValue::str(id.unwrap_or_default()).to_int();
    // Check record exists in the DB
    let node = framework::orm::data_object::DataObject::get_by_id(store, SITE_TREE, id).ok().flatten();
    let Some(mut node) = node else {
        let msg = engine.translate(
            &format!("{CMS_MAIN}.PLEASESAVE2"),
            "Please Save Record: This record could not be updated because it hasn't been saved yet.",
        );
        return error_response(c, r, 500, &msg);
    };
    // Check top level permissions
    let is_root = node.get_field("ParentID").to_int() == 0;
    if (parent_id == "0" || is_root) && !member.is_some_and(|m| cms_main_tree::can_create_top_level(store, m)) {
        let msg = engine.translate(
            &format!("{CMS_MAIN}.CANT_REORGANISE_TOPLEVEL"),
            "You do not have permission to alter Top level records. Your change was not saved.",
        );
        return error_response(c, r, 403, &msg);
    }
    let sibling_ids = c.st.http.request_vars_array().get("SiblingIDs").cloned();
    let tree_title = |id: i64| {
        cms_main_tree::flush_cache(store);
        cms_main_tree::page(store, id).map(|p| cms_main_tree::record_tree_markup(store, member, &p, engine)).unwrap_or_default()
    };
    let can_edit = cms_main_tree::page(store, id).is_some_and(|p| cms_main_tree::can_edit(store, member, &p));
    if !can_edit {
        return admin::admin_root_controller::permission_failure(c, true, engine, session);
    }
    let mut modified: Vec<(String, Json)> = vec![];
    let mut status: Option<String> = None;
    let reorganised = || engine.translate(&format!("{CMS_MAIN}.REORGANISATIONSUCCESSFUL2"), "Reorganised the tree successfully.");
    // Update hierarchy (only if ParentID changed)
    let parent_changed = !PhpValue::str(parent_id.clone()).loose_eq(&node.get_field("ParentID"));
    let write = |node: &mut framework::orm::data_object::DataObject, modified: &mut Vec<(String, Json)>| -> Result<(), Response> {
        node.write(store).map_err(|e| admin::admin_root_controller::plain_error(500, &e.to_string()))?;
        let entry = Json::Map(vec![("TreeTitle".into(), Json::Str(tree_title(node.id())))]);
        match modified.iter_mut().find(|(k, _)| *k == node.id().to_string()) {
            Some(e) => e.1 = entry,
            None => modified.push((node.id().to_string(), entry)),
        }
        Ok(())
    };
    if parent_changed {
        let pid = PhpValue::str(parent_id.clone()).to_int();
        node.set(store, "ParentID", PhpValue::Int(pid));
        if let Err(res) = write(&mut node, &mut modified) {
            return res;
        }
        status = Some(reorganised());
    }
    // Update sorting
    if let Some(PhpValue::Array(siblings)) = sibling_ids {
        let mut counter = 0;
        for (_, sid) in siblings {
            if sid.loose_eq(&PhpValue::Int(node.id())) {
                counter += 1;
                node.set(store, "Sort", PhpValue::Int(counter));
                if let Err(res) = write(&mut node, &mut modified) {
                    return res;
                }
            } else if sid.is_numeric() {
                // Nodes that weren't "actually moved": a direct SQL update
                counter += 1;
                let _ = store.prepared_exec(
                    "UPDATE \"SiteTree\" SET \"Sort\" = ? WHERE \"ID\" = ?",
                    &[PhpValue::Int(counter), sid.clone()],
                );
            }
        }
        status = Some(reorganised());
    }
    let mut res = html_response(200, Json::Map(vec![("modified".into(), if modified.is_empty() { Json::List(vec![]) } else { Json::Map(modified) })]).encode());
    res.headers.retain(|(k, _)| *k != "content-type");
    res.headers.insert(0, ("content-type", "application/json".into()));
    if let Some(s) = status {
        res.headers.push(("x-status", framework::control::rawurlencode(&s)));
    }
    res
}

/// CMSMain::childfilter(): the page classes that cannot be created under `?ParentID`
fn childfilter(c: &Rc<LeftAndMain>, r: &Renderer) -> Response {
    let store = &c.st.store;
    let parent_id = c.st.get_var("ParentID").and_then(|p| p.trim().parse::<i64>().ok()).unwrap_or(0);
    let Some(parent) = cms_main_tree::page(store, parent_id) else {
        // httpError(404): an ajax request gets the plain-text body that PHP answers (the friendly error title)
        let msg = if c.st.is_ajax() { "There has been an error" } else { "" };
        return error_response(c, r, 404, msg);
    };
    let member = c.st.member.as_deref();
    let disallowed: Vec<Json> = cms_main_tree::ALLOWED_SUB_CLASSES
        .iter()
        .filter(|_| !cms_main_tree::can_create(store, member, Some(&parent)))
        .map(|class| Json::str(*class))
        .collect();
    let mut res = html_response(200, Json::List(disallowed).encode());
    res.headers.retain(|(k, _)| *k != "content-type");
    res.headers.insert(0, ("content-type", "application/json; charset=utf-8".into()));
    res
}

/// CMSMain::getEditForm() of the current record (None: no record, see `edit_form`)
pub fn record_edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Option<Rc<framework::forms::form::Form>> {
    record_edit_form_with(c, r, false)
}

/// CMSMain::getEditForm($id, $fields): `settings` = CMSPageSettingsController::getEditForm() (the record's
/// getSettingsFields())
pub fn record_edit_form_with(c: &Rc<LeftAndMain>, r: &Renderer, settings: bool) -> Option<Rc<framework::forms::form::Form>> {
    use crate::model::site_tree_cms_fields::SiteTreeRecord;
    use framework::forms::form_field::rc;
    use framework::forms::hidden_field::HiddenField;
    // Get record
    let id = c.current_record_id()?;
    let record = SiteTreeRecord::load(c, id)?;
    // LeftAndMain::getEditForm(): Security::permissionFailure() when the record can't be viewed (show()
    // answers with the resulting 500, see `action`)
    if !record.can_view() {
        return None;
    }
    // Check parent form can be generated
    let fields = settings.then(|| record.get_settings_fields(c, r.engine));
    let form = c.get_edit_form_for_record(&record, fields, true, r);
    let fields = form.fields();

    // Add extra fields
    fields.push(rc(HiddenField::new("ID", Some(PhpValue::Bool(false)), PhpValue::Int(id))));
    fields.push(rc(HiddenField::new("ArchiveWarningMessage", None, PhpValue::Str(record.archive_warning_message(r.engine)))));
    let tree_title = cms_main_tree::record_tree_markup(&c.st.store, c.st.member.as_deref(), &record.tree, r.engine);
    fields.push(rc(HiddenField::new("TreeTitle", Some(PhpValue::Bool(false)), PhpValue::Str(tree_title))));

    // Added in-line to the form, but plucked into different view by LeftAndMain.Preview.js upon load:
    // LeftAndMain::getEditForm() added the SilverStripeNavigator field already

    // getCMSActions() again with setUseButtonTag(true) on its data fields: that list is not set on the form
    // (the form keeps the actions of LeftAndMain::getEditForm())

    form.add_extra_class(&format!("center {}", c.base_css_classes()));
    // Set validation exemptions for specific actions
    form.set_validation_exempt_actions(&["restore", "revert", "deletefromlive", "delete", "unpublish", "rollback", "doRollback", "archive"]);

    // Announce the capability so the frontend can decide whether to allow preview or not.
    form.add_extra_class("cms-previewable");
    form.add_extra_class("fill-height flexbox-area-grow");

    if !record.can_edit() || !record.is_on_draft() {
        form.set_fields(form.fields().make_readonly());
    }
    form.fields().set_form(&form);

    // Use <controller>/<form>/<record id> for the form action and field links
    form.set_request_handler_extra(vec![id.to_string()]);
    Some(form)
}

/// CMSMain::getEditForm() without a record: EmptyForm() with the "doesn't exist" label
fn edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    let mut form = c.empty_form();
    let label = LabelField::new(
        "RecordDoesntExistLabel",
        Some(PhpValue::Str(r.engine.translate(&format!("{CMS_MAIN}.RECORDNOTEXISTS"), "This record doesn't exist"))),
    );
    // the field of the EditForm: its ID is Form_EditForm_<name>
    let owner = framework::forms::form::Form::new(&[], "EditForm", None, None, None, None);
    let label = framework::forms::form_field::rc(label);
    label.borrow_mut().set_form(Some(Rc::downgrade(&owner)));
    let label = label.borrow().field_holder(r, Default::default());
    // setFields(): the label replaces the fields (the SecurityID field is added back on render)
    let security = form.fields.pop();
    form.fields = vec![Rc::new(FormField::literal("RecordDoesntExistLabel", label.trim()))];
    form.fields.extend(security);
    form
}

/// CMSMain::init() after parent::init()
fn init(req: &AdminRequest, engine: &Engine, r: &mut Requirements) {
    r.javascript("silverstripe/cms: client/dist/js/bundle.js");
    r.javascript("silverstripe/cms: client/dist/js/SilverStripeNavigator.js");
    r.css("silverstripe/cms: client/dist/styles/bundle.css", None);
    add_i18n_javascript("silverstripe/cms: client/lang", &req.locale, engine, r);
}

/// CMSMain::providePermissions()
pub fn provide_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    vec![admin::left_and_main::section_permission(
        e,
        &CLASS,
        "CMS_ACCESS_CMSMain",
        Some(e.t(
            &format!("{}.ACCESS_HELP", CLASS.class),
            "Allow viewing of the section containing page tree and content. View and edit permissions can be handled through page specific dropdowns, as well as the separate \"Content permissions\".",
            &[],
        )),
        // below "CMS_ACCESS_LeftAndMain", but above everything else
        -99,
    )]
}

/// SiteTree::providePermissions()
pub fn site_tree_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    use framework::security::permission::PermissionDef;
    const ST: &str = "SilverStripe\\CMS\\Model\\SiteTree";
    const P: &str = "SilverStripe\\Security\\Permission";
    let roles = e.t(&format!("{P}.PERMISSIONS_CATEGORY"), "Roles and access permissions", &[]);
    let content = e.t(&format!("{P}.CONTENT_CATEGORY"), "Content permissions", &[]);
    let t = |k: &str, d: &str| e.t(&format!("{ST}.{k}"), d, &[]);
    vec![
        PermissionDef::new(
            "SITETREE_GRANT_ACCESS",
            t("PERMISSION_GRANTACCESS_DESCRIPTION", "Manage access rights for content"),
            roles,
            Some(t("PERMISSION_GRANTACCESS_HELP", "Allow setting of page-specific access restrictions in the \"Pages\" section.")),
            100,
        ),
        PermissionDef::new(
            "SITETREE_VIEW_ALL",
            t("VIEW_ALL_DESCRIPTION", "View any page"),
            content.clone(),
            Some(t("VIEW_ALL_HELP", "Ability to view any page on the site, regardless of the settings on the Access tab.  Requires the \"Access to 'Pages' section\" permission")),
            -100,
        ),
        PermissionDef::new(
            "SITETREE_EDIT_ALL",
            t("EDIT_ALL_DESCRIPTION", "Edit any page"),
            content.clone(),
            Some(t("EDIT_ALL_HELP", "Ability to edit any page on the site, regardless of the settings on the Access tab.  Requires the \"Access to 'Pages' section\" permission")),
            -50,
        ),
        PermissionDef::new(
            "SITETREE_REORGANISE",
            t("REORGANISE_DESCRIPTION", "Change site structure"),
            content.clone(),
            Some(t("REORGANISE_HELP", "Rearrange pages in the site tree through drag&drop.")),
            100,
        ),
        PermissionDef::new(
            "VIEW_DRAFT_CONTENT",
            t("VIEW_DRAFT_CONTENT", "View draft content"),
            content,
            Some(t("VIEW_DRAFT_CONTENT_HELP", "Applies to viewing pages outside of the CMS in draft mode. Useful for external collaborators without CMS access.")),
            100,
        ),
    ]
}

// ---------------------------------------------------------------------------------------------
// cms_main_list_view
// ---------------------------------------------------------------------------------------------

pub mod cms_main_list_view {
//! CMSMain::ListViewForm() (cms/code/Controllers/CMSMain.php) – the pages of one level as a
//! GridField (list view of the Pages section).

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use framework::control::parse_query;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, GridModel, GridPagedSource, GridRecord, TRUE_ATTR};
use framework::orm::data_list::DataList;
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::{
    grid_field_levelup::GridFieldLevelup, grid_field_paginator::GridFieldPaginator, grid_field_sortable_header::GridFieldSortableHeader,
};
use framework::forms::{Form, FormField};
use framework::json::Json;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::parse_date;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};

use crate::controllers::cms_main::{i18n_singular_name, link_list_view_children, link_record_edit, SITE_TREE};
use crate::controllers::cms_main_tree::{self, TreePage};

/// CMSMain.page_length
pub fn page_length() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\CMS\\Controllers\\CMSMain").get_int("page_length").unwrap_or(0)
}

/// A SiteTree record of the list
struct ListRecord {
    page: Rc<TreePage>,
    last_edited: Value,
    singular_name: String,
}

impl GridRecord for ListRecord {
    fn id(&self) -> i64 {
        self.page.id
    }

    fn class_name(&self) -> String {
        self.page.class_name.clone()
    }

    fn field(&self, name: &str) -> Value {
        match name {
            "Title" => self.page.title.clone().map(Value::varchar).unwrap_or(Value::Null),
            "MenuTitle" => self.page.menu_title.clone().map(Value::varchar).unwrap_or(Value::Null),
            "LastEdited" => self.last_edited.clone(),
            "i18n_singular_name" => Value::text(self.singular_name.as_str()),
            "ParentID" => Value::Int(self.page.parent_id),
            _ => Value::Null,
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `SiteTree::get()->filter('ParentID', $parentID)` (draft, default sort)
fn list(c: &LeftAndMain, parent_id: i64, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let store = &c.st.store;
    let mut last_edited: HashMap<i64, Value> = HashMap::new();
    if let Ok(rows) = store.prepared("SELECT `ID`, `LastEdited` FROM `SiteTree` WHERE `ParentID` = ?", &[PhpValue::Int(parent_id)]) {
        for row in rows {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let v = get("LastEdited").as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
            last_edited.insert(get("ID").as_int().unwrap_or(0), v);
        }
    }
    cms_main_tree::children(store, parent_id)
        .iter()
        .map(|p| {
            Rc::new(ListRecord {
                page: p.clone(),
                last_edited: last_edited.get(&p.id).cloned().unwrap_or(Value::Null),
                singular_name: i18n_singular_name(r.engine, &p.class_name),
            }) as Rc<dyn GridRecord>
        })
        .collect()
}

/// the `q` request var as an array (`q[Field]=value`), in request order
pub fn search_params(c: &LeftAndMain) -> Vec<(String, PhpValue)> {
    parse_query(c.st.req.query.as_deref().unwrap_or(""))
        .into_iter()
        .filter_map(|(k, v)| k.strip_prefix("q[").and_then(|k| k.strip_suffix(']')).map(|k| (k.to_string(), PhpValue::Str(v))))
        .collect()
}

/// `getDefaultSearchContext()->getQuery($params)` (default sort: SiteTree.default_sort `Sort`), paged by
/// GridFieldPaginator in SQL like the PHP DataList (`LIMIT` decides the order of records with the same sort)
struct SearchSource {
    lam: Rc<LeftAndMain>,
    list: DataList,
}

impl SearchSource {
    fn new(c: &Rc<LeftAndMain>, params: Vec<(String, PhpValue)>) -> Option<SearchSource> {
        let mut ctx = crate::search::site_tree_search_context::SiteTreeSearchContext::default_for_site_tree();
        let list = ctx.get_query(params, None).ok()?;
        Some(SearchSource { lam: c.clone(), list })
    }
}

impl GridPagedSource for SearchSource {
    fn count(&self) -> i64 {
        self.list.clone().sort("Sort", "ASC").count(&self.lam.st.store).unwrap_or(0)
    }

    fn page(&self, sort: Option<(String, String)>, length: i64, offset: i64, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        let store = &self.lam.st.store;
        let list = match sort {
            // GridFieldSortableHeader::getManipulatedList(): `$dataList->sort($column, $direction)`
            Some((col, dir)) => self.list.clone().sort(&col, &dir),
            None => self.list.clone().sort("Sort", "ASC"),
        };
        let Ok(objects) = list.limit_offset(Some(length.max(0) as usize), offset.max(0) as usize).to_vec(store) else { return vec![] };
        objects
            .iter()
            .filter_map(|o| {
                // the record as the status flags see it: on draft, live only or archived
                let page = cms_main_tree::record(store, o.id())?;
                let last_edited = o.get_field("LastEdited").as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
                Some(Rc::new(ListRecord { page, last_edited, singular_name: i18n_singular_name(r.engine, o.class()) }) as Rc<dyn GridRecord>)
            })
            .collect()
    }
}

/// CMSMain::ListViewForm()
pub fn list_view_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    list_view(c, r).0
}

/// CMSMain::ListViewForm() and the FieldHolder() of its GridField `Record`
pub fn list_view(c: &Rc<LeftAndMain>, r: &Renderer) -> (Form, String) {
    let e = r.engine;
    let st = &c.st;
    let vars = parse_query(st.req.query.as_deref().unwrap_or(""));
    let parent_param = vars.iter().find(|(k, _)| k == "ParentID").map(|(_, v)| v.clone());
    let numeric = parent_param.as_deref().and_then(|p| p.trim().parse::<i64>().ok());
    let parent_id = numeric.unwrap_or(0);
    let action = c.link("ListViewForm");

    let mut components: Vec<Rc<dyn GridFieldComponent>> = vec![];
    let mut sortable = GridFieldSortableHeader::default();
    sortable.field_sorting = vec![("getTreeTitle".into(), "Title".into())];
    components.push(Rc::new(sortable));

    let params = search_params(c);
    let mut columns = GridFieldDataColumns::default();
    // `listChildrenLink` first: no search params
    let mut fields = vec![
        ("listChildrenLink".to_string(), String::new()),
        ("getTreeTitle".to_string(), e.translate(&format!("{SITE_TREE}.TREETITLE"), "Title")),
        ("i18n_singular_name".to_string(), e.translate(&format!("{SITE_TREE}.TREETYPE"), "Record Type")),
        ("LastEdited".to_string(), e.translate(&format!("{SITE_TREE}.LASTUPDATED"), "Last Updated")),
    ];
    let params_empty = params.is_empty();
    if !params_empty {
        fields.remove(0);
    }
    columns.display_fields = fields;
    columns.field_casting = vec![
        ("Created".into(), "DBDatetime->Ago".into()),
        ("LastEdited".into(), "DBDatetime->FormatFromSettings".into()),
        ("getTreeTitle".into(), "HTMLFragment".into()),
    ];
    let lam = c.clone();
    let children_link: Formatter = Rc::new(move |_v, rec, r| {
        let num = cms_main_tree::num_children(&lam.st.store, rec.id());
        if num == 0 {
            return String::new();
        }
        let text = r.engine.t(
            &format!("{}.NUM_CHILD_RECORDS", crate::controllers::cms_main::CMS_MAIN),
            "one child record|{count} child records",
            &[("count", num.to_string())],
        );
        format!(
            "<a class=\"btn btn-secondary btn--no-text btn--icon-large font-icon-right-dir cms-panel-link list-children-link\" data-pjax-target=\"ListViewForm,Breadcrumbs\" href=\"{}\" aria-label=\"{text}\" title=\"{text}\"></a>",
            link_list_view_children(&rec.id().to_string())
        )
    });
    let lam = c.clone();
    let tree_title: Formatter = Rc::new(move |_v, rec, r| {
        let Some(item) = rec.as_any().downcast_ref::<ListRecord>() else { return String::new() };
        let store = &lam.st.store;
        let title = format!(
            "<a class=\"action-detail\" href=\"{}\">{}</a>",
            link_record_edit(&lam, Some(item.page.id.to_string())),
            cms_main_tree::record_tree_markup(store, lam.st.member.as_deref(), &item.page, r.engine)
        );
        // getListViewBreadcrumbs(): the ancestors (closest first), escaped
        let names: Vec<String> = cms_main_tree::ancestors(store, &item.page)
            .iter()
            .skip(1)
            .map(|p| raw2xml(&p.menu_title.clone().filter(|m| !m.is_empty()).or(p.title.clone()).unwrap_or_default()))
            .collect();
        let mut crumbs = names.join("/");
        if !crumbs.is_empty() {
            crumbs.push('/');
        }
        format!("{title}<p class=\"small cms-list__item-breadcrumbs\">{crumbs}</p>")
    });
    columns.field_formatting = vec![("listChildrenLink".into(), children_link), ("getTreeTitle".into(), tree_title)];
    components.push(Rc::new(columns));
    components.push(Rc::new(GridFieldPaginator::new(Some(page_length()))));
    if parent_id != 0 {
        let up_parent = cms_main_tree::page(&st.store, parent_id).map(|p| p.parent_id).unwrap_or(0);
        components.push(Rc::new(GridFieldLevelup {
            current_id: parent_id,
            parent_id: up_parent,
            link_spec: link_list_view_children("%d"),
            attributes: vec![("data-pjax-target".into(), "ListViewForm,Breadcrumbs".into())],
        }));
        c.record_id.set(Some(parent_id));
    }

    let model = GridModel {
        class: SITE_TREE.into(),
        plural_name: crate::controllers::cms_main::i18n_plural_name(e, SITE_TREE),
        summary_fields: vec![],
        searchable_fields: vec![],
        sortable: ["Title", "MenuTitle", "LastEdited", "Created", "URLSegment", "Sort", "ParentID", "ClassName", "ID"].map(String::from).to_vec(),
        filterable: vec![],
        general_search_field: "q".into(),
        require_sudo_mode: false,
        search_fields: vec![],
    };
    let source = if params.is_empty() { None } else { SearchSource::new(c, params) };
    let records = if params_empty { list(c, parent_id, r) } else { vec![] };
    let mut gf = GridField::new("Record", "Form_ListViewForm", &action, model, records, components);
    gf.paged_source = source.map(|s| Rc::new(s) as Rc<dyn GridPagedSource>);
    gf.title = Some("Records".into());
    gf.request_vars = vars;
    gf.sudo_mode_active = st.sudo_mode_active;
    gf.attributes.borrow_mut().push(("cms-loading-ignore-url-params".into(), TRUE_ATTR.into()));
    // `$gridField->getState()->ParentID = $parentID` (the request value as given)
    let state = match &parent_param {
        None => Json::Null,
        Some(p) => Json::str(p.as_str()),
    };
    gf.with_state(|s| s.set("ParentID", state));
    let gf = Rc::new(gf);
    let html = gf.field_holder(r);
    c.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));

    let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_ListViewForm", &action, vec![FormField::literal("Record", &html)], vec![]);
    form.set_attribute("data-pjax-fragment", "ListViewForm");
    form.controller = Some(c.value());
    (form, html)
}
}

// ---------------------------------------------------------------------------------------------
// cms_main_tree
// ---------------------------------------------------------------------------------------------

pub mod cms_main_tree {
//! The site tree part of CMSMain (cms/code/Controllers/CMSMain.php): TreeAsUL(), getTreeFor(),
//! getsubtree(), TreeHints(), getRecordTreeMarkup() and the SiteTree methods they use
//! (Hierarchy::getChildrenForTree() / numChildren(), CMSTreeClasses(), Versioned status flags,
//! InheritedPermissions edit checks).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use framework::array_data::ArrayData;
use framework::forms::raw2htmlid;
use framework::orm::hierarchy::marked_set::{MarkedSet, Subtree};
use framework::json::Json;
use framework::orm::{get_i64, get_str, DataStore};
use framework::security::Member;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value, ViewData};
use framework::view::Engine;
use sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};
use siteconfig::SiteConfigStore;

use crate::controllers::cms_main::{self, i18n_singular_name, CMS_MAIN};

/// Hierarchy.node_threshold_total / node_threshold_leaf (cms/_config/config.yml)
pub const NODE_THRESHOLD_TOTAL: usize = 50;
/// Hierarchy.node_threshold_leaf
pub const NODE_THRESHOLD_LEAF: usize = 250;

/// ClassInfo::getValidSubClasses(SiteTree) after SiteTree::updateAllowedSubClasses() (the base
/// class removed), in manifest order
pub const ALLOWED_SUB_CLASSES: &[&str] =
    &["Page", "SilverStripe\\ErrorPage\\ErrorPage", "SilverStripe\\CMS\\Model\\RedirectorPage", "SilverStripe\\CMS\\Model\\VirtualPage"];

/// `cms_icon_class` of a SiteTree class (CMSMain::getRecordIconCssClass())
pub fn icon_class(class: &str) -> &'static str {
    match class {
        "SilverStripe\\ErrorPage\\ErrorPage" => "font-icon-p-error",
        "SilverStripe\\CMS\\Model\\RedirectorPage" => "font-icon-p-redirect",
        "SilverStripe\\CMS\\Model\\VirtualPage" => "font-icon-p-virtual",
        _ => "font-icon-page",
    }
}

/// A draft SiteTree record as the CMS tree needs it
#[derive(Debug)]
pub struct TreePage {
    /// `ID`
    pub id: i64,
    /// `ParentID`
    pub parent_id: i64,
    /// `ClassName`
    pub class_name: String,
    /// `Title`
    pub title: Option<String>,
    /// `MenuTitle`
    pub menu_title: Option<String>,
    /// `URLSegment`
    pub url_segment: Option<String>,
    /// `ShowInMenus`
    pub show_in_menus: bool,
    /// `HasBrokenLink`
    pub has_broken_link: bool,
    /// `HasBrokenFile`
    pub has_broken_file: bool,
    /// `Version` of the draft row
    pub version: i64,
    /// Version of the SiteTree_Live row (None: not published)
    pub live_version: Option<i64>,
    /// `CanViewType`
    pub can_view_type: Option<String>,
    /// `CanEditType`
    pub can_edit_type: Option<String>,
    /// `CopyContentFromID` (VirtualPage)
    pub copy_content_from_id: i64,
    /// `Sort`
    pub sort: i64,
    /// the stage the record was read from (CMSMain::getRecord()'s fallbacks)
    pub record_stage: RecordStage,
}

/// The stage CMSMain::getRecord() read a record from
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordStage {
    /// the draft stage
    Draft,
    /// deleted from draft, still published
    Live,
    /// the latest version of an archived record
    Archived,
}

impl TreePage {
    fn from_row(r: &mysql::Row) -> TreePage {
        TreePage {
            id: get_i64(r, "ID"),
            parent_id: get_i64(r, "ParentID"),
            class_name: get_str(r, "ClassName").unwrap_or_else(|| "Page".into()),
            title: get_str(r, "Title"),
            menu_title: get_str(r, "MenuTitle"),
            url_segment: get_str(r, "URLSegment"),
            show_in_menus: get_i64(r, "ShowInMenus") != 0,
            has_broken_link: get_i64(r, "HasBrokenLink") != 0,
            has_broken_file: get_i64(r, "HasBrokenFile") != 0,
            version: get_i64(r, "Version"),
            live_version: r.get_opt::<Option<i64>, _>("LiveVersion").and_then(|v| v.ok()).flatten(),
            can_view_type: get_str(r, "CanViewType"),
            can_edit_type: get_str(r, "CanEditType"),
            copy_content_from_id: get_i64(r, "CopyContentFromID"),
            sort: get_i64(r, "Sort"),
            record_stage: RecordStage::Draft,
        }
    }

    /// SiteTree::isHomePage()
    pub fn is_home_page(&self) -> bool {
        self.parent_id == 0 && self.url_segment.as_deref() == Some(crate::model::HOMEPAGE_LINK)
    }

    /// Versioned::updateStatusFlags()
    pub fn status_flags(&self, engine: &Engine) -> Vec<(&'static str, String, String)> {
        const V: &str = "SilverStripe\\Versioned\\Versioned";
        match self.record_stage {
            RecordStage::Live => {
                return vec![(
                    "removedfromdraft",
                    engine.translate(&format!("{V}.FLAG_ONLIVEONLY_SHORT"), "On live only"),
                    engine.translate(&format!("{V}.FLAG_ONLIVEONLYSHORT_HELP"), "Item is published, but has been deleted from draft"),
                )]
            }
            RecordStage::Archived => {
                return vec![(
                    "archived",
                    engine.translate(&format!("{V}.FLAG_ARCHIVED_SHORT"), "Archived"),
                    engine.translate(&format!("{V}.FLAG_ARCHIVED_HELP"), "Item is removed from draft and live"),
                )]
            }
            RecordStage::Draft => {}
        }
        match self.live_version {
            None => vec![(
                "addedtodraft",
                engine.translate(&format!("{V}.FLAG_ADDEDTODRAFT_SHORT"), "Draft"),
                engine.translate(&format!("{V}.FLAG_ADDEDTODRAFT_HELP"), "Item has not been published yet"),
            )],
            Some(v) if v != self.version => vec![(
                "modified",
                engine.translate(&format!("{V}.FLAG_MODIFIEDONDRAFT_SHORT"), "Modified"),
                engine.translate(&format!("{V}.FLAG_MODIFIEDONDRAFT_HELP"), "Item has unpublished changes"),
            )],
            _ => vec![],
        }
    }
}

/// A tree node: the singleton root (`None`) or a record
pub type Node = Option<Rc<TreePage>>;

fn node_id(n: &Node) -> i64 {
    n.as_ref().map(|p| p.id).unwrap_or(0)
}

/// Per-request caches of the tree queries
#[derive(Default)]
struct TreeCache {
    children: RefCell<HashMap<i64, Rc<Vec<Rc<TreePage>>>>>,
    by_id: RefCell<HashMap<i64, Option<Rc<TreePage>>>>,
    can_edit: RefCell<HashMap<i64, bool>>,
    /// CMSMain creatableChildrenCache: kept for the request (a write does not clear it)
    creatable: RefCell<HashMap<i64, Json>>,
}

/// DataObject::flush_and_destroy_cache() after a write: forget the cached tree records (the permission
/// results stay: InheritedPermissions keeps them for the request, a write does not flush them)
pub fn flush_cache(store: &DataStore) {
    let cache = store.cache::<TreeCache>();
    cache.children.borrow_mut().clear();
    cache.by_id.borrow_mut().clear();
}

fn tree_query() -> SelectStatement {
    let st = Alias::new("SiteTree");
    let live = Alias::new("SiteTree_Live");
    let vp = Alias::new("VirtualPage");
    Query::select()
        .columns(
            [
                "ID", "ParentID", "ClassName", "Title", "MenuTitle", "URLSegment", "ShowInMenus", "HasBrokenLink", "HasBrokenFile", "Version",
                "CanViewType", "CanEditType", "Sort",
            ]
            .map(|c| (st.clone(), Alias::new(c))),
        )
        .expr_as(Expr::col((live.clone(), Alias::new("Version"))), Alias::new("LiveVersion"))
        .column((vp.clone(), Alias::new("CopyContentFromID")))
        .from(st.clone())
        .left_join(live.clone(), Expr::col((live, Alias::new("ID"))).equals((st.clone(), Alias::new("ID"))))
        .left_join(vp.clone(), Expr::col((vp, Alias::new("ID"))).equals((st.clone(), Alias::new("ID"))))
        .order_by((st, Alias::new("Sort")), Order::Asc)
        .to_owned()
}

/// The tree record of a page that is not on draft (CMSMain::getRecord()'s fallbacks): its SiteTree_Live row
/// (`live`), else its latest SiteTree_Versions row (Versioned::get_latest_version())
pub fn page_not_on_draft(store: &DataStore, id: i64, live: bool) -> Option<Rc<TreePage>> {
    let (table, id_col, vp) = if live { ("SiteTree_Live", "ID", "VirtualPage_Live") } else { ("SiteTree_Versions", "RecordID", "VirtualPage_Versions") };
    let st = Alias::new(table);
    let lv = Alias::new("SiteTree_Live_V");
    let vpa = Alias::new(vp);
    let mut q = Query::select();
    q.expr_as(Expr::col((st.clone(), Alias::new(id_col))), Alias::new("ID"))
        .columns(
            ["ParentID", "ClassName", "Title", "MenuTitle", "URLSegment", "ShowInMenus", "HasBrokenLink", "HasBrokenFile", "Version", "CanViewType", "CanEditType", "Sort"]
                .map(|c| (st.clone(), Alias::new(c))),
        )
        .expr_as(Expr::col((lv.clone(), Alias::new("Version"))), Alias::new("LiveVersion"))
        .column((vpa.clone(), Alias::new("CopyContentFromID")))
        .from(st.clone())
        .join_as(sea_query::JoinType::LeftJoin, Alias::new("SiteTree_Live"), lv.clone(), Expr::col((lv, Alias::new("ID"))).equals((st.clone(), Alias::new(id_col))))
        .and_where(Expr::col((st.clone(), Alias::new(id_col))).eq(id))
        .and_where(if live { Expr::cust("1 = 1") } else { Expr::col((st.clone(), Alias::new("WasDeleted"))).eq(0) })
        .order_by((st.clone(), Alias::new("Version")), Order::Desc)
        .limit(1);
    if live {
        q.left_join(vpa.clone(), Expr::col((vpa, Alias::new("ID"))).equals((st, Alias::new("ID"))));
    } else {
        q.join(
            sea_query::JoinType::LeftJoin,
            vpa.clone(),
            Expr::col((vpa.clone(), Alias::new("RecordID"))).equals((st.clone(), Alias::new("RecordID"))).and(Expr::col((vpa, Alias::new("Version"))).equals((st, Alias::new("Version")))),
        );
    }
    store.rows(&q).first().map(|r| {
        let mut p = TreePage::from_row(r);
        p.record_stage = if live { RecordStage::Live } else { RecordStage::Archived };
        Rc::new(p)
    })
}

/// CMSMain::getRecord($id) as a tree record: the draft record, else the live one, else the latest version
pub fn record(store: &DataStore, id: i64) -> Option<Rc<TreePage>> {
    page(store, id).or_else(|| page_not_on_draft(store, id, true)).or_else(|| page_not_on_draft(store, id, false))
}

/// Hierarchy::getChildrenForTree() on the draft stage
pub fn children(store: &DataStore, parent_id: i64) -> Rc<Vec<Rc<TreePage>>> {
    let cache = store.cache::<TreeCache>();
    if let Some(c) = cache.children.borrow().get(&parent_id) {
        return c.clone();
    }
    let q = tree_query().and_where(Expr::col((Alias::new("SiteTree"), Alias::new("ParentID"))).eq(parent_id)).to_owned();
    let list: Vec<Rc<TreePage>> = store.rows(&q).iter().map(|r| Rc::new(TreePage::from_row(r))).collect();
    for p in &list {
        cache.by_id.borrow_mut().insert(p.id, Some(p.clone()));
    }
    let list = Rc::new(list);
    cache.children.borrow_mut().insert(parent_id, list.clone());
    list
}

/// Hierarchy::numChildren(): stageChildren(true) excludes the record itself
pub fn num_children(store: &DataStore, id: i64) -> usize {
    children(store, id).iter().filter(|c| c.id != id).count()
}

/// `SiteTree::get()->byID($id)` on the draft stage
pub fn page(store: &DataStore, id: i64) -> Option<Rc<TreePage>> {
    if id <= 0 {
        return None;
    }
    let cache = store.cache::<TreeCache>();
    if let Some(p) = cache.by_id.borrow().get(&id) {
        return p.clone();
    }
    let q = tree_query().and_where(Expr::col((Alias::new("SiteTree"), Alias::new("ID"))).eq(id)).limit(1).to_owned();
    let p = store.rows(&q).first().map(|r| Rc::new(TreePage::from_row(r)));
    cache.by_id.borrow_mut().insert(id, p.clone());
    p
}

/// `SiteTree::get()->where($cond)` on the draft stage (default sort)
pub fn pages_where(store: &DataStore, cond: sea_query::SimpleExpr) -> Vec<Rc<TreePage>> {
    let q = tree_query().and_where(cond).to_owned();
    store.rows(&q).iter().map(|r| Rc::new(TreePage::from_row(r))).collect()
}

/// Hierarchy::getAncestors(true): the record, then its parents up to the root
pub fn ancestors(store: &DataStore, rec: &Rc<TreePage>) -> Vec<Rc<TreePage>> {
    let mut out = vec![rec.clone()];
    let mut cur = rec.clone();
    while cur.parent_id > 0 {
        match page(store, cur.parent_id) {
            Some(p) if !out.iter().any(|o| o.id == p.id) => {
                out.push(p.clone());
                cur = p;
            }
            _ => break,
        }
    }
    out
}

/// `$table` many_many rows (EditorGroups / EditorMembers) of a record
fn join_ids(store: &DataStore, table: &str, owner_col: &str, id: i64, col: &str) -> Vec<i64> {
    store.join_ids(table, owner_col, id, col)
}

/// SiteConfigPagePermissions::canEdit(): SiteConfig::canEditPages()
fn can_edit_pages(store: &DataStore, member: &Member) -> bool {
    use framework::security::inherited_permissions::DefaultPermissionChecker;
    siteconfig::SiteConfigPagePermissions::new(store).can_edit(Some(member))
}

/// SiteTree::canEdit() for the current member (InheritedPermissions, draft records)
pub fn can_edit(store: &DataStore, member: Option<&Member>, rec: &TreePage) -> bool {
    let Some(member) = member else { return false };
    if member.has_permission(&["SITETREE_EDIT_ALL"]) {
        return true;
    }
    if let Some(v) = store.cache::<TreeCache>().can_edit.borrow().get(&rec.id) {
        return *v;
    }
    // GlobalEditPermissions
    let res = if !member.has_permission(&["CMS_ACCESS_LeftAndMain", "CMS_ACCESS_CMSMain"]) {
        false
    } else if rec.record_stage == RecordStage::Archived {
        // InheritedPermissions::batchPermissionCheck() reads the record in draft and live only
        false
    } else if member.has_permission(&["ADMIN"]) {
        true
    } else {
        match rec.can_edit_type.as_deref().unwrap_or("") {
            "Anyone" | "LoggedInUsers" => true,
            "OnlyTheseUsers" => member.in_groups(&join_ids(store, "SiteTree_EditorGroups", "SiteTreeID", rec.id, "GroupID")),
            "OnlyTheseMembers" => join_ids(store, "SiteTree_EditorMembers", "SiteTreeID", rec.id, "MemberID").contains(&member.id),
            "Inherit" => match page(store, rec.parent_id) {
                Some(p) if rec.parent_id > 0 => can_edit(store, Some(member), &p),
                _ if rec.parent_id > 0 => false,
                _ => can_edit_pages(store, member),
            },
            _ => false,
        }
    };
    store.cache::<TreeCache>().can_edit.borrow_mut().insert(rec.id, res);
    res
}

/// SiteTree::canView() for the current member
fn can_view(store: &DataStore, rec: &TreePage) -> bool {
    use crate::model::SiteTreeStore;
    match store.page_by_id(rec.id) {
        Some(p) => store.can_view(&p),
        None => false,
    }
}

/// Hierarchy::canAddChildren() (ErrorPage: never)
fn can_add_children(store: &DataStore, member: Option<&Member>, rec: &TreePage) -> bool {
    // Disable adding children to archived records
    if rec.record_stage == RecordStage::Archived {
        return false;
    }
    if rec.class_name == "SilverStripe\\ErrorPage\\ErrorPage" {
        return false;
    }
    can_edit(store, member, rec)
}

/// SiteTree::canCreate($member, ['Parent' => $parent]) of a page class
pub fn can_create(store: &DataStore, member: Option<&Member>, parent: Option<&TreePage>) -> bool {
    // Hierarchy::canCreate() extension hook: the parent must accept children
    if let Some(p) = parent {
        if !can_add_children(store, member, p) {
            return false;
        }
    }
    let Some(m) = member else { return false };
    if m.has_permission(&["ADMIN"]) {
        return true;
    }
    match parent {
        Some(p) => can_edit(store, member, p),
        None => can_create_top_level(store, m),
    }
}

/// SiteConfig::canCreateTopLevel()
pub fn can_create_top_level(store: &DataStore, member: &Member) -> bool {
    store.site_config().can_create_top_level(store, Some(member))
}

/// Hierarchy::CMSTreeClasses() with SiteTree / VirtualPage::updateCMSTreeClasses()
pub fn cms_tree_classes(store: &DataStore, member: Option<&Member>, rec: &TreePage) -> String {
    let mut classes = format!("class-{}", raw2htmlid(&rec.class_name));
    let add = can_add_children(store, member, rec);
    if !add {
        classes.push_str(" nochildren");
    }
    if !can_edit(store, member, rec) && !add {
        if !can_view(store, rec) {
            classes.push_str(" disabled");
        } else {
            classes.push_str(" edit-disabled");
        }
    }
    if rec.has_broken_file || rec.has_broken_link {
        classes.push_str(" BrokenLink");
    }
    if !rec.show_in_menus {
        classes.push_str(" notinmenu");
    }
    if rec.class_name == "SilverStripe\\CMS\\Model\\VirtualPage" {
        let copy = page(store, rec.copy_content_from_id).map(|p| p.class_name.clone()).unwrap_or_default();
        classes.push_str(&format!(" VirtualPage-{}", raw2htmlid(&copy)));
    }
    classes
}

/// CMSMain::getTreeNodeClasses()
pub fn tree_node_classes(store: &DataStore, member: Option<&Member>, rec: &TreePage, engine: &Engine) -> String {
    let mut classes = cms_tree_classes(store, member, rec);
    for (s, _, _) in rec.status_flags(engine) {
        classes.push_str(&format!(" status-{s}"));
    }
    classes.trim().to_string()
}

/// CMSMain::getCreatableSubClasses()
fn creatable_sub_classes(store: &DataStore, member: Option<&Member>, rec: &TreePage, engine: &Engine) -> Json {
    if let Some(cached) = store.cache::<TreeCache>().creatable.borrow().get(&rec.id) {
        return cached.clone();
    }
    let mut out = vec![];
    for class in ALLOWED_SUB_CLASSES {
        if can_create(store, member, Some(rec)) {
            out.push(Json::Map(vec![
                ("ClassName".into(), Json::str(*class)),
                ("Title".into(), Json::str(i18n_singular_name(engine, class))),
                ("IconClass".into(), Json::str(icon_class(class))),
            ]));
        }
    }
    let out = Json::List(out);
    store.cache::<TreeCache>().creatable.borrow_mut().insert(rec.id, out.clone());
    out
}

/// The title fields of a record (VirtualPage takes them from the copied page)
pub fn titles(store: &DataStore, rec: &TreePage) -> (Option<String>, Option<String>) {
    if rec.class_name == "SilverStripe\\CMS\\Model\\VirtualPage" {
        if let Some(src) = page(store, rec.copy_content_from_id) {
            if src.class_name != rec.class_name {
                return (src.title.clone(), src.menu_title.clone());
            }
        }
    }
    (rec.title.clone(), rec.menu_title.clone())
}

/// CMSMain::getRecordTreeMarkup()
pub fn record_tree_markup(store: &DataStore, member: Option<&Member>, rec: &TreePage, engine: &Engine) -> String {
    let children = creatable_sub_classes(store, member, rec, engine);
    let mut icon_classes = vec!["jstree-recordicon".to_string(), "record-icon".into(), icon_class(&rec.class_name).into()];
    icon_classes.push(format!("class-{}", raw2htmlid(&rec.class_name)));
    // SiteTree::updateTreeIconClasses()
    if rec.is_home_page() {
        icon_classes.push("homepage".into());
    }
    // Hierarchy::getTreeTitle(): MenuTitle ?: Title, escaped
    let (title, menu_title) = titles(store, rec);
    let raw = menu_title.filter(|m| !m.is_empty() && m != "0").or(title).unwrap_or_default();
    let mut title_text = raw2xml(&raw).replace(['\n', '\r'], "").trim().to_string();
    if title_text.is_empty() {
        title_text = engine.translate(&format!("{CMS_MAIN}.TREE_NO_TITLE"), "(no title)");
    }
    let mut out = format!(
        "<span class=\"{}\" aria-hidden=\"true\"></span><span class=\"item\" data-allowedchildren=\"{}\">{}</span>",
        icon_classes.join(" "),
        raw2xml(&children.encode()),
        title_text
    );
    for (class, text, title) in rec.status_flags(engine) {
        out.push_str(&format!("<span class=\"badge status-{}\" title=\"{}\">{}</span>", raw2xml(class), raw2xml(&title), raw2xml(&text)));
    }
    out
}

/// The singleton root as `$node` (not in DB)
struct RootNode;

impl ViewData for RootNode {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "id" => Value::Int(0),
            "isindb" => Value::Bool(false),
            "classname" => Value::text(cms_main::SITE_TREE),
            _ => return None,
        })
    }
}

/// A record as `$node`
struct PageNode(Rc<TreePage>);

impl ViewData for PageNode {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        let p = &self.0;
        Some(match name {
            "id" => Value::Int(p.id),
            "isindb" | "exists" => Value::Bool(true),
            "classname" => Value::text(p.class_name.as_str()),
            "title" => Value::opt_varchar(&p.title),
            "parentid" => Value::Int(p.parent_id),
            _ => return None,
        })
    }
}

/// CMSMain::getCMSTreeTitle(): the SiteConfig title, else the root title
pub fn cms_tree_title(store: &DataStore, engine: &Engine) -> String {
    match store.site_config().title.clone().filter(|t| !t.is_empty()) {
        Some(t) => t,
        None => engine.translate("SilverStripe\\CMS\\Model\\SiteTree.TREE_ROOT_TITLE", "Site Content"),
    }
}

/// CMSMain::getTreeFor(SiteTree, $rootID, …, $nodeCountThreshold)
pub fn tree_for(c: &Rc<LeftAndMain>, root_id: Option<i64>, node_count_threshold: Option<usize>, r: &Renderer) -> String {
    let store = &c.st.store;
    let member = c.st.member.as_deref();
    let engine = r.engine;
    let root: Node = root_id.filter(|i| *i > 0).and_then(|i| page(store, i));
    let mut set = MarkedSet::new(
        root,
        node_id,
        |n: &Node| children(store, node_id(n)).iter().map(|p| Some(p.clone())).collect(),
        |n: &Node| num_children(store, node_id(n)),
        node_count_threshold.unwrap_or(NODE_THRESHOLD_TOTAL),
        NODE_THRESHOLD_LEAF,
    );
    set.mark_partial_tree();
    // Ensure current record is exposed
    let current_id = c.current_record_id();
    if let Some(cur) = current_id.and_then(|id| page(store, id)) {
        let ids: Vec<i64> = ancestors(store, &cur).iter().rev().map(|p| p.id).collect();
        set.mark_to_expose(&ids);
    }
    let tree = set.get_tree();
    let tpl = r.engine.find_template_typed(&[(format!("{CMS_MAIN}_SubTree"), Some("Includes"))], None);
    let mut first_assigned = false;
    let ctx = TreeContext {
        c,
        set: &set,
        current_id,
        root_title: cms_tree_title(store, engine),
        record_type_title: |p: &TreePage| {
            engine.t(
                &format!("{CMS_MAIN}.RECORD_TYPE_TITLE"),
                "(Record type: {type}) {title}",
                &[("type", i18n_singular_name(engine, &p.class_name)), ("title", titles(store, p).0.unwrap_or_default())],
            )
        },
    };
    let rendered = ctx.render_subtree(&tree, tpl.as_deref(), &mut first_assigned, member, r);
    rendered.1
}

struct TreeContext<'a, F: Fn(&TreePage) -> String> {
    c: &'a Rc<LeftAndMain>,
    set: &'a MarkedSet<'a, Node>,
    current_id: Option<i64>,
    root_title: String,
    record_type_title: F,
}

impl<F: Fn(&TreePage) -> String> TreeContext<'_, F> {
    /// MarkedSet::renderSubtree(): children first, then the node with getTreeNodeCustomisations()
    fn render_subtree(
        &self,
        data: &Subtree<Node>,
        tpl: Option<&framework::view::Template>,
        first_assigned: &mut bool,
        member: Option<&Member>,
        r: &Renderer,
    ) -> (Value, String) {
        let mut child_nodes = vec![];
        for child in &data.children {
            child_nodes.push(self.render_subtree(child, tpl, first_assigned, member, r).0);
        }
        let store = &self.c.st.store;
        let engine = r.engine;
        let id = node_id(&data.node);
        let is_first = !*first_assigned;
        *first_assigned = true;
        let node_value = match &data.node {
            Some(p) => Value::Obj(Rc::new(PageNode(p.clone()))),
            None => Value::Obj(Rc::new(RootNode)),
        };
        let mut fields: Vec<(&str, Value)> = vec![
            ("node", node_value),
            ("marked", Value::Bool(data.marked)),
            ("expanded", Value::Bool(data.expanded)),
            ("opened", Value::Bool(data.opened)),
            ("depth", Value::Int(data.depth as i64)),
            ("count", Value::Int(data.count as i64)),
            ("limited", Value::Bool(data.limited)),
            ("children", Value::List(Rc::new(child_nodes))),
            ("markingClasses", Value::text(self.set.marking_classes(&data.node))),
            ("Controller", self.c.value()),
            ("isCurrentPage", Value::Bool(self.current_id == Some(id))),
            ("isFirstPage", Value::Bool(is_first)),
            ("hasCurrentPage", Value::Bool(self.current_id.is_some())),
            ("listViewLink", Value::text(cms_main::link_list_view_children(&id.to_string()))),
            ("rootTitle", Value::text(self.root_title.as_str())),
        ];
        match &data.node {
            Some(p) => {
                fields.push(("extraClass", Value::text(tree_node_classes(store, member, p, engine))));
                fields.push(("Title", Value::text((self.record_type_title)(p))));
                fields.push(("TreeTitle", Value::html(record_tree_markup(store, member, p, engine))));
            }
            None => {
                // the singleton root: CMSTreeClasses() of an unsaved SiteTree
                fields.push(("extraClass", Value::text("class-SilverStripe_CMS_Model_SiteTree")));
                fields.push(("Title", Value::text("")));
                fields.push(("TreeTitle", Value::html("")));
            }
        }
        let scope = ArrayData::new(fields.clone()).value();
        let html = match tpl {
            Some(t) => r.render_template(t, scope, HashMap::new()),
            None => String::new(),
        };
        fields.push(("SubTree", Value::html(html.as_str())));
        (ArrayData::new(fields).value(), html)
    }
}

/// CMSMain::getsubtree(): the tree below `?ID`, outer `<ul>` trimmed
pub fn getsubtree(c: &Rc<LeftAndMain>, r: &Renderer) -> String {
    let id = c.st.get_var("ID").and_then(|v| v.parse::<i64>().ok());
    let min = c.st.get_var("minNodeCount").and_then(|v| v.parse::<usize>().ok());
    let html = tree_for(c, id, min, r);
    let re1 = regex::Regex::new(r"^[\s\t\r\n]*<ul[^>]*>").unwrap();
    let re2 = regex::Regex::new(r"</ul[^>]*>[\s\t\r\n]*$").unwrap();
    let html = re1.replace(&html, "").into_owned();
    re2.replace(&html, "").into_owned()
}

/// CMSMain::updatetreenodes(): each record of `?ids` rendered alone (CMSMain_TreeNode, a MarkedSet with the
/// sole unexpanded root), with its ParentID and the draft sibling after it (else the one before it)
pub fn updatetreenodes(c: &Rc<LeftAndMain>, r: &Renderer) -> String {
    let store = &c.st.store;
    let member = c.st.member.as_deref();
    let engine = r.engine;
    let ids = c.st.get_var("ids").unwrap_or_default();
    let mut data: Vec<(String, Json)> = vec![];
    let tpl = engine.find_template_typed(&[(format!("{CMS_MAIN}_TreeNode"), Some("Includes"))], None);
    let current_id = c.current_record_id();
    for id in ids.split(',') {
        // CMSMain::getRecord(): a numeric ID only
        let Some(rec) = id.trim().parse::<i64>().ok().filter(|i| *i > 0 && id.trim() == id).and_then(|i| record(store, i)) else {
            continue;
        };
        let root: Node = Some(rec.clone());
        let mut set = MarkedSet::new(
            root.clone(),
            node_id,
            |n: &Node| children(store, node_id(n)).iter().map(|p| Some(p.clone())).collect(),
            |n: &Node| num_children(store, node_id(n)),
            NODE_THRESHOLD_TOTAL,
            NODE_THRESHOLD_LEAF,
        );
        set.mark_unexpanded(&root);
        let siblings = children(store, rec.parent_id);
        let next = siblings.iter().find(|p| p.sort > rec.sort);
        let prev = if next.is_none() { siblings.iter().rev().find(|p| p.sort < rec.sort) } else { None };
        let tree = set.get_subtree(&root, 0);
        let ctx = TreeContext {
            c,
            set: &set,
            current_id,
            root_title: cms_tree_title(store, engine),
            record_type_title: |p: &TreePage| {
                engine.t(
                    &format!("{CMS_MAIN}.RECORD_TYPE_TITLE"),
                    "(Record type: {type}) {title}",
                    &[("type", i18n_singular_name(engine, &p.class_name)), ("title", titles(store, p).0.unwrap_or_default())],
                )
            },
        };
        let mut first_assigned = false;
        let html = ctx.render_subtree(&tree, tpl.as_deref(), &mut first_assigned, member, r).1;
        let entry = Json::Map(vec![
            ("html".into(), Json::Str(html)),
            ("ParentID".into(), Json::Int(rec.parent_id)),
            ("NextID".into(), next.map(|p| Json::Int(p.id)).unwrap_or(Json::Null)),
            ("PrevID".into(), prev.map(|p| Json::Int(p.id)).unwrap_or(Json::Null)),
        ]);
        let key = rec.id.to_string();
        match data.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = entry,
            None => data.push((key, entry)),
        }
    }
    if data.is_empty() { Json::List(vec![]) } else { Json::Map(data) }.encode()
}

/// CMSMain::TreeHints()
pub fn tree_hints(c: &Rc<LeftAndMain>, engine: &Engine) -> String {
    let store = &c.st.store;
    let member = c.st.member.as_deref();
    let mut disallowed = vec![];
    let mut all = vec![];
    let mut per_class = vec![];
    for class in ALLOWED_SUB_CLASSES {
        all.push((class.to_string(), Json::Map(vec![("title".into(), Json::str(i18n_singular_name(engine, class)))])));
        if !can_create(store, member, None) {
            disallowed.push(Json::str(*class));
        }
        per_class.push((class.to_string(), Json::Map(vec![])));
    }
    let mut def = vec![
        ("Root".to_string(), Json::Map(vec![("disallowedChildren".into(), Json::List(disallowed))])),
        ("All".to_string(), Json::Map(all)),
    ];
    def.extend(per_class);
    Json::Map(def).encode()
}
}
