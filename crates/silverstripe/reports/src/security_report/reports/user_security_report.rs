//! `SilverStripe\Reports\SecurityReport\Reports\UserSecurityReport` (reports/code/SecurityReport/Reports/UserSecurityReport.php)

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::grid_field::grid_field::{ArrayRecord, GridFieldComponent, GridModel, GridRecord};
use framework::forms::grid_field::{grid_field_export_button, grid_field_print_button};

use crate::security_report::forms::grid_field_export_report_button::GridFieldExportReportButton;
use crate::security_report::forms::grid_field_print_report_button::GridFieldPrintReportButton;
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::report::{count, ReportClass, ReportColumn};
use crate::security_report::extensions::member_report_extension::MemberReportExtension;

/// The PHP class name of UserSecurityReport.
pub const CLASS_NAME: &str = "SilverStripe\\Reports\\SecurityReport\\Reports\\UserSecurityReport";
const MEMBER: &str = "SilverStripe\\Security\\Member";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass {
    class: CLASS_NAME,
    title,
    description,
    count: get_count,
    can_view: Some(can_view),
    columns,
    source_records,
    // Member::get(): the selected columns sort
    sortable: &["ID", "ClassName", "LastEdited", "Created", "FirstName", "Surname", "Email"],
    parameter_fields: None,
    update_report_field: Some(update_report_field),
    data_class: MEMBER,
    ..ReportClass::BASE
};

/// getReportField(): the model class is the report (summaryFields() = columns()), the report
/// print / export buttons
fn update_report_field(components: &mut Vec<Rc<dyn GridFieldComponent>>, model: &mut GridModel, st: &AdminRequest, r: &Renderer) {
    model.summary_fields = columns(st, r).into_iter().map(|c| (c.source, c.title)).collect();
    components.retain(|c| c.class() != grid_field_print_button::CLASS && c.class() != grid_field_export_button::CLASS);
    components.push(Rc::new(GridFieldPrintReportButton::new("buttons-before-left")));
    components.push(Rc::new(GridFieldExportReportButton::new("buttons-before-left")));
}

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.REPORTTITLE"), "Users, Groups and Permissions")
}

/// description(): the host and the current time
fn description(st: &AdminRequest, _r: &Renderer) -> String {
    let host = st.header("host").unwrap_or("");
    format!("{host} - {}", framework::view::dbfield::now().format("%d/%m/%Y %H:%M:%S"))
}

/// sourceRecords(): every member
fn get_count(st: &AdminRequest) -> i64 {
    count(st, "SELECT COUNT(*) FROM `Member`", &[])
}

fn can_view(st: &AdminRequest) -> bool {
    st.member.as_deref().is_some_and(|m| m.has_permission(&["CMS_ACCESS_SecurityAdmin"]))
}

/// Security.login_recording (the default)
const LOGIN_RECORDING: bool = false;

/// `columns` config
const COLUMNS: &[(&str, &str)] = &[
    ("ID", "User ID"),
    ("FirstName", "First Name"),
    ("Surname", "Surname"),
    ("Email", "Email"),
    ("Created", "Date Created"),
    ("LastLoggedIn", "Last Logged In"),
    ("GroupsDescription", "Groups"),
    ("PermissionsDescription", "Permissions"),
];

/// columns() (getColumns(), summaryFields()): without login recording no LastLoggedIn
fn columns(_st: &AdminRequest, _r: &Renderer) -> Vec<ReportColumn> {
    COLUMNS.iter().filter(|(s, _)| LOGIN_RECORDING || *s != "LastLoggedIn").map(|(s, t)| ReportColumn::new(s, t)).collect()
}

/// sourceRecords(): `Member::get()->sort('ID')`
fn source_records(st: &AdminRequest, _params: &[(String, String)], r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let rows = st.store.prepared("SELECT `ID`, `FirstName`, `Surname`, `Email`, `Created` FROM `Member` ORDER BY `ID` ASC", &[]).unwrap_or_default();
    rows.into_iter()
        .map(|row| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let text = |k: &str| match get(k) {
                PhpValue::Null => Value::Null,
                v => Value::text(v.as_str().map(str::to_string).unwrap_or_else(|| v.to_int().to_string())),
            };
            let id = get("ID").as_int().or_else(|| get("ID").as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
            let member = Member::by_id(&st.store, id);
            let mut fields = vec![
                ("ID".to_string(), Value::Int(id)),
                ("FirstName".to_string(), text("FirstName")),
                ("Surname".to_string(), text("Surname")),
                ("Email".to_string(), text("Email")),
                ("Created".to_string(), text("Created")),
                ("GroupsDescription".to_string(), Value::text(MemberReportExtension::get_groups_description(&st.store, id, r.engine))),
                ("PermissionsDescription".to_string(), Value::text(MemberReportExtension::get_permissions_description(member.as_ref(), r.engine))),
            ];
            if LOGIN_RECORDING {
                fields.push(("LastLoggedIn".to_string(), Value::text(MemberReportExtension::get_last_logged_in(&st.store, id, r.engine))));
            }
            Rc::new(ArrayRecord::new(id, MEMBER, fields)) as Rc<dyn GridRecord>
        })
        .collect()
}
