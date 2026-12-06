//! `SilverStripe\Admin\ModelAdmin` (admin/code/ModelAdmin.php) – generic GridField admin for managed models.

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use framework::array_data::ArrayData;
use std::collections::HashMap;

use framework::control::pjax_response_negotiator::{prepare_data_for_pjax, respond, Negotiated};
use framework::control::{join_links, parse_query, urlencode, Response};
use framework::forms::form::SecurityToken;
use framework::forms::grid_field_form_field::GridFieldFormField;
use framework::forms::grid_field::grid_field_detail_form_item_request::{DetailRecord, GridFieldDetailFormItemRequest, ItemRequestContext, ItemResponse, ITEM_EDIT_FORM_SESSION_DATA, ITEM_EDIT_FORM_SESSION_RESULT};
use framework::forms::validation::ValidationResult;
use framework::json::Json;
use framework::security::group_cms_fields::GroupRecord;
use framework::security::member_cms_fields::MemberRecord;
use framework::security::permission_role_cms_fields::PermissionRoleRecord;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, UrlContext};
use framework::forms::grid_field::grid_field_import_button::GridFieldImportButton;
use framework::forms::grid_field::{
    grid_field_add_new_button::GridFieldAddNewButton, grid_field_delete_action::GridFieldDeleteAction, grid_field_edit_button::GridFieldEditButton,
    grid_field_export_button::GridFieldExportButton, grid_field_print_button::GridFieldPrintButton,
    grid_field_action_menu::GridFieldActionMenu, grid_field_button_row::GridFieldButtonRow, grid_field_data_columns::GridFieldDataColumns,
    grid_field_detail_form::GridFieldDetailForm, grid_field_filter_header::GridFieldFilterHeader, grid_field_page_count::GridFieldPageCount,
    grid_field_paginator::GridFieldPaginator, grid_field_sortable_header::GridFieldSortableHeader, grid_field_toolbar_header::GridFieldToolbarHeader,
};
use framework::forms::{FieldKind, Form, FormField};
use framework::control::session::Session;
use framework::dev::bulk_loader::{BulkLoader, Can, LoaderError, RecordAccess};
use framework::dev::csv_bulk_loader::CsvBulkLoader;
use framework::forms::checkbox_field::CheckboxField;
use framework::forms::confirmed_password_field::ConfirmedPasswordField;
use framework::forms::field_list::FieldList;
use framework::forms::file_field::FileField;
use framework::forms::form::Form as FwForm;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::rc;
use framework::forms::form_request_handler::FormRequestHandler;
use framework::forms::hidden_field::HiddenField;
use framework::forms::literal_field::LiteralField;
use framework::forms::validation::{CAST_TEXT, TYPE_ERROR};
use framework::php_serialize::PhpValue;
use framework::security::group_csv_bulk_loader::GroupCsvBulkLoader;
use framework::security::member_csv_bulk_loader::MemberCsvBulkLoader;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::admin_controller::{AdminClass, ManagedModel};
use crate::admin_root_controller::{error_response, exception_response, SUB_URLS_ERROR, html_response, json_response, plain_error, render_main};
use crate::left_and_main::{LeftAndMain, LEFT_AND_MAIN};

/// The PHP class name of ModelAdmin.
pub const MODEL_ADMIN: &str = "SilverStripe\\Admin\\ModelAdmin";

/// ModelAdmin.page_length
pub fn page_length() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\ModelAdmin").get_int("page_length").unwrap_or(0)
}

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: MODEL_ADMIN,
    parent: LEFT_AND_MAIN,
    is_abstract: true,
    url_rule: "/$ModelClass/$Action",
    menu_priority: -0.5,
    menu_icon_class: Some("font-icon-database"),
    allowed_actions: &["ImportForm"],
    lookup: Some(lookup),
    edit_form: Some(edit_form),
    action: Some(handle_action),
    sub_url_handler: Some(handle_sub_url),
    form_submit: Some(import_form_submit),
    ..AdminClass::BASE
};

/// ModelAdmin::sanitiseClassName()
pub fn sanitise_class_name(class: &str) -> String {
    class.replace('\\', "-")
}

/// ModelAdmin::unsanitiseClassName()
pub fn unsanitise_class_name(class: &str) -> String {
    class.replace('-', "\\")
}

/// getManagedModels(): the most specific `managed_models` config
pub fn managed_models(class: &'static AdminClass) -> &'static [ManagedModel] {
    class
        .ancestry()
        .iter()
        .rev()
        .map(|c| c.managed_models_fn.map(|f| f()).unwrap_or(c.managed_models))
        .find(|m| !m.is_empty())
        .unwrap_or(&[])
}

/// ModelAdmin::init(): the model tab from the `ModelClass` URL parameter (`Err` for an unknown
/// one: ModelAdmin throws a RuntimeException)
pub fn init_model_tab(lam: &Rc<LeftAndMain>, param: Option<&str>) -> Result<(), ()> {
    let models = managed_models(lam.class);
    let tab = match param {
        Some(p) => {
            if models.iter().any(|m| m.tab == p) {
                p.to_string()
            } else {
                let u = unsanitise_class_name(p);
                if models.iter().any(|m| m.tab == u) {
                    u
                } else {
                    return Err(());
                }
            }
        }
        None => match models.first() {
            Some(m) => m.tab.to_string(),
            None => return Ok(()),
        },
    };
    *lam.model_tab.borrow_mut() = Some(tab);
    Ok(())
}

/// `$this->modelClass`
pub fn model_class(lam: &LeftAndMain) -> Option<&'static str> {
    let tab = lam.model_tab.borrow().clone()?;
    managed_models(lam.class).iter().find(|m| m.tab == tab).map(|m| m.data_class)
}

/// getLinkForModelTab()
pub fn link_for_model_tab(lam: &LeftAndMain, tab: &str) -> String {
    lam.class.link(&sanitise_class_name(tab))
}

fn lookup(lam: &Rc<LeftAndMain>, name: &str, _args: &[Value], r: &Renderer) -> Option<Value> {
    match name {
        // getManagedModelTabs()
        "managedmodeltabs" | "getmanagedmodeltabs" => {
            let current = lam.model_tab.borrow().clone().unwrap_or_default();
            let tabs: Vec<Value> = managed_models(lam.class)
                .iter()
                .map(|m| {
                    ArrayData::new([
                        ("Title", Value::text(r.engine.translate(m.title.0, m.title.1))),
                        ("Tab", Value::text(m.tab)),
                        ("ClassName", Value::text(m.data_class)),
                        ("Link", Value::text(link_for_model_tab(lam, m.tab))),
                        ("LinkOrCurrent", Value::text(if m.tab == current { "current" } else { "link" })),
                    ])
                    .value()
                })
                .collect();
            Some(Value::List(Rc::new(tabs)))
        }
        // ModelAdmin::Breadcrumbs(): the managed model as the root node
        "breadcrumbs" => {
            let items: Vec<Value> = breadcrumbs(lam, r)
                .into_iter()
                .map(|(title, link)| ArrayData::new([("Title", Value::text(title)), ("Link", link.map(Value::text).unwrap_or(Value::Null))]).value())
                .collect();
            Some(Value::List(Rc::new(items)))
        }
        _ => None,
    }
}

/// getGridFieldConfig(): GridFieldConfig_RecordEditor(page_length) + export / print / import
/// buttons, the paginator moved last
fn grid_field_config(lam: &LeftAndMain, r: &Renderer) -> Vec<Rc<dyn GridFieldComponent>> {
    let show_search = lam.class.ancestry().iter().rev().map(|c| c.show_search_form).next().unwrap_or(true);
    let show_import = lam.class.ancestry().iter().rev().map(|c| c.show_import_form).next().unwrap_or(true);
    let mut c: Vec<Rc<dyn GridFieldComponent>> = vec![
        Rc::new(GridFieldButtonRow::new("before")),
        Rc::new(add_new_button(lam, r)),
        Rc::new(GridFieldToolbarHeader),
        Rc::new(GridFieldSortableHeader::default()),
    ];
    if show_search {
        c.push(Rc::new(GridFieldFilterHeader::default()));
    }
    c.extend::<Vec<Rc<dyn GridFieldComponent>>>(vec![
        Rc::new(GridFieldDataColumns::default()),
        Rc::new(GridFieldEditButton::default()),
        Rc::new(GridFieldDeleteAction::new(false)),
        Rc::new(GridFieldActionMenu),
        Rc::new(GridFieldPageCount::new("toolbar-header-right")),
        Rc::new(GridFieldDetailForm::default()),
        Rc::new(GridFieldExportButton::new("buttons-before-left")),
        Rc::new(GridFieldPrintButton::new("buttons-before-left")),
        Rc::new(GridFieldPaginator::new(Some(page_length()))),
    ]);
    if show_import {
        let mut button = GridFieldImportButton::new("buttons-before-left");
        button.import_form = import_form(lam, r);
        button.modal_title = Some(r.engine.translate("SilverStripe\\Admin\\ModelAdmin.IMPORT", "Import from CSV"));
        // SecurityAdmin::getGridFieldConfig(): limit import to admin since the import logic can affect assigned
        // permissions; the modal title of the model
        if import_allowed(lam) {
            if lam.class.is_a(crate::security_admin::SECURITY_ADMIN) {
                match model_class(lam) {
                    Some("SilverStripe\\Security\\Member") => button.modal_title = Some(r.engine.translate("SilverStripe\\Admin\\SecurityAdmin.IMPORTUSERS", "Import users")),
                    Some("SilverStripe\\Security\\Group") => button.modal_title = Some(r.engine.translate("SilverStripe\\Admin\\SecurityAdmin.IMPORTGROUPS", "Import groups")),
                    _ => {}
                }
            }
            c.push(Rc::new(button));
        }
    }
    c
}

/// GridFieldAddNewButton('buttons-before-left') of the managed model: canCreate() and i18n_singular_name() of a
/// new record
fn add_new_button(lam: &LeftAndMain, r: &Renderer) -> GridFieldAddNewButton {
    let (can_create, singular) = match model_class(lam).and_then(new_record) {
        Some(rec) => (rec.can_create(lam.st.member.as_deref()), rec.singular_name(r.engine)),
        None => (false, String::new()),
    };
    GridFieldAddNewButton::new("buttons-before-left", can_create, &singular)
}

/// A new record of a managed model (`item/new`): None when its CMS fields are not ported
fn new_record(data_class: &str) -> Option<Rc<dyn DetailRecord>> {
    match data_class {
        "SilverStripe\\Security\\Member" => Some(Rc::new(MemberRecord::new_record())),
        "SilverStripe\\Security\\Group" => Some(Rc::new(GroupRecord::new_record())),
        "SilverStripe\\Security\\PermissionRole" => Some(Rc::new(PermissionRoleRecord::new_record())),
        _ => None,
    }
}

/// SecurityAdmin::getGridFieldConfig(): no import without ADMIN or for roles
fn import_allowed(lam: &LeftAndMain) -> bool {
    if lam.class.is_a(crate::security_admin::SECURITY_ADMIN) {
        let admin = lam.st.member.as_deref().is_some_and(|m| m.has_permission(&["ADMIN"]));
        return admin && model_class(lam) != Some("SilverStripe\\Security\\PermissionRole");
    }
    true
}

/// PHP uniqid()
pub fn uniqid() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{:8x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// The GridField of a model class with the request state (ModelAdmin::getGridField())
pub fn grid_field(lam: &Rc<LeftAndMain>, name: &str, form_action: &str, data_class: &str, components: Vec<Rc<dyn GridFieldComponent>>, r: &Renderer) -> Option<GridField> {
    let hook = lam.class.ancestry().iter().rev().find_map(|c| c.model_list)?;
    let (model, list) = hook(lam, data_class, r)?;
    let mut gf = GridField::new(name, "Form_EditForm", form_action, model, list, components);
    gf.list_source = Some(framework::forms::grid_field::grid_field::GridList::DataList { class: data_class.to_string() });
    gf.request_vars = parse_query(lam.st.req.query.as_deref().unwrap_or(""));
    gf.sudo_mode_active = lam.st.sudo_mode_active;
    Some(gf)
}

/// ModelAdmin::getEditForm()
fn edit_form(lam: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    edit_form_with_grid(lam, r, None)
}

/// ModelAdmin::getEditForm() whose GridField is the given one (GridField::gridFieldAlterAction() renders the
/// form with the GridField it changed)
fn edit_form_with_grid(lam: &Rc<LeftAndMain>, r: &Renderer, grid: Option<Rc<GridField>>) -> Form {
    let Some(tab) = lam.model_tab.borrow().clone() else { return lam.empty_form() };
    let Some(data_class) = model_class(lam) else { return lam.empty_form() };
    let action = join_links(&[&link_for_model_tab(lam, &tab), "EditForm"]);
    let gf = match grid {
        Some(gf) => gf,
        None => {
            let Some(mut gf) = grid_field(lam, &sanitise_class_name(&tab), &action, data_class, grid_field_config(lam, r), r) else { return lam.empty_form() };
            // Form::requireSudoMode()
            gf.form_requires_sudo_mode = gf.model.require_sudo_mode && !lam.st.sudo_mode_active;
            Rc::new(gf)
        }
    };
    let requires_sudo = gf.form_requires_sudo_mode;
    let html = gf.field_holder(r);
    lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));
    // Form::forTemplate() of the import form in the GridFieldImportButton modal: clearMessage() clears the form state
    let import_rendered = gf.components.borrow().iter().any(|c| c.as_any().downcast_ref::<GridFieldImportButton>().is_some_and(|b| b.rendered.get()));
    if import_rendered {
        lam.session_clears.borrow_mut().extend(["FormInfo.Form_ImportForm.result".to_string(), "FormInfo.Form_ImportForm.data".to_string()]);
    }

    let mut fields = vec![];
    if requires_sudo {
        fields.push(sudo_mode_password_field());
    }
    fields.push(FormField::literal(&gf.name, &html));
    fields.push(FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&lam.st.security_id), "Form_EditForm"));
    let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_EditForm", &action, fields, vec![]);
    form.add_extra_class("cms-edit-form cms-panel-padded center flexbox-area-grow");
    form.template = Some(lam.get_templates_with_suffix("_EditForm"));
    form.set_attribute("data-pjax-fragment", "CurrentForm");
    form.controller = Some(lam.value());
    // Form::__construct(): restoreFormState() (the form message); forTemplate() clears the form state
    let restored = lam.edit_form_session_result.borrow_mut().take();
    if let Some(result) = restored.and_then(|v| framework::forms::validation::ValidationResult::parse(&v.to_php_string())) {
        if let Some(m) = result.messages.iter().filter(|m| m.field_name.is_empty()).last() {
            form.message = Some(m.message.clone());
            form.message_type = m.message_type.clone();
            form.message_cast_html = m.cast == framework::forms::validation::CAST_HTML;
        }
        lam.session_clears.borrow_mut().extend(["FormInfo.Form_EditForm.result".to_string(), "FormInfo.Form_EditForm.data".to_string()]);
    }
    form
}

/// SudoModePasswordField (framework/src/Forms/SudoModePasswordField.php)
pub fn sudo_mode_password_field() -> FormField {
    FormField::new(FieldKind::Password, &format!("SudoModePasswordField-{}", uniqid()), Some(""), None, "Form_EditForm")
        .add_extra_class("SudoModePasswordField no-change-track")
        .attr("autocomplete", "off")
}

/// ModelAdmin::Breadcrumbs(false): the managed model with the GET vars, as (Title, Link)
pub fn breadcrumbs(lam: &LeftAndMain, r: &Renderer) -> Vec<(String, Option<String>)> {
    let tab = lam.model_tab.borrow().clone().unwrap_or_default();
    let title = managed_models(lam.class).iter().find(|m| m.tab == tab).map(|m| r.engine.translate(m.title.0, m.title.1)).unwrap_or_default();
    // http_build_query($params) of the GET vars without `url`
    let params: Vec<String> = parse_query(lam.st.req.query.as_deref().unwrap_or(""))
        .into_iter()
        .filter(|(k, _)| k != "url")
        .map(|(k, v)| format!("{}={}", urlencode(&k), urlencode(&v)))
        .collect();
    let link = join_links(&[&link_for_model_tab(lam, &tab), &format!("?{}", params.join("&"))]);
    vec![(title, Some(link))]
}

/// The EditForm's request handler for the rest of the URL (`$ModelClass/EditForm/field/…`) without a session
fn handle_action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    if !action.eq_ignore_ascii_case("EditForm") || params.len() <= 2 {
        return None;
    }
    let mut session = framework::control::session::Session::new(std::path::PathBuf::new());
    Some(handle_edit_form_field(lam, &params[2..], r, &mut session))
}

/// The EditForm's request handler for the rest of the URL (`$ModelClass/EditForm/field/…`)
fn handle_sub_url(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<Response> {
    if !action.eq_ignore_ascii_case("EditForm") || params.len() <= 2 {
        return None;
    }
    Some(handle_edit_form_field(lam, &params[2..], r, session))
}

/// The record of `item/<ID>` of a managed model (None: not found in the list)
fn detail_record(lam: &LeftAndMain, data_class: &str, gf: &GridField, item_id: &str) -> Result<Option<Rc<dyn DetailRecord>>, ()> {
    // GridFieldDetailForm::handleItem(): a non-numeric ID is a new record of the model class
    let n = framework::php_serialize::PhpValue::str(item_id);
    if !n.is_numeric() {
        return new_record(data_class).map(Some).ok_or(());
    }
    let id = n.to_int();
    // GridFieldDetailForm::handleItem(): `$gridField->getList()->byID($id)`
    if !gf.list.iter().any(|rec| rec.id() == id) {
        return Ok(None);
    }
    match data_class {
        "SilverStripe\\Security\\Member" => Ok(MemberRecord::load(&lam.st.store, id).map(|m| Rc::new(m) as Rc<dyn DetailRecord>)),
        "SilverStripe\\Security\\Group" => Ok(GroupRecord::load(&lam.st.store, id).map(|g| Rc::new(g) as Rc<dyn DetailRecord>)),
        "SilverStripe\\Security\\PermissionRole" => Ok(PermissionRoleRecord::load(&lam.st.store, id).map(|g| Rc::new(g) as Rc<dyn DetailRecord>)),
        // the CMS fields of other models are not ported yet
        _ => Err(()),
    }
}

/// `EditForm/field/<name>/item/<ID>[/<action>]` of ModelAdmin: Form::handleField() → GridField →
/// GridFieldDetailForm::handleItem() → GridFieldDetailForm_ItemRequest view() / edit()
pub fn handle_edit_form_field(lam: &Rc<LeftAndMain>, rest: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Response {
    let res = edit_form_field(lam, rest, r, session);
    // SessionStore::save() of the actions of the GridFields rendered in item edit forms
    for (k, v) in framework::forms::grid_field_form_field::take_session_writes() {
        session.set(&k, v);
    }
    res
}

/// The managed model's GridField of the edit form, readonly while the form requires sudo mode
fn edit_form_grid_field(lam: &Rc<LeftAndMain>, r: &Renderer) -> Option<Rc<GridField>> {
    let tab = lam.model_tab.borrow().clone()?;
    let data_class = model_class(lam)?;
    let action = join_links(&[&link_for_model_tab(lam, &tab), "EditForm"]);
    let mut gf = grid_field(lam, &sanitise_class_name(&tab), &action, data_class, grid_field_config(lam, r), r)?;
    // the request was routed to the EditForm action: the states of other GridFields stay in the links
    gf.request_has_action = true;
    // Form::requireSudoMode() → makeReadonly(): the GridField's readonly transformation
    let requires_sudo = gf.model.require_sudo_mode && !lam.st.sudo_mode_active;
    gf.form_requires_sudo_mode = requires_sudo;
    let gf = Rc::new(gf);
    if requires_sudo {
        gf.perform_readonly_transformation();
        gf.set_readonly(true);
    }
    Some(gf)
}

/// GridField::index() → gridFieldAlterAction(): the CSRF check, the posted GridState and the posted actions on
/// `gf`, then the changed GridField built again by `rebuild(state)` – its field holder for `X-Pjax: CurrentField`,
/// else the form (`form(field)`)
fn grid_field_alter_action(
    lam: &Rc<LeftAndMain>,
    r: &Renderer,
    session: &mut framework::control::session::Session,
    gf: &Rc<GridField>,
    rebuild: &dyn Fn(&str) -> Option<Rc<GridField>>,
    form: &dyn Fn(Rc<GridField>) -> String,
) -> Response {
    let st = &lam.st;
    let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
    if st.security_id.is_empty() || token.as_deref() != Some(st.security_id.as_str()) {
        let message = r.engine.t(
            "SilverStripe\\Forms\\Form.CSRF_FAILED_MESSAGE",
            "There seems to have been a technical problem. Please click the back button, refresh your browser, and try again.",
            &[],
        );
        return error_response(lam, r, 400, &message);
    }
    // `$request->requestVars()`
    let mut data = parse_query(st.req.query.as_deref().unwrap_or(""));
    data.extend(st.http.post_vars());
    let ctx = framework::forms::grid_field::grid_field::GridActionContext { ds: &st.store, i18n: &r.engine.i18n };
    let load = |id: &str| session.get(id).cloned().unwrap_or(framework::php_serialize::PhpValue::Null);
    match gf.grid_field_alter_action(&data, &load, &ctx) {
        Ok(true) => {}
        // InvalidArgumentException "Can't handle action"
        Ok(false) => return crate::admin_root_controller::exception_response(st),
        Err(e) if e.class == framework::orm::data_object::VALIDATION_EXCEPTION => return validation_exception_response(lam, r, &e),
        Err(_) => return crate::admin_root_controller::exception_response(st),
    }
    let Some(changed) = rebuild(&gf.state_value()) else { return error_response(lam, r, 404, "") };
    let body = if st.header("x-pjax") == Some("CurrentField") {
        let html = changed.field_holder(r);
        for (k, v) in changed.session_writes.borrow_mut().drain(..) {
            session.set(&k, v);
        }
        html
    } else {
        form(changed)
    };
    html_response(200, body)
}

/// An uncaught ValidationException of a GridField action
fn validation_exception_response(lam: &Rc<LeftAndMain>, _r: &Renderer, _e: &framework::orm::data_object::OrmError) -> Response {
    crate::admin_root_controller::exception_response(&lam.st)
}

/// GridField::handleRequest() of a component URL other than `item/<ID>`: GridFieldFilterHeader's `GET SearchForm`
/// then its form's `schema` (FormRequestHandler::getSchema()); `schema/<more>` is the form handler's plain 404,
/// every other URL the CMS 404 page (the URL handlers of the export / print buttons answer the form's action, the
/// GET URL ends in httpError(404))
pub fn grid_field_sub_url(lam: &Rc<LeftAndMain>, gf: &GridField, action: &str, rest: &[&str], r: &Renderer) -> Response {
    if action == "SearchForm" {
        let ctx = UrlContext {
            controller_title: lam.title(r.engine),
            member_name: lam.st.member.as_deref().map(|m| m.name()).unwrap_or_default(),
            rest: rest.iter().map(|s| s.to_string()).collect(),
            url: lam.st.req.url.trim_start_matches('/').to_string(),
            schema_header: lam.st.header("x-formschema-request").map(str::to_string),
        };
        if let Some(mut res) = gf.handle_url(action, &ctx, r) {
            // the CMS responses are never cached (HTTPCacheControlMiddleware::disableCache() of LeftAndMain)
            if res.header("cache-control").is_none() {
                res.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
            }
            return res;
        }
        if rest.len() > 1 && rest[0] == "schema" {
            return plain_error(404, SUB_URLS_ERROR);
        }
    }
    error_response(lam, r, 404, "")
}

fn edit_form_field(lam: &Rc<LeftAndMain>, rest: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Response {
    let Some(tab) = lam.model_tab.borrow().clone() else { return error_response(lam, r, 404, "") };
    let Some(data_class) = model_class(lam) else { return error_response(lam, r, 404, "") };
    let action = join_links(&[&link_for_model_tab(lam, &tab), "EditForm"]);
    let name = sanitise_class_name(&tab);
    // `field/<name>/index|gridFieldAlterAction`: GridField::index() (a field the form doesn't have: the empty
    // result of handleField()); `field/<name>` itself goes to gridFieldAlterAction() below
    if let ["field", field, idx @ ..] = rest {
        if crate::admin_root_controller::is_grid_field_index(idx) && !(idx.is_empty() && *field == name) {
            if *field != name {
                return if idx.is_empty() { html_response(200, String::new()) } else { error_response(lam, r, 404, "") };
            }
            return crate::admin_root_controller::grid_field_index(
                lam,
                r,
                || match grid_field(lam, &name, &action, data_class, grid_field_config(lam, r), r) {
                    Some(gf) => {
                        let gf = Rc::new(gf);
                        let html = gf.field_holder(r);
                        lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));
                        html
                    }
                    None => String::new(),
                },
                || lam.edit_form_html(r),
            );
        }
    }
    let (item_id, mut tail) = match rest {
        ["field", field] if *field == name => {
            let Some(gf) = edit_form_grid_field(lam, r) else { return error_response(lam, r, 404, "") };
            let rebuild = |state: &str| {
                let gf = edit_form_grid_field(lam, r)?;
                gf.set_state_value(state);
                Some(gf)
            };
            let form = |gf: Rc<GridField>| {
                use framework::view::value::ViewData;
                framework::forms::FormRef(Rc::new(edit_form_with_grid(lam, r, Some(gf)))).for_template(r)
            };
            return grid_field_alter_action(lam, r, session, &gf, &rebuild, &form);
        }
        ["field", field, "item", id, tail @ ..] if *field == name => (*id, tail),
        ["field", field, sub, rest @ ..] if *field == name => {
            let Some(gf) = grid_field(lam, &name, &action, data_class, grid_field_config(lam, r), r) else { return error_response(lam, r, 404, "") };
            return grid_field_sub_url(lam, &gf, sub, rest, r);
        }
        // FormRequestHandler::handleField() of an unknown field: the form handler's plain 404
        ["field", ..] => return plain_error(404, SUB_URLS_ERROR),
        _ => return error_response(lam, r, 404, ""),
    };
    let Some(mut gf) = grid_field(lam, &name, &action, data_class, grid_field_config(lam, r), r) else { return error_response(lam, r, 404, "") };
    // the request was routed to the EditForm action: the states of other GridFields stay in the links
    gf.request_has_action = true;
    // Form::requireSudoMode() → makeReadonly(): the GridField's readonly transformation
    let requires_sudo = gf.model.require_sudo_mode && !lam.st.sudo_mode_active;
    gf.form_requires_sudo_mode = requires_sudo;
    let gf = Rc::new(gf);
    if requires_sudo {
        gf.perform_readonly_transformation();
        gf.set_readonly(true);
    }
    if !gf.components().iter().any(|c| c.class() == framework::forms::grid_field::grid_field_detail_form::CLASS) {
        return error_response(lam, r, 404, "");
    }
    let record = match detail_record(lam, data_class, &gf, item_id) {
        Ok(Some(rec)) => rec,
        Ok(None) => return error_response(lam, r, 404, "That record was not found"),
        Err(()) => return plain_error(500, ""),
    };
    let ctx = ItemRequestContext {
        parent_breadcrumbs: Some(breadcrumbs(lam, r)),
        toplevel_link: lam.link(""),
        is_admin_controller: true,
        security_token: Some(SecurityToken { name: "SecurityID".into(), value: lam.st.security_id.clone() }),
        sudo_mode_active: lam.st.sudo_mode_active,
        current_member: lam.st.member.clone(),
        update_form_actions: vec![crate::forms::grid_field_detail_form_unsaved_changes_indicator_extension::update_form_actions],
        restore_result: Default::default(),
        list_relation: None,
    };
    let mut req = Rc::new(GridFieldDetailFormItemRequest::new(gf, record, ctx));
    // a nested GridField of the item edit form: `ItemEditForm/field/<name>/item/<ID>…` (FormRequestHandler::handleField()
    // → GridFieldDetailForm::handleItem() with the ItemRequest as the popup controller)
    while let ["ItemEditForm", "field", sub, "item", sub_id, rest @ ..] = tail {
        let form = match req.item_edit_form(r, &lam.st.store) {
            Ok(f) => f,
            Err(ItemResponse::Error(code, msg)) => return error_response(lam, r, code, &msg),
            Err(_) => return error_response(lam, r, 404, ""),
        };
        let Some(field) = form.fields().data_field_by_name(sub) else { return plain_error(404, SUB_URLS_ERROR) };
        let nested = field.borrow().downcast_ref::<GridFieldFormField>().map(|f| f.grid_field());
        let Some(mut gf) = nested else { return error_response(lam, r, 404, "") };
        // the nested request is routed by the ItemRequest's `$Action` rule: the states of other GridFields from
        // the request stay in the links
        if let Some(g) = Rc::get_mut(&mut gf) {
            g.request_has_action = true;
        }
        if !gf.components().iter().any(|c| c.class() == framework::forms::grid_field::grid_field_detail_form::CLASS) {
            return error_response(lam, r, 404, "");
        }
        let class = gf.model.class.clone();
        let parent = req.record.clone();
        let record = match detail_record(lam, &class, &gf, sub_id) {
            Ok(Some(rec)) => rec,
            Ok(None) => return error_response(lam, r, 404, "That record was not found"),
            Err(()) => return plain_error(500, ""),
        };
        let ctx = ItemRequestContext {
            parent_breadcrumbs: Some(req.breadcrumb_items(r.engine).into_iter().map(|(t, l, _)| (t, l)).collect()),
            toplevel_link: lam.link(""),
            is_admin_controller: true,
            security_token: Some(SecurityToken { name: "SecurityID".into(), value: lam.st.security_id.clone() }),
            sudo_mode_active: lam.st.sudo_mode_active,
            current_member: lam.st.member.clone(),
            update_form_actions: vec![crate::forms::grid_field_detail_form_unsaved_changes_indicator_extension::update_form_actions],
            restore_result: Default::default(),
            // the nested GridField's list: `$parent->$name()`
            list_relation: Some((parent.class_name(), parent.id(), sub.to_string())),
        };
        req = Rc::new(GridFieldDetailFormItemRequest::new(gf, record, ctx));
        tail = rest;
    }
    // a GridField of the item edit form: `ItemEditForm/field/<name>` (GridField::index() → gridFieldAlterAction()),
    // `…/search` (GridFieldAddExistingAutocompleter::doSearch())
    if let ["ItemEditForm", "field", sub, action @ ..] = tail {
        if action.len() > 1 {
            return error_response(lam, r, 404, "");
        }
        // ConfirmedPasswordField::strength() of the item edit form (Member's Password)
        if action == ["strength"] {
            let form = match req.item_edit_form(r, &lam.st.store) {
                Ok(f) => f,
                Err(ItemResponse::Error(code, msg)) => return error_response(lam, r, code, &msg),
                Err(_) => return error_response(lam, r, 404, ""),
            };
            if let Some(field) = form.fields().data_field_by_name(sub) {
                if field.borrow().downcast_ref::<ConfirmedPasswordField>().is_some() {
                    let (status, body) = ConfirmedPasswordField::strength(lam.st.http.is_post(), &lam.st.http.body, &r.engine.i18n);
                    return match body {
                        Some(body) => crate::admin_root_controller::json_response(status, body),
                        None if status == 500 => exception_response(&lam.st),
                        None => error_response(lam, r, status, ""),
                    };
                }
            }
        }
        let nested = |state: Option<&str>| -> Result<(Rc<framework::forms::form::Form>, framework::forms::form_field::FieldRc), Response> {
            let form = match req.item_edit_form(r, &lam.st.store) {
                Ok(f) => f,
                Err(ItemResponse::Error(code, msg)) => return Err(error_response(lam, r, code, &msg)),
                Err(_) => return Err(error_response(lam, r, 404, "")),
            };
            let Some(field) = form.fields().data_field_by_name(sub) else { return Err(plain_error(404, SUB_URLS_ERROR)) };
            {
                let mut f = field.borrow_mut();
                let Some(gf) = f.downcast_mut::<GridFieldFormField>() else { return Err(error_response(lam, r, 404, "")) };
                gf.pjax_header = lam.st.header("x-pjax").map(str::to_string);
                gf.posted_state = state.map(str::to_string);
            }
            Ok((form, field))
        };
        let (_form, field) = match nested(None) {
            Ok(n) => n,
            Err(res) => return res,
        };
        let gf = field.borrow().downcast_ref::<GridFieldFormField>().map(|f| f.grid_field()).expect("a GridField");
        return match action {
            [] => {
                // the item request was routed by its `$Action`: the GridField states of the request stay in the links
                let mut vars = parse_query(lam.st.req.query.as_deref().unwrap_or(""));
                vars.extend(lam.st.http.post_vars());
                let rebuild = |state: &str| {
                    let (_form, field) = nested(Some(state)).ok()?;
                    let mut gf = field.borrow().downcast_ref::<GridFieldFormField>().map(|f| f.grid_field())?;
                    if let Some(g) = Rc::get_mut(&mut gf) {
                        g.request_vars = vars.clone();
                        g.request_has_action = true;
                    }
                    Some(gf)
                };
                let form = |changed: Rc<GridField>| match nested(Some(&changed.state_value())) {
                    Ok((form, _)) => form.for_template(r),
                    Err(_) => String::new(),
                };
                grid_field_alter_action(lam, r, session, &gf, &rebuild, &form)
            }
            [a] if a.eq_ignore_ascii_case("search") => {
                let Some(c) = gf.components().into_iter().find(|c| c.class() == framework::forms::grid_field::grid_field_add_existing_autocompleter::CLASS) else {
                    return error_response(lam, r, 404, "");
                };
                let auto = c.as_any().downcast_ref::<framework::forms::grid_field::grid_field_add_existing_autocompleter::GridFieldAddExistingAutocompleter>().expect("the autocompleter");
                let store = &lam.st.store;
                let member = lam.st.member.clone();
                let search = lam.st.http.request_var("gridfield_relationsearch").unwrap_or_default();
                // the results format of a Member (`$Title`, `$Email`)
                let render = |id: i64, format: &str| {
                    let title = MemberRecord::load(store, id).and_then(|m| m.title()).unwrap_or_default();
                    let email = framework::orm::data_object::DataObject::get_by_id(store, &gf.model.class, id)
                        .ok()
                        .flatten()
                        .map(|o| o.get_str("Email"))
                        .unwrap_or_default();
                    format.replace("$Title", &title).replace("$Email", &email)
                };
                let can_view = |id: i64| MemberRecord::load(store, id).is_some_and(|m| m.can_view(member.as_deref()));
                match auto.do_search(&gf, store, &search, &render, &can_view) {
                    Ok(json) => Response { status: 200, headers: vec![("content-type", "application/json".into())], body: json },
                    Err(_) => crate::admin_root_controller::exception_response(&lam.st),
                }
            }
            // RequestHandler::handleAction() of the GridField
            [a] => error_response(lam, r, 404, &format!("Action '{a}' isn't available on this handler.")),
            _ => unreachable!(),
        };
    }
    let item_action = match tail {
        [] => "index",
        [a] => *a,
        _ => return error_response(lam, r, 404, ""),
    };
    let is_ajax = lam.st.is_ajax();
    let res = match item_action.to_ascii_lowercase().as_str() {
        "index" | "edit" | "view" => {
            // Form::__construct(): restoreFormState() (the messages)
            *req.ctx.restore_result.borrow_mut() = session.get(ITEM_EDIT_FORM_SESSION_RESULT).and_then(|v| ValidationResult::parse(&v.to_php_string()));
            let res = if item_action.eq_ignore_ascii_case("view") { req.view(r, &lam.st.store, is_ajax) } else { req.edit(r, &lam.st.store, is_ajax) };
            if !matches!(res, ItemResponse::Error(..)) {
                // Form::forTemplate(): clearMessage() clears the form state
                session.clear(ITEM_EDIT_FORM_SESSION_RESULT);
                session.clear(ITEM_EDIT_FORM_SESSION_DATA);
            }
            res
        }
        "itemeditform" => return item_edit_form_submission(lam, r, &req, session),
        // RequestHandler::handleAction(): unknown actions
        _ => return error_response(lam, r, 404, &format!("Action '{item_action}' isn't available on this handler.")),
    };
    item_response(lam, r, &req, res, None)
}

/// The response of an item request's action for the toplevel controller (`x_status`: the X-Status header of the
/// controller response)
pub fn item_response(lam: &Rc<LeftAndMain>, r: &Renderer, _req: &Rc<GridFieldDetailFormItemRequest>, res: ItemResponse, x_status: Option<String>) -> Response {
    let is_ajax = lam.st.is_ajax();
    let mut out = match res {
        ItemResponse::Html(html) => html_response(200, html),
        ItemResponse::Content(html) => html_response(200, render_main(lam, r, HashMap::from([("content".to_string(), Value::html(html))]))),
        ItemResponse::Negotiate { form, breadcrumbs } => {
            match respond(lam.st.header("x-pjax"), is_ajax, true, |f| match f {
                "default" | "Content" | "CurrentForm" => Some(Json::Str(form.clone())),
                "Breadcrumbs" => Some(Json::Str(breadcrumbs.clone())),
                // Assume valid by default, mirroring LeftAndMain's response negotiator
                "ValidationResult" => Some(Json::Str(prepare_data_for_pjax(&Json::Map(vec![
                    ("isValid".into(), Json::Bool(true)),
                    ("messages".into(), Json::str("")),
                ])))),
                _ => None,
            }) {
                Negotiated::Default => html_response(200, form),
                Negotiated::Json(body) => json_response(200, body),
                Negotiated::Error(code, msg) => error_response(lam, r, code, &msg),
            }
        }
        ItemResponse::Error(code, msg) => return error_response(lam, r, code, &msg),
        ItemResponse::Redirect { url, pjax_content } => {
            // Controller::removeAction() of the request URL: the toplevel controller's action is not at its end
            let url = if url.is_empty() { lam.st.req.url.trim_start_matches('/').to_string() } else { url };
            let mut extra: Vec<(&'static str, String)> = vec![];
            if let Some(status) = x_status {
                extra.push(("x-status", status));
            }
            if pjax_content {
                extra.push(("x-pjax", "Content".to_string()));
            }
            return crate::admin_root_controller::admin_redirect(lam, &url, extra);
        }
    };
    if let Some(status) = x_status {
        out.headers.push(("x-status", status));
    }
    out
}

/// Form::httpSubmission() of the ItemEditForm (`…/item/<ID>/ItemEditForm`), then its action: doSave() / doDelete()
fn item_edit_form_submission(lam: &Rc<LeftAndMain>, r: &Renderer, req: &Rc<GridFieldDetailFormItemRequest>, session: &mut framework::control::session::Session) -> Response {
    use framework::forms::form_request_handler::FormRequestHandler;
    use framework::forms::grid_field::grid_field_detail_form_item_request::ActionError;
    let store = &lam.st.store;
    let form = match req.item_edit_form(r, store) {
        Ok(f) => f,
        Err(res) => return item_response(lam, r, req, res, None),
    };
    // ItemEditForm(): setValidationResponseCallback() – for an ajax request the negotiated response with the
    // form and the ValidationResult (the result is kept for the response built below)
    let failed: Rc<std::cell::RefCell<Option<ValidationResult>>> = Rc::default();
    if lam.st.is_ajax() {
        let keep = failed.clone();
        form.set_validation_response_callback(Some(Rc::new(move |result: &ValidationResult| {
            *keep.borrow_mut() = Some(result.clone());
            Some(Response { status: 200, headers: vec![], body: String::new() })
        })));
    }
    let validation_response = |result: &ValidationResult| -> Response {
        let html = form.for_template(r);
        let validation = format!(
            "<script type=\"application/json\">{{\"isValid\":{},\"messages\":{}}}</script>",
            result.is_valid(),
            result.get_messages().json_encode()
        );
        let breadcrumbs = req.breadcrumbs_fragment(r);
        match respond(lam.st.header("x-pjax"), lam.st.is_ajax(), true, |f| match f {
            "default" | "Content" | "CurrentForm" => Some(Json::Str(html.clone())),
            "Breadcrumbs" => Some(Json::Str(breadcrumbs.clone())),
            "ValidationResult" => Some(Json::Str(validation.clone())),
            _ => None,
        }) {
            Negotiated::Default => html_response(200, html.clone()),
            Negotiated::Json(body) => json_response(200, body),
            Negotiated::Error(code, msg) => error_response(lam, r, code, &msg),
        }
    };
    let handler = FormRequestHandler::new(form.clone());
    let sub = match handler.http_submission(&lam.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(_) if failed.borrow().is_some() => {
            let result = failed.borrow().clone().expect("the validation result");
            form.load_messages_from(&result);
            return validation_response(&result);
        }
        Err(res) if res.status >= 400 => return error_response(lam, r, res.status, &res.body),
        Err(res) => return res,
    };
    let func = sub.func_name.clone().unwrap_or_default();
    let is_ajax = lam.st.is_ajax();
    let res = match func.to_ascii_lowercase().as_str() {
        "dosave" => {
            let in_list = |id: i64| list_contains(lam, req, id);
            req.do_save(&form, &sub.vars, r, store, session, is_ajax, &in_list)
        }
        "dodelete" => req.do_delete(&form, Some("Form_EditForm"), r.engine, store, session),
        _ => return error_response(lam, r, 404, "Could not find a suitable form-action callback function"),
    };
    match res {
        Ok(action) => item_response(lam, r, req, action.response, action.x_status),
        // a ValidationException of the action: the form's messages and the validation error response
        Err(ActionError::Validation(result)) => {
            form.load_messages_from(&result);
            let res = handler.get_validation_error_response(&lam.st.http, session, &result, Some(r));
            match failed.borrow().clone() {
                Some(result) => validation_response(&result),
                None if res.status >= 400 => error_response(lam, r, res.status, &res.body),
                None => res,
            }
        }
        Err(ActionError::Http(code, msg)) => error_response(lam, r, code, &msg),
        Err(ActionError::Orm(_)) => crate::admin_root_controller::exception_response(&lam.st),
    }
}

/// `$this->gridField->getList()->filter('ID', $id)->exists()` after a save: the managed model's list holds every
/// record of the class, a nested list the records of its relation
fn list_contains(lam: &LeftAndMain, req: &GridFieldDetailFormItemRequest, id: i64) -> bool {
    let store = &lam.st.store;
    match &req.ctx.list_relation {
        Some((class, parent_id, name)) => framework::orm::data_object::DataObject::get_by_id(store, class, *parent_id)
            .ok()
            .flatten()
            .and_then(|parent| framework::orm::many_many_list::ManyManyList::for_relation(&parent, name))
            .and_then(|list| list.column_ids(store).ok())
            .is_some_and(|ids| ids.contains(&id)),
        None => req.record.load_by_id(store, id).is_some(),
    }
}

/// `$showImportForm` of the admin class
fn show_import_form(lam: &LeftAndMain) -> bool {
    lam.class.ancestry().iter().rev().map(|c| c.show_import_form).next().unwrap_or(true)
}

/// The permission check of an imported record: the record's CMS class (canEdit(), canCreate(), canDelete()),
/// DataObject's ADMIN check for the others
fn record_access(lam: &LeftAndMain) -> RecordAccess {
    let viewer = lam.st.member.clone();
    Rc::new(move |ds: &framework::orm::DataStore, obj: &framework::orm::data_object::DataObject, can: Can| {
        let member = viewer.as_deref();
        let Some(proto) = new_record(obj.class()) else { return member.is_some_and(|m| m.has_permission(&["ADMIN"])) };
        let rec = if obj.id() > 0 { proto.load_by_id(ds, obj.id()) } else { Some(proto) };
        let Some(rec) = rec else { return false };
        match can {
            Can::Edit => rec.can_edit(member),
            Can::Create => rec.can_create(member),
            Can::Delete => rec.can_delete(member),
        }
    })
}

/// getModelImporters()[$modelTab]: SecurityAdmin.model_importers (members and groups), else a CsvBulkLoader of
/// each managed model; setCheckPermissions(true)
fn model_importer(lam: &LeftAndMain) -> Option<Box<dyn BulkLoader>> {
    let tab = lam.model_tab.borrow().clone()?;
    let data_class = model_class(lam)?;
    let mut importer: Box<dyn BulkLoader> = if lam.class.is_a(crate::security_admin::SECURITY_ADMIN) {
        match tab.as_str() {
            "users" | "SilverStripe\\Security\\Member" => Box::new(MemberCsvBulkLoader::new(Some(data_class))),
            "groups" | "SilverStripe\\Security\\Group" => Box::new(GroupCsvBulkLoader::new(Some(data_class))),
            _ => return None,
        }
    } else {
        let mut loader = CsvBulkLoader::new(data_class);
        if let Some(spec) = framework::orm::data_object_schema::DataObjectSchema::spec(data_class) {
            loader.spec_db = spec.db;
            loader.spec_relations = spec.has_one.iter().chain(spec.has_many).chain(spec.many_many).chain(spec.belongs_many_many).copied().collect();
        }
        Box::new(loader)
    };
    let s = importer.settings_mut();
    s.check_permissions = true;
    s.access = Some(record_access(lam));
    s.is_dev = lam.st.env_type == "dev";
    Some(importer)
}

/// FileField's Upload_Validator: File.allowed_extensions (no empty extension) and the PHP ini maximum
fn csv_file_field() -> FileField {
    let mut validator = assets::upload_validator::UploadValidator::default();
    let extensions: Vec<&str> = assets::file::ALLOWED_EXTENSIONS.iter().copied().filter(|e| !e.is_empty()).collect();
    validator.set_allowed_extensions(&extensions);
    let max = validator.get_allowed_max_file_size(None);
    FileField::new("_CsvFile", Some(PhpValue::Bool(false)), validator.allowed_extensions.clone(), max)
}

/// ModelAdmin::ImportForm() (SecurityAdmin::ImportForm(): no EmptyBeforeImport, the help text of the model);
/// None for `false`
pub fn import_form(lam: &LeftAndMain, r: &Renderer) -> Option<Rc<FwForm>> {
    let data_class = model_class(lam)?;
    let tab = lam.model_tab.borrow().clone()?;
    if !show_import_form(lam) {
        return None;
    }
    let importer = model_importer(lam)?;
    let e = r.engine;
    let short = data_class.rsplit('\\').next().unwrap_or(data_class);
    let model_name = match new_record(data_class) {
        Some(rec) => rec.singular_name(e),
        None => e.translate(&format!("{data_class}.SINGULARNAME"), &framework::forms::form_field::name_to_label(short)),
    };
    let fields = FieldList::new(vec![rc(HiddenField::new("ClassName", Some(PhpValue::Bool(false)), PhpValue::str(data_class))), rc(csv_file_field())]);

    // get HTML specification for each import (column names etc.)
    let spec = importer.get_import_spec(&e.i18n);
    let rows = |list: &[(String, String)]| -> Value {
        Value::List(Rc::new(list.iter().map(|(n, d)| ArrayData::new([("Name", Value::text(n.as_str())), ("Description", Value::text(d.as_str()))]).value()).collect()))
    };
    let scope = ArrayData::new([
        ("ClassName", Value::text(sanitise_class_name(data_class))),
        ("ModelName", Value::text(framework::view::dbfield::raw2xml(&model_name))),
        ("Fields", rows(&spec.fields)),
        ("Relations", rows(&spec.relations)),
    ]);
    let spec_html = match e.find_template_typed(&lam.get_templates_with_suffix("_ImportSpec"), None) {
        Some(t) => r.render_template(&t, scope.value(), HashMap::new()),
        None => String::new(),
    };
    fields.push(rc(LiteralField::new(&format!("SpecFor{model_name}"), &spec_html)));
    fields.push(rc(CheckboxField::new(
        "EmptyBeforeImport",
        Some(PhpValue::Str(e.translate("SilverStripe\\Admin\\ModelAdmin.EMPTYBEFOREIMPORT", "Replace data"))),
        PhpValue::Bool(false),
    )));
    let mut action = FormAction::new("import", &e.translate("SilverStripe\\Admin\\ModelAdmin.IMPORT", "Import from CSV"));
    action.icon = Some("upload".into());
    action.form_field.add_extra_class("btn btn-outline-secondary");
    let form = FwForm::new(&[], "ImportForm", Some(fields), Some(FieldList::new(vec![rc(action)])), None, Some(SecurityToken { name: "SecurityID".into(), value: lam.st.security_id.clone() }));
    form.set_controller_link(Some(&lam.link("")));
    // Form::__construct(): restoreFormState()
    if let Some(result) = lam.import_form_session_result.borrow().as_ref().and_then(|v| ValidationResult::parse(&v.to_php_string())) {
        form.load_messages_from(&result);
    }
    form.set_form_action(&join_links(&[&link_for_model_tab(lam, &tab), "ImportForm"]));

    // SecurityAdmin::ImportForm()
    if lam.class.is_a(crate::security_admin::SECURITY_ADMIN) {
        form.fields().remove_by_name("EmptyBeforeImport", false);
        let extra_info = match data_class {
            "SilverStripe\\Security\\Member" => e.translate(
                "SilverStripe\\Admin\\SecurityAdmin.ImportFormHelpMember",
                "<p>Groups can be assigned by the <em>Groups</em> column. Groups are identified by their <em>Code</em> property, multiple groups can be separated by comma. Existing group memberships are not cleared.</p>",
            ),
            "SilverStripe\\Security\\Group" => e.translate(
                "SilverStripe\\Admin\\SecurityAdmin.ImportFormHelpGroup",
                "<ul><li>Existing groups are matched by their unique <em>Code</em> value, and updated with any new values from the imported file</li><li>Group hierarchies can be created by using a <em>ParentCode</em> column.</li><li>Permission codes can be assigned by the <em>PermissionCode</em> column. Existing permission codes are not cleared.</li></ul>",
            ),
            _ => String::new(),
        };
        if !extra_info.is_empty() {
            form.fields().insert_before("_CsvFile", rc(LiteralField::new("ExtraInfo", &extra_info)), false);
        }
    }
    Some(form)
}

/// The ImportForm's httpSubmission() (`$ModelClass/ImportForm`), then its action: import()
fn import_form_submit(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut Session) -> Option<Response> {
    if !action.eq_ignore_ascii_case("ImportForm") || params.len() > 2 {
        return None;
    }
    // ImportForm() returns false: the empty response of a non-handler action result
    let Some(form) = import_form(lam, r) else { return Some(html_response(200, String::new())) };
    let handler = FormRequestHandler::new(form.clone());
    let sub = match handler.http_submission(&lam.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(res) if res.status >= 400 => return Some(error_response(lam, r, res.status, &res.body)),
        Err(res) => return Some(res),
    };
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) || !func.eq_ignore_ascii_case("import") {
        return Some(error_response(lam, r, 404, "Could not find a suitable form-action callback function"));
    }
    Some(import(lam, r, &form, &sub.vars, session))
}

/// A temporary upload file name like PHP's (`<upload_tmp_dir>/php<random>`)
fn upload_tmp_name() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let chars: Vec<char> = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars().collect();
    let mut n = nanos;
    let mut name = String::new();
    for _ in 0..6 {
        name.push(chars[(n % chars.len() as u128) as usize]);
        n /= chars.len() as u128;
    }
    std::env::temp_dir().join(format!("php{name}")).to_string_lossy().to_string()
}

/// ModelAdmin::import(): the loader's result as the form's session message, then redirectBack(); what the loader
/// printed is the body
fn import(lam: &Rc<LeftAndMain>, r: &Renderer, form: &Rc<FwForm>, data: &PhpValue, session: &mut Session) -> Response {
    let back = || framework::forms::form_request_handler::redirect_back(&lam.st.http);
    if !show_import_form(lam) {
        return back();
    }
    let Some(mut loader) = model_importer(lam) else { return exception_response(&lam.st) };
    let e = r.engine;
    // File wasn't properly uploaded, show a reminder to the user
    let file = lam.st.http.uploaded_file("_CsvFile").filter(|f| f.error == 0);
    let Some(file) = file.filter(|f| !f.data.is_empty()) else {
        form.session_message(session, &e.translate("SilverStripe\\Admin\\ModelAdmin.NOCSVFILE", "Please browse for a CSV file to import"), TYPE_ERROR, CAST_TEXT);
        return back();
    };
    if data.get("EmptyBeforeImport").is_some_and(|v| v.truthy()) {
        loader.settings_mut().delete_existing_records = true;
    }
    let (results, output) = match loader.load(&lam.st.store, &e.i18n, &upload_tmp_name(), &file.data) {
        Ok(v) => v,
        Err(LoaderError::Http(_, message)) => {
            form.session_message(session, &message, TYPE_ERROR, CAST_TEXT);
            return back();
        }
        Err(LoaderError::Exception(_)) => return exception_response(&lam.st),
    };
    let t = &e.i18n;
    let mut message = String::new();
    if results.created_count() > 0 {
        message.push_str(&t.t("SilverStripe\\Admin\\ModelAdmin.IMPORTEDRECORDS", "Imported {count} records.", &[("count", results.created_count().to_string())]));
    }
    if results.updated_count() > 0 {
        message.push_str(&t.t("SilverStripe\\Admin\\ModelAdmin.UPDATEDRECORDS", "Updated {count} records.", &[("count", results.updated_count().to_string())]));
    }
    if results.deleted_count() > 0 {
        message.push_str(&t.t("SilverStripe\\Admin\\ModelAdmin.DELETEDRECORDS", "Deleted {count} records.", &[("count", results.deleted_count().to_string())]));
    }
    if results.created_count() == 0 && results.updated_count() == 0 {
        message.push_str(&t.t("SilverStripe\\Admin\\ModelAdmin.NOIMPORT", "Nothing to import", &[]));
    }
    form.session_message(session, &message, "good", CAST_TEXT);
    let mut res = back();
    res.body = output;
    res
}
