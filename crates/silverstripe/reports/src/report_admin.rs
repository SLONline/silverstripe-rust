//! `SilverStripe\Reports\ReportAdmin` (reports/code/ReportAdmin.php) – the Reports section.

use std::rc::Rc;

use admin::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
use admin::admin_root_controller::{error_response, negotiate};
use framework::array_data::ArrayData;
use framework::control::Response;
use framework::forms::grid_field::grid_field::UrlContext;
use admin::left_and_main::{LeftAndMain, LEFT_AND_MAIN};
use framework::control::join_links;
use framework::forms::grid_field::grid_field::{ArrayRecord, GridField, GridFieldComponent, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::{
    grid_field_button_row::GridFieldButtonRow, grid_field_filter_header::GridFieldFilterHeader, grid_field_page_count::GridFieldPageCount,
    grid_field_paginator::GridFieldPaginator, grid_field_sortable_header::GridFieldSortableHeader,
};
use framework::forms::{FieldKind, Form, FormField};
use framework::control::parse_query;
use framework::view::render::Renderer;
use framework::view::requirements::Requirements;
use framework::view::value::{raw2xml, Value};
use framework::view::Engine;

use crate::report;

/// The PHP class name of ReportAdmin.
pub const REPORT_ADMIN: &str = "SilverStripe\\Reports\\ReportAdmin";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: REPORT_ADMIN,
    parent: LEFT_AND_MAIN,
    url_segment: Some("reports"),
    menu_title: Some("Reports"),
    menu_icon_class: Some("font-icon-chart-line"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_ReportAdmin"]),
    model_class: Some("SilverStripe\\Reports\\Report"),
    init: Some(init),
    edit_form: Some(edit_form),
    lookup: Some(lookup),
    action: Some(handle_action),
    show_handler: true,
    ..AdminClass::BASE
};

/// ReportAdmin::init()
fn init(_req: &AdminRequest, _engine: &Engine, r: &mut Requirements) {
    r.javascript("silverstripe/reports: client/dist/js/ReportAdmin.js");
}

/// The report of a `show/$ReportClass` request
fn report_object(lam: &LeftAndMain) -> Option<&'static report::ReportClass> {
    if !lam.action.borrow().eq_ignore_ascii_case("show") {
        return None;
    }
    let class = lam.param("ID")?.replace('-', "\\");
    report::get_reports().into_iter().find(|r| r.class == class)
}

/// ReportAdmin::handleAction() for `show/$ReportClass/$Action`: checks the report, then the
/// LeftAndMain action (the form, or a GridField URL handler of its EditForm)
fn handle_action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    use admin::admin_root_controller::{grid_field_index, html_response, is_grid_field_index};
    // EditForm/field/$FieldName of the reports list: the "Reports" GridField's index() (another field: the
    // empty result of FormRequestHandler::handleField())
    if action.eq_ignore_ascii_case("EditForm") {
        let ["field", name, idx @ ..] = params.get(1..).unwrap_or(&[]) else { return None };
        if !is_grid_field_index(idx) {
            return None;
        }
        if *name != "Reports" {
            return idx.is_empty().then(|| html_response(200, String::new()));
        }
        let form = edit_form(lam, r);
        let holder = form.fields.iter().find(|f| f.name == "Reports").map(|f| f.content.clone()).unwrap_or_default();
        return Some(grid_field_index(lam, r, || holder, || lam.edit_form_html(r)));
    }
    if !action.eq_ignore_ascii_case("show") {
        return None;
    }
    let class = params.get(1).copied().filter(|c| !c.is_empty())?;
    let report_class = class.replace('-', "\\");
    let Some(report) = report::get_reports().into_iter().find(|rep| rep.class == report_class) else {
        return Some(error_response(lam, r, 404, ""));
    };
    if !report.can_view(&lam.st) {
        // Security::permissionFailure(): an ajax request gets the 403 as an HTML response
        let mut res = error_response(lam, r, 403, "");
        if lam.st.is_ajax() {
            for h in res.headers.iter_mut().filter(|h| h.0 == "content-type") {
                h.1 = "text/html; charset=utf-8".into();
            }
        }
        return Some(res);
    }
    *lam.link_base.borrow_mut() = Some(report.link());
    let sub: Vec<&str> = params[2..].iter().copied().filter(|p| !p.is_empty()).collect();
    Some(match sub.as_slice() {
        [] => negotiate(lam, r),
        [form, "field", name, idx @ ..] if form.eq_ignore_ascii_case("EditForm") && is_grid_field_index(idx) => {
            // Form::handleField() builds the form first (getCMSFields() adds the report's requirements)
            let form = edit_form(lam, r);
            let action = join_links(&[&lam.link(""), "EditForm"]);
            match report.grid_field(lam, &action, name, r) {
                Some(gf) => grid_field_index(lam, r, || gf.field_holder(r), || framework::view::value::ViewData::for_template(&framework::forms::FormRef(Rc::new(form)), r)),
                None if idx.is_empty() => html_response(200, String::new()),
                None => error_response(lam, r, 404, ""),
            }
        }
        [form, "field", name, url_action, ..] if form.eq_ignore_ascii_case("EditForm") => {
            let action = join_links(&[&lam.link(""), "EditForm"]);
            let Some(gf) = report.grid_field(lam, &action, name, r) else { return Some(error_response(lam, r, 404, "")) };
            let ctx = UrlContext {
                controller_title: lam.title(r.engine),
                member_name: lam.st.member.as_deref().map(|m| m.name()).unwrap_or_default(),
                ..Default::default()
            };
            match gf.handle_url(url_action, &ctx, r) {
                Some(res) => res,
                None => error_response(lam, r, 404, ""),
            }
        }
        [form, ..] if form.eq_ignore_ascii_case("EditForm") => error_response(lam, r, 405, ""),
        _ => error_response(lam, r, 404, ""),
    })
}

fn lookup(lam: &Rc<LeftAndMain>, name: &str, _args: &[Value], r: &Renderer) -> Option<Value> {
    match name {
        // Breadcrumbs(): the section, then the report
        "breadcrumbs" => {
            let mut items = vec![ArrayData::new([
                ("Title", Value::text(admin::left_and_main::menu_title(lam.class, r.engine, true))),
                ("Link", Value::text(lam.class.link(""))),
            ])
            .value()];
            if let Some(report) = report_object(lam) {
                let q = lam.st.get_var("q").unwrap_or_default();
                let query = if q.is_empty() { String::new() } else { format!("?q={}", framework::control::urlencode(&q)) };
                items.push(ArrayData::new([("Title", Value::text((report.title)(r))), ("Link", Value::text(format!("{}{query}", lam.link(""))))]).value());
            }
            Some(Value::List(Rc::new(items)))
        }
        _ => None,
    }
}

/// Reports(): the viewable reports sorted by title
fn reports(st: &AdminRequest, r: &Renderer) -> Vec<(String, &'static report::ReportClass)> {
    let mut list: Vec<(String, &'static report::ReportClass)> =
        report::get_reports().into_iter().filter(|rep| rep.can_view(st)).map(|rep| ((rep.title)(r), rep)).collect();
    list.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    list
}

/// ReportAdmin::getEditForm(): the report's getCMSFields(), or the list of all reports
fn edit_form(lam: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    let e = r.engine;
    let st = &lam.st;
    if let Some(report) = report_object(lam) {
        let action = join_links(&[&lam.link(""), "EditForm"]);
        let mut fields = report.cms_fields(lam, &action, r);
        fields.push(FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&st.security_id), "Form_EditForm"));
        let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_EditForm", &action, fields, vec![]);
        form.add_extra_class(&format!("panel panel--padded panel--scrollable cms-edit-form cms-panel-padded{}", lam.base_css_classes()));
        form.controller = Some(lam.value());
        return form;
    }
    let action = join_links(&[&lam.class.link(""), "EditForm"]);
    let title_label = e.translate(&format!("{REPORT_ADMIN}.ReportTitle"), "Title");
    let description_label = e.translate(&format!("{REPORT_ADMIN}.ReportDescription"), "Description");

    let list: Vec<Rc<dyn GridRecord>> = reports(st, r)
        .into_iter()
        .map(|(title, rep)| {
            let fields = vec![
                ("title".to_string(), Value::text(title.as_str())),
                ("Title".to_string(), Value::text(title)),
                ("description".to_string(), Value::text((rep.description)(st, r))),
                ("Link".to_string(), Value::text(rep.link())),
                ("CountForOverview".to_string(), Value::text(rep.count_for_overview(st))),
            ];
            // a Report is ModelData: no ID, no ClassName
            let mut rec = ArrayRecord::new(0, "", fields);
            rec.fields.push(("Description".to_string(), rec.fields[2].1.clone()));
            Rc::new(rec) as Rc<dyn GridRecord>
        })
        .collect();

    let mut columns = GridFieldDataColumns::default();
    columns.display_fields = vec![("title".into(), title_label), ("description".into(), description_label)];
    // '<a href=\"$Link\" class=\"grid-field__link-block\">$value ($CountForOverview)</a>'
    let title_format: Formatter = Rc::new(|value, rec, r| {
        format!(
            "<a href=\"{}\" class=\"grid-field__link-block\">{value} ({})</a>",
            raw2xml(&rec.field("Link").raw(r)),
            raw2xml(&rec.field("CountForOverview").raw(r))
        )
    });
    columns.field_formatting = vec![("title".into(), title_format)];
    let components: Vec<Rc<dyn GridFieldComponent>> = vec![
        Rc::new(GridFieldButtonRow::new("before")),
        Rc::new(GridFieldFilterHeader::default()),
        Rc::new(GridFieldSortableHeader::default()),
        Rc::new(columns),
        Rc::new(GridFieldPageCount::new("before")),
        Rc::new(GridFieldPaginator::new(None)),
    ];
    // ArrayList: every column sorts; BasicSearchContext of Title / Description (partial match)
    let model = GridModel {
        class: report::REPORT.into(),
        plural_name: "Report".into(),
        summary_fields: vec![],
        searchable_fields: vec!["Title".into(), "Description".into()],
        sortable: vec!["title".into(), "description".into(), "Title".into(), "Description".into()],
        filterable: vec!["Title".into(), "Description".into()],
        general_search_field: "q".into(),
        require_sudo_mode: false,
        search_fields: vec![],
    };
    let mut gf = GridField::new("Reports", "Form_EditForm", &action, model, list, components);
    gf.title = None;
    gf.request_vars = parse_query(st.req.query.as_deref().unwrap_or(""));
    gf.sudo_mode_active = st.sudo_mode_active;
    gf.extra_classes.borrow_mut().push("all-reports-gridfield".into());
    let gf = Rc::new(gf);
    let html = gf.field_holder(r);
    lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));

    let fields = vec![
        FormField::literal("Reports", &html),
        FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&st.security_id), "Form_EditForm"),
    ];
    let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_EditForm", &action, fields, vec![]);
    form.add_extra_class(&format!("panel panel--padded panel--scrollable cms-edit-form cms-panel-padded{}", lam.base_css_classes()));
    form.controller = Some(lam.value());
    form
}

/// ReportAdmin::providePermissions()
pub fn provide_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    vec![admin::left_and_main::section_permission(e, &CLASS, "CMS_ACCESS_ReportAdmin", None, 0)]
}
