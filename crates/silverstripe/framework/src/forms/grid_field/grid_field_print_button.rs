//! GridFieldPrintButton (framework/src/Forms/GridField/GridFieldPrintButton.php) – the "Print"
//! button and the printable view (handlePrint()).

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::control::Response;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::{now, strip_tags};
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent, GridRecord, UrlContext, GRID_FIELD};
use super::grid_field_data_columns::{self, GridFieldDataColumns};
use super::grid_field_form_action::GridFieldFormAction;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldPrintButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldPrintButton";

/// `GridFieldPrintButton`: the "Print" button and the printable view.
pub struct GridFieldPrintButton {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
    /// setPrintColumns()
    pub print_columns: Vec<(String, String)>,
}

impl GridFieldPrintButton {
    /// `GridFieldPrintButton::__construct($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldPrintButton {
        GridFieldPrintButton { target_fragment: target_fragment.to_string(), print_columns: vec![] }
    }
}

impl GridFieldComponent for GridFieldPrintButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let title = r.engine.translate("SilverStripe\\Forms\\GridField\\GridField.Print", "Print");
        let mut button = GridFieldFormAction::new("print", &title, "print", PhpValue::Null).add_extra_class("grid-print-button btn btn-secondary");
        button.form_id = Some(gf.form_id.clone());
        button.icon = Some("print".into());
        Some(vec![(self.target_fragment.clone(), button.field(gf, r))])
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["print".into()]
    }

    fn handle_url(&self, gf: &GridField, action: &str, ctx: &UrlContext, r: &Renderer) -> Option<Response> {
        if action != "print" {
            return None;
        }
        Some(handle_print(gf, &self.print_columns, ctx, r))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The GridFieldDataColumns of the config
pub(crate) fn data_columns(gf: &GridField) -> Option<Rc<dyn GridFieldComponent>> {
    gf.components().into_iter().find(|c| c.class() == grid_field_data_columns::CLASS)
}

/// getTitle(): the controller title and the field title
fn title(gf: &GridField, ctx: &UrlContext) -> String {
    let mut title = ctx.controller_title.clone();
    let field_title = gf.title.clone().unwrap_or_default();
    if !field_title.is_empty() {
        if !title.is_empty() {
            title.push_str(" - ");
        }
        title.push_str(&field_title);
    }
    title
}

/// getPrintColumnsForGridField(): setPrintColumns(), else the GridFieldDataColumns display fields, else
/// the summary fields of the model
pub fn print_columns_for_grid_field(gf: &GridField, print_columns: &[(String, String)]) -> Vec<(String, String)> {
    let dc = data_columns(gf);
    match dc.as_ref().and_then(|c| c.as_any().downcast_ref::<GridFieldDataColumns>()) {
        _ if !print_columns.is_empty() => print_columns.to_vec(),
        Some(d) => d.display_fields(gf),
        None => gf.model.summary_fields.clone(),
    }
}

/// handlePrint(): generatePrintData() rendered with GridField_print (Requirements cleared, the
/// admin GridFieldPrintButtonExtension adds GridField_print.css)
fn handle_print(gf: &GridField, print_columns: &[(String, String)], ctx: &UrlContext, r: &Renderer) -> Response {
    let dc = data_columns(gf);
    let columns = print_columns_for_grid_field(gf, print_columns);
    let dcols = dc.as_ref().and_then(|c| c.as_any().downcast_ref::<GridFieldDataColumns>());
    let orig = dcols.map(|d| d.do_escape_fields.replace(false));
    let rows: Vec<Vec<Value>> = gf
        .unpaginated_list(r)
        .items(r)
        .iter()
        .filter(|item| item.can_view())
        .map(|item: &Rc<dyn GridRecord>| {
            columns
                .iter()
                .map(|(field, _)| match &dc {
                    Some(c) => Value::text(strip_tags(&c.column_content(gf, item, field, r).unwrap_or_default())),
                    None => match item.field(field) {
                        Value::Html(h) => Value::text(h),
                        v => v,
                    },
                })
                .collect()
        })
        .collect();
    if let (Some(d), Some(o)) = (dcols, orig) {
        d.do_escape_fields.set(o);
    }
    print_response(gf, &columns, rows, ctx, r)
}

/// The printable view of generatePrintData()'s rows (the `CellString` values of each row)
pub fn print_response(gf: &GridField, columns: &[(String, String)], rows: Vec<Vec<Value>>, ctx: &UrlContext, r: &Renderer) -> Response {
    let header: Vec<Value> = columns.iter().map(|(_, label)| ArrayData::new([("CellString", Value::text(label.as_str()))]).value()).collect();
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|cells| {
            let cells: Vec<Value> = cells.into_iter().map(|v| ArrayData::new([("CellString", v)]).value()).collect();
            ArrayData::new([("ItemRow", Value::List(Rc::new(cells)))]).value()
        })
        .collect();
    let data = ArrayData::new([
        ("Title", Value::text(title(gf, ctx))),
        ("Header", Value::List(Rc::new(header))),
        ("ItemRows", Value::List(Rc::new(rows))),
        ("Datetime", Value::Datetime(now())),
        ("Member", ArrayData::new([("Name", Value::text(ctx.member_name.as_str()))]).value()),
    ]);
    let mut body = render_with(r, &[&format!("{GRID_FIELD}_print")], data.value(), HashMap::new());
    let css = format!(
        "<link rel=\"stylesheet\" type=\"text/css\" href=\"{}\">\n",
        r.engine.module_resource_url("silverstripe/admin:client/dist/styles/GridField_print.css")
    );
    if let Some(i) = body.to_ascii_lowercase().find("</head>") {
        body.insert_str(i, &css);
    }
    Response {
        status: 200,
        headers: vec![("content-type", "text/html; charset=utf-8".into()), ("cache-control", "no-cache, no-store, must-revalidate".into())],
        body,
    }
}
