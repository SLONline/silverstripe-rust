//! `SilverStripe\Reports\SideReportWrapper` – a report wrapper for the side reports: the base report's
//! sideReportColumns() when it has them (excluded from Report::get_reports())

use admin::admin_controller::AdminRequest;
use framework::view::render::Renderer;

use crate::report::{ReportClass, ReportColumn};
use crate::report_wrapper::ReportWrapper;

/// The PHP class name of SideReportWrapper.
pub const CLASS: &str = "SilverStripe\\Reports\\SideReportWrapper";

/// `SideReportWrapper`.
pub struct SideReportWrapper {
    /// The ReportWrapper this wrapper extends.
    pub parent: ReportWrapper,
    /// the base report's sideReportColumns(), when it has the method
    pub side_report_columns: Option<fn(&AdminRequest, &Renderer) -> Vec<ReportColumn>>,
}

impl SideReportWrapper {
    /// `new SideReportWrapper($baseReport)`, with the base report's sideReportColumns() if it has the method.
    pub fn new(base_report: &'static ReportClass, side_report_columns: Option<fn(&AdminRequest, &Renderer) -> Vec<ReportColumn>>) -> SideReportWrapper {
        SideReportWrapper { parent: ReportWrapper::new(base_report, CLASS), side_report_columns }
    }

    /// columns()
    pub fn columns(&self, st: &AdminRequest, r: &Renderer) -> Vec<ReportColumn> {
        match self.side_report_columns {
            Some(f) => f(st, r),
            None => self.parent.columns(st, r),
        }
    }
}
