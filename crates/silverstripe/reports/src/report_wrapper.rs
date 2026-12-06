//! `SilverStripe\Reports\ReportWrapper` – the base of report wrappers: by default a wrapper behaves like the
//! report it wraps (abstract: excluded from Report::get_reports()). beforeQuery()/afterQuery() are the
//! hooks around the base report's query.

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::GridRecord;
use framework::forms::FormField;
use framework::view::render::Renderer;

use crate::report::{ReportClass, ReportColumn};

/// The PHP class name of ReportWrapper.
pub const CLASS: &str = "SilverStripe\\Reports\\ReportWrapper";

/// `ReportWrapper`: a report that behaves as its base report.
pub struct ReportWrapper {
    /// `$baseReport`
    pub base_report: &'static ReportClass,
    /// the class of the concrete wrapper (static::class)
    pub wrapper_class: &'static str,
}

impl ReportWrapper {
    /// A wrapper of `base_report` whose class is `wrapper_class`.
    pub fn new(base_report: &'static ReportClass, wrapper_class: &'static str) -> ReportWrapper {
        ReportWrapper { base_report, wrapper_class }
    }

    /// dataClass(): the base report's
    pub fn data_class(&self) -> &'static str {
        self.base_report.data_class
    }

    /// ID()
    pub fn id(&self) -> String {
        format!("{}_{}", self.base_report.class, self.wrapper_class)
    }

    // Filtering

    /// parameterFields()
    pub fn parameter_fields(&self, st: &AdminRequest, params: &[(String, String)], r: &Renderer) -> Vec<FormField> {
        self.base_report.parameter_fields.map(|f| f(st, params, r)).unwrap_or_default()
    }

    // Columns

    /// columns()
    pub fn columns(&self, st: &AdminRequest, r: &Renderer) -> Vec<ReportColumn> {
        (self.base_report.columns)(st, r)
    }

    // Querying

    /// beforeQuery()
    pub fn before_query(&self, _params: &[(String, String)]) {}

    /// afterQuery()
    pub fn after_query(&self) {}

    /// sourceRecords()
    pub fn source_records(&self, st: &AdminRequest, params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        self.before_query(params);
        let records = (self.base_report.source_records)(st, params, r);
        self.after_query();
        records
    }

    // Pass-through

    /// title()
    pub fn title(&self, r: &Renderer) -> String {
        (self.base_report.title)(r)
    }

    /// group(): the base report's, else "Group"
    pub fn group(&self, r: &Renderer) -> String {
        self.base_report.group.map(|g| g(r)).unwrap_or_else(|| "Group".into())
    }

    /// sort()
    pub fn sort(&self) -> i64 {
        self.base_report.sort
    }

    /// description()
    pub fn description(&self, st: &AdminRequest, r: &Renderer) -> String {
        (self.base_report.description)(st, r)
    }

    /// canView()
    pub fn can_view(&self, st: &AdminRequest) -> bool {
        self.base_report.can_view(st)
    }
}
