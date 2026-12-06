//! `SilverStripe\Reports\Report` (reports/code/Report.php) – the base of the CMS reports: title, description, count and
//! link of each report class. Report classes register themselves (ClassInfo::subclassesFor()).

use std::rc::Rc;
use std::sync::RwLock;

use admin::admin_controller::AdminRequest;
use admin::left_and_main::LeftAndMain;
use framework::control::parse_query;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::{
    grid_field_button_row::GridFieldButtonRow, grid_field_export_button::GridFieldExportButton, grid_field_paginator::GridFieldPaginator,
    grid_field_print_button::GridFieldPrintButton, grid_field_sortable_header::GridFieldSortableHeader,
};
use framework::forms::FormField;
use framework::view::render::Renderer;
use framework::view::value::raw2xml;

/// The PHP class name of Report.
pub const REPORT: &str = "SilverStripe\\Reports\\Report";

/// Report.limit_count_in_overview
pub const LIMIT_COUNT_IN_OVERVIEW: i64 = 10000;

/// A concrete Report subclass
pub struct ReportClass {
    /// The PHP class name of the report.
    pub class: &'static str,
    /// title()
    pub title: fn(&Renderer) -> String,
    /// description()
    pub description: fn(&AdminRequest, &Renderer) -> String,
    /// getCount() (sourceRecords()->count())
    pub count: fn(&AdminRequest) -> i64,
    /// canView(): None for Report::canView()
    pub can_view: Option<fn(&AdminRequest) -> bool>,
    /// columns()
    pub columns: fn(&AdminRequest, &Renderer) -> Vec<ReportColumn>,
    /// sourceRecords($params, null, null)
    pub source_records: fn(&AdminRequest, &[(String, String)], &Renderer) -> Vec<Rc<dyn GridRecord>>,
    /// SS_List::canSortBy() of the source list
    pub sortable: &'static [&'static str],
    /// parameterFields() (already named `filters[...]`)
    pub parameter_fields: Option<fn(&AdminRequest, &[(String, String)], &Renderer) -> Vec<FormField>>,
    /// a getReportField() override changing the config / model class
    pub update_report_field: Option<fn(&mut Vec<Rc<dyn GridFieldComponent>>, &mut GridModel, &AdminRequest, &Renderer)>,
    /// a getCMSFields() override (form action given)
    pub cms_fields_override: Option<fn(&'static ReportClass, &Rc<LeftAndMain>, &str, &Renderer) -> Vec<FormField>>,
    /// the report GridFields by name, when not only `Report` (form action, name)
    pub grid_field_named: Option<fn(&Rc<LeftAndMain>, &str, &str, &Renderer) -> Option<Rc<GridField>>>,
    /// group(): None when the class has no such method
    pub group: Option<fn(&Renderer) -> String>,
    /// sort() (the `$sort` property, 0)
    pub sort: i64,
    /// dataClass() (the `$dataClass` property)
    pub data_class: &'static str,
}

/// A columns() entry
pub struct ReportColumn {
    /// The field (or method) the column shows.
    pub source: String,
    /// The column title.
    pub title: String,
    /// The `formatting` callback of the column.
    pub formatting: Option<Formatter>,
    /// The `casting` of the column (a DBField spec).
    pub casting: Option<String>,
    /// `'link' => true`: a link to the record's CMSEditLink (CMSPreviewable records)
    pub link: bool,
}

impl ReportColumn {
    /// A column of `source` titled `title`.
    pub fn new(source: &str, title: &str) -> ReportColumn {
        ReportColumn { source: source.into(), title: title.into(), formatting: None, casting: None, link: false }
    }

    /// `'link' => true`.
    pub fn link(mut self) -> ReportColumn {
        self.link = true;
        self
    }

    /// `'casting' => $casting`.
    pub fn casting(mut self, casting: &str) -> ReportColumn {
        self.casting = Some(casting.into());
        self
    }

    /// `'formatting' => $callback`.
    pub fn formatting(mut self, f: Formatter) -> ReportColumn {
        self.formatting = Some(f);
        self
    }
}

fn no_title(_r: &Renderer) -> String {
    String::new()
}

fn no_count(_st: &AdminRequest) -> i64 {
    0
}

fn no_columns(_st: &AdminRequest, _r: &Renderer) -> Vec<ReportColumn> {
    vec![]
}

fn no_records(_st: &AdminRequest, _params: &[(String, String)], _r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    vec![]
}

impl ReportClass {
    /// the Report defaults
    pub const BASE: ReportClass = ReportClass {
        class: REPORT,
        title: no_title,
        description: no_description,
        count: no_count,
        can_view: None,
        columns: no_columns,
        source_records: no_records,
        sortable: &[],
        parameter_fields: None,
        update_report_field: None,
        cms_fields_override: None,
        grid_field_named: None,
        group: None,
        sort: 0,
        data_class: "SilverStripe\\CMS\\Model\\SiteTree",
    };

    /// Report::canView(): CMS_ACCESS_LeftAndMain or CMS_ACCESS_ReportAdmin
    pub fn can_view(&self, st: &AdminRequest) -> bool {
        match self.can_view {
            Some(f) => f(st),
            None => st.member.as_deref().is_some_and(|m| m.has_permission(&["CMS_ACCESS_LeftAndMain", "CMS_ACCESS_ReportAdmin"])),
        }
    }

    /// getCountForOverview()
    pub fn count_for_overview(&self, st: &AdminRequest) -> String {
        let count = (self.count)(st).min(LIMIT_COUNT_IN_OVERVIEW);
        if count == LIMIT_COUNT_IN_OVERVIEW {
            format!("{count}+")
        } else {
            count.to_string()
        }
    }

    /// getTitle(), TreeTitle(): title()
    pub fn get_title(&self, r: &Renderer) -> String {
        (self.title)(r)
    }

    /// records($params): sourceRecords($params, null, null)
    pub fn records(&self, st: &AdminRequest, params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        (self.source_records)(st, params, r)
    }

    /// getCMSActions(): empty (no updateCMSActions extension)
    pub fn cms_actions(&self) -> Vec<FormField> {
        vec![]
    }

    /// getBreadcrumbs()
    pub fn breadcrumbs(&self) -> Vec<(String, String)> {
        vec![]
    }

    /// getLink()
    pub fn link(&self) -> String {
        format!("admin/reports/show/{}", self.class.replace('\\', "-"))
    }

    /// getSourceParams(): the `filters[...]` request vars
    pub fn source_params(&self, st: &AdminRequest) -> Vec<(String, String)> {
        parse_query(st.req.query.as_deref().unwrap_or(""))
            .into_iter()
            .filter_map(|(k, v)| k.strip_prefix("filters[").and_then(|k| k.strip_suffix(']')).map(|k| (k.to_string(), v)))
            .collect()
    }

    /// A report GridField of the EditForm by name (GridField URL handlers)
    pub fn grid_field(&self, lam: &Rc<LeftAndMain>, form_action: &str, name: &str, r: &Renderer) -> Option<Rc<GridField>> {
        match self.grid_field_named {
            Some(f) => f(lam, form_action, name, r),
            None if name == "Report" => Some(self.report_field(lam, form_action, r)),
            None => None,
        }
    }

    /// getCMSFields(): the description, the parameter fields with a Filter button, the report field
    pub fn cms_fields(&'static self, lam: &Rc<LeftAndMain>, form_action: &str, r: &Renderer) -> Vec<FormField> {
        if let Some(f) = self.cms_fields_override {
            return f(self, lam, form_action, r);
        }
        self.base_cms_fields(lam, form_action, r)
    }

    /// Report::getCMSFields()
    pub fn base_cms_fields(&self, lam: &Rc<LeftAndMain>, form_action: &str, r: &Renderer) -> Vec<FormField> {
        let st = &lam.st;
        let mut fields = vec![];
        let description = (self.description)(st, r);
        if !description.is_empty() {
            fields.push(FormField::literal("ReportDescription", &format!("<p>{description}</p>")));
        }
        if let Some(pf) = self.parameter_fields {
            let params = self.source_params(st);
            let pfields = pf(st, &params, r);
            if !pfields.is_empty() {
                fields.extend(pfields);
                let title = r.engine.translate("SilverStripe\\Forms\\GridField\\GridField.Filter", "Filter");
                // FormAction::create('updatereport')->addExtraClass('btn-primary mb-4'): FormAction_input
                fields.push(FormField::literal(
                    "action_updatereport",
                    &format!(
                        "<input type=\"submit\" name=\"action_updatereport\" value=\"{}\" id=\"Form_EditForm_action_updatereport\" class=\"btn action btn-primary mb-4\"/>",
                        raw2xml(&title)
                    ),
                ));
            }
        }
        let gf = self.report_field(lam, form_action, r);
        let html = gf.field_holder(r);
        lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));
        fields.push(FormField::literal("Report", &html));
        fields
    }

    /// getReportField()
    pub fn report_field(&self, lam: &Rc<LeftAndMain>, form_action: &str, r: &Renderer) -> Rc<GridField> {
        let st = &lam.st;
        let params = self.source_params(st);
        let items = (self.source_records)(st, &params, r);
        let mut columns = GridFieldDataColumns::default();
        let mut display_fields = vec![];
        for col in (self.columns)(st, r) {
            if let Some(f) = col.formatting {
                columns.field_formatting.push((col.source.clone(), f));
            }
            if let Some(c) = col.casting {
                columns.field_casting.push((col.source.clone(), c));
            }
            if col.link {
                let f: Formatter = Rc::new(|value, item, r| {
                    let link = item.field("CMSEditLink");
                    if matches!(link, framework::view::value::Value::Null) {
                        return value.to_string();
                    }
                    format!(
                        "<a class=\"grid-field__link-block\" href=\"{}\" title=\"{}\">{}</a>",
                        raw2xml(&link.raw(r)),
                        raw2xml(value),
                        raw2xml(value)
                    )
                });
                columns.field_formatting.retain(|(s, _)| *s != col.source);
                columns.field_formatting.push((col.source.clone(), f));
            }
            display_fields.push((col.source, col.title));
        }
        columns.display_fields = display_fields;
        let mut components: Vec<Rc<dyn GridFieldComponent>> = vec![
            Rc::new(GridFieldButtonRow::new("before")),
            Rc::new(GridFieldPrintButton::new("buttons-before-left")),
            Rc::new(GridFieldExportButton::new("buttons-before-left")),
            Rc::new(GridFieldSortableHeader::default()),
            Rc::new(columns),
            Rc::new(GridFieldPaginator::new(None)),
        ];
        let mut model = GridModel { class: self.class.into(), sortable: self.sortable.iter().map(|s| s.to_string()).collect(), ..GridModel::default() };
        if let Some(f) = self.update_report_field {
            f(&mut components, &mut model, st, r);
        }
        let mut gf = GridField::new("Report", "Form_EditForm", form_action, model, items, components);
        // GridField::create('Report', null): FormField::name_to_label()
        gf.title = Some("Report".into());
        gf.request_vars = parse_query(st.req.query.as_deref().unwrap_or(""));
        gf.sudo_mode_active = st.sudo_mode_active;
        Rc::new(gf)
    }
}

/// DataObject::getStatusFlagMarkup(): (class, text, title) flags as badges
pub fn status_flag_markup(flags: &[(&str, String, String)], css: &str) -> String {
    flags
        .iter()
        .map(|(class, text, title)| {
            let mut classes = format!("badge status-{class}");
            if !css.is_empty() {
                classes.push(' ');
                classes.push_str(css);
            }
            let title = if title.is_empty() { String::new() } else { format!(" title=\"{}\"", raw2xml(title)) };
            format!("<span class=\"{classes}\"{title}>{}</span>", raw2xml(text))
        })
        .collect()
}

static REPORTS: RwLock<Vec<&'static ReportClass>> = RwLock::new(Vec::new());

/// Register a Report subclass
pub fn register(report: &'static ReportClass) {
    let mut r = REPORTS.write().unwrap();
    if !r.iter().any(|e| e.class == report.class) {
        r.push(report);
    }
}

/// Report::get_reports(): ordered by sort() (uasort() keeps the order of equal ones)
pub fn get_reports() -> Vec<&'static ReportClass> {
    let mut reports = REPORTS.read().unwrap().clone();
    reports.sort_by_key(|r| r.sort);
    reports
}

/// The description() default (`$description` is empty)
pub fn no_description(_st: &AdminRequest, _r: &Renderer) -> String {
    String::new()
}

/// COUNT(*) of a query
pub fn count(st: &AdminRequest, sql: &str, params: &[framework::php_serialize::PhpValue]) -> i64 {
    st.store
        .prepared(sql, params)
        .ok()
        .and_then(|rows| rows.into_iter().next())
        .and_then(|row| row.into_iter().next())
        .and_then(|(_, v)| v.as_int().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(0)
}
