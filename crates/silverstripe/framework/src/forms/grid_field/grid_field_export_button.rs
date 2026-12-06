//! GridFieldExportButton (framework/src/Forms/GridField/GridFieldExportButton.php) – the
//! "Export to CSV" button and the CSV export (handleExport()).

use std::any::Any;

use crate::control::Response;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::{now, strip_tags};
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{GridField, GridFieldComponent, UrlContext};
use super::grid_field_data_columns::GridFieldDataColumns;
use super::grid_field_print_button::data_columns;
use super::grid_field_form_action::GridFieldFormAction;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldExportButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldExportButton";

/// `GridFieldExportButton`: the CSV export button.
pub struct GridFieldExportButton {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
    /// setExportColumns()
    pub export_columns: Vec<(String, String)>,
}

impl GridFieldExportButton {
    /// `GridFieldExportButton::__construct($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldExportButton {
        GridFieldExportButton { target_fragment: target_fragment.to_string(), export_columns: vec![] }
    }
}

impl GridFieldComponent for GridFieldExportButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let title = r.engine.translate("SilverStripe\\Forms\\GridField\\GridField.CSVEXPORT", "Export to CSV");
        let mut button = GridFieldFormAction::new("export", &title, "export", PhpValue::Null).add_extra_class("btn btn-secondary no-ajax action_export");
        button.icon = Some("down-circled".into());
        button.form_id = Some(gf.form_id.clone());
        Some(vec![(self.target_fragment.clone(), button.field(gf, r))])
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["export".into()]
    }

    fn handle_url(&self, gf: &GridField, action: &str, _ctx: &UrlContext, r: &Renderer) -> Option<Response> {
        if action != "export" {
            return None;
        }
        let file_name = format!("export-{}.csv", now().format("%d-%m-%Y-%H-%M"));
        Some(Response {
            status: 200,
            headers: vec![
                ("content-type", format!("text/csv; name=\"{file_name}\";charset=UTF-8")),
                ("content-disposition", format!("attachment; filename=\"{file_name}\"")),
                ("cache-control", "no-cache, no-store, must-revalidate".into()),
            ],
            body: generate_export_file_data(gf, &self.export_columns, r),
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// fputcsv() enclosure rules (league/csv Writer with `,` and `"`)
fn csv_field(v: &str) -> String {
    if v.contains([',', '"', '\n', '\r', '\t', ' ', '\\']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// one CSV line (the SS-2017-007 formatter prefixes `-@=+` values with a tab)
fn csv_line(row: &[String]) -> String {
    let cells: Vec<String> = row
        .iter()
        .map(|v| {
            let v = if v.starts_with(['-', '@', '=', '+']) { format!("\t{v}") } else { v.clone() };
            csv_field(&v)
        })
        .collect();
    format!("{}\r\n", cells.join(","))
}

/// generateExportFileData(): a UTF-8 BOM, the header row, a row per viewable record
pub fn generate_export_file_data(gf: &GridField, export_columns: &[(String, String)], r: &Renderer) -> String {
    let dc = data_columns(gf);
    let dcols = dc.as_ref().and_then(|c| c.as_any().downcast_ref::<GridFieldDataColumns>());
    // getExportColumnsForGridField()
    let columns: Vec<(String, String)> = match dcols {
        _ if !export_columns.is_empty() => export_columns.to_vec(),
        Some(d) => d.display_fields(gf),
        None => gf.model.summary_fields.clone(),
    };
    let handled: Vec<String> = dc.as_ref().map(|c| c.columns_handled(gf)).unwrap_or_default();
    let mut out = String::from("\u{FEFF}");
    out.push_str(&csv_line(&columns.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>()));
    for item in gf.unpaginated_list(r).items(r).iter().filter(|i| i.can_view()) {
        let row: Vec<String> = columns
            .iter()
            .map(|(source, header)| match &dc {
                Some(c) if handled.contains(source) => strip_tags(&c.column_content(gf, item, source, r).unwrap_or_default()),
                _ => {
                    let v = match item.field(source) {
                        Value::Null => item.field(header),
                        v => v,
                    };
                    v.raw(r)
                }
            })
            .collect();
        out.push_str(&csv_line(&row));
    }
    out
}
