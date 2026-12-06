//! `SilverStripe\Reports\SideReportView` – renders a side report as a list (forTemplate())

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::core::convert::raw2xml;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::report::ReportColumn;
use crate::side_report_wrapper::SideReportWrapper;

/// The PHP class name of SideReportView.
pub const CLASS: &str = "SilverStripe\\Reports\\SideReportView";

/// `SideReportView`.
pub struct SideReportView {
    /// The report shown.
    pub report: SideReportWrapper,
    /// setParameters()
    pub parameters: Vec<(String, String)>,
}

impl SideReportView {
    /// `new SideReportView($report)`.
    pub fn new(report: SideReportWrapper) -> SideReportView {
        SideReportView { report, parameters: vec![] }
    }

    /// group()
    pub fn group(&self, r: &Renderer) -> String {
        r.engine.translate("SilverStripe\\Reports\\SideReport.OtherGroupTitle", "Other")
    }

    /// sort()
    pub fn sort(&self) -> i64 {
        0
    }

    /// setParameters()
    pub fn set_parameters(&mut self, parameters: Vec<(String, String)>) {
        self.parameters = parameters;
    }

    /// forTemplate()
    pub fn for_template(&self, st: &AdminRequest, r: &Renderer) -> String {
        // records($params): the base report's sourceRecords()
        let records = self.report.parent.source_records(st, &self.parameters, r);
        let columns = self.report.columns(st, r);
        if records.is_empty() {
            let title = self.report.parent.title(r);
            let text = r.engine.translate("SilverStripe\\Reports\\SideReport.REPEMPTY", "The {title} report is empty.").replace("{title}", &title);
            return format!("<p class=\"message notice\">{text}</p>");
        }
        let mut result = format!("<ul class=\"{CLASS}\">\n");
        for record in &records {
            result.push_str("<li>\n");
            for column in &columns {
                result.push_str(&self.format_value(record, column, r));
            }
            result.push_str("\n</li>\n");
        }
        result.push_str("</ul>\n");
        result
    }

    /// formatValue()
    fn format_value(&self, record: &Rc<dyn GridRecord>, info: &ReportColumn, r: &Renderer) -> String {
        // Cast value: `DBField::create_field($info['casting'], $record->source)` reads the property
        // "source" (null), so a cast column is empty
        let mut val = if info.casting.is_some() { String::new() } else { raw2xml(&record.field(&info.source).raw(r)) };
        // Formatting, a la TableListField
        if let Some(f) = &info.formatting {
            val = f(&val, record, r);
        }
        let css_class = info.title.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
        let class_clause = format!("class=\"{css_class}\"");
        if info.link {
            let link = match record.field("CMSEditLink") {
                Value::Null => String::new(),
                l => l.raw(r),
            };
            format!("<a {class_clause} href=\"{link}\">{val}</a>")
        } else {
            format!("<span {class_clause}>{val}</span>")
        }
    }
}
