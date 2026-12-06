//! `SilverStripe\Reports\SecurityReport\Forms\GridFieldPrintReportButton` (reports/code/SecurityReport/Forms/GridFieldPrintReportButton.php) – the
//! printable view of the security report: the GridField's list (getList(), not the manipulated list), the
//! data field values as they are, every record.

use std::any::Any;

use framework::control::Response;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, UrlContext};
use framework::forms::grid_field::grid_field_print_button::{print_columns_for_grid_field, print_response, GridFieldPrintButton};
use framework::view::render::Renderer;
use framework::view::value::Value;

/// The PHP class name of GridFieldPrintReportButton.
pub const CLASS: &str = "SilverStripe\\Reports\\SecurityReport\\Forms\\GridFieldPrintReportButton";

/// `GridFieldPrintReportButton`: GridFieldPrintButton of a report.
pub struct GridFieldPrintReportButton {
    /// The GridFieldPrintButton this component extends.
    pub parent: GridFieldPrintButton,
}

impl GridFieldPrintReportButton {
    /// `new GridFieldPrintReportButton($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldPrintReportButton {
        GridFieldPrintReportButton { parent: GridFieldPrintButton::new(target_fragment) }
    }

    /// generatePrintData(): the only variation from the parent class is getList() instead of
    /// getManipulatedList()
    fn generate_print_data(&self, gf: &GridField, ctx: &UrlContext, r: &Renderer) -> Response {
        let columns = print_columns_for_grid_field(gf, &self.parent.print_columns);
        let rows: Vec<Vec<Value>> = gf.list.items(r).iter().map(|item| columns.iter().map(|(field, _)| item.field(field)).collect()).collect();
        print_response(gf, &columns, rows, ctx, r)
    }
}

impl GridFieldComponent for GridFieldPrintReportButton {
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
        (action == "print").then(|| self.generate_print_data(gf, ctx, r))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
