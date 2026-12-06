//! `SilverStripe\Reports\SecurityReport\Forms\GridFieldExportReportButton` (reports/code/SecurityReport/Forms/GridFieldExportReportButton.php)
//! – the export of the security report: every value quoted, no BOM, the unpaginated list.

use std::any::Any;

use framework::control::Response;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, UrlContext};
use framework::forms::grid_field::grid_field_export_button::GridFieldExportButton;
use framework::view::render::Renderer;

/// The PHP class name of GridFieldExportReportButton.
pub const CLASS: &str = "SilverStripe\\Reports\\SecurityReport\\Forms\\GridFieldExportReportButton";

/// `GridFieldExportReportButton`: GridFieldExportButton of a report.
pub struct GridFieldExportReportButton {
    /// The GridFieldExportButton this component extends.
    pub parent: GridFieldExportButton,
}

impl GridFieldExportReportButton {
    /// `new GridFieldExportReportButton($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldExportReportButton {
        GridFieldExportReportButton { parent: GridFieldExportButton::new(target_fragment) }
    }
}

/// generateExportFileData()
fn generate_export_file_data(gf: &GridField, r: &Renderer) -> String {
    // singleton($gridField->getModelClass())->summaryFields()
    let columns = &gf.model.summary_fields;
    let mut out = format!("\"{}\"\n", columns.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\",\""));
    for item in gf.unpaginated_list(r).items(r) {
        let row: Vec<String> = columns
            .iter()
            .map(|(source, _)| {
                let v = item.field(source).raw(r).replace("\r", "\n");
                format!("\"{}\"", v.replace('"', "\\\""))
            })
            .collect();
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

impl GridFieldComponent for GridFieldExportReportButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        self.parent.html_fragments(gf, r)
    }

    fn actions(&self, gf: &GridField) -> Vec<String> {
        self.parent.actions(gf)
    }

    fn handle_url(&self, gf: &GridField, action: &str, ctx: &UrlContext, r: &Renderer) -> Option<Response> {
        let mut res = self.parent.handle_url(gf, action, ctx, r)?;
        res.body = generate_export_file_data(gf, r);
        Some(res)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
