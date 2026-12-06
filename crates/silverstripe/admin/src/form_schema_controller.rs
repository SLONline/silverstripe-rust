//! `SilverStripe\Admin\FormSchemaController` (admin/code/FormSchemaController.php) – serves the React form schema.

use framework::forms::html_editor::html_editor_config;
use framework::json::Json;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::requirements::Requirements;
use framework::view::Engine;

use crate::admin_controller::{AdminClass, AdminRequest, ADMIN_CONTROLLER};

/// The PHP class name of FormSchemaController.
pub const FORM_SCHEMA_CONTROLLER: &str = "SilverStripe\\Admin\\FormSchemaController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: FORM_SCHEMA_CONTROLLER,
    parent: ADMIN_CONTROLLER,
    is_abstract: true,
    allowed_actions: &["schema"],
    init: Some(init),
    ..AdminClass::BASE
};

/// FormSchemaController::init(): set the members html editor config (the registry outlives the request
/// here, so a request without a member resets it to the default)
fn init(req: &AdminRequest, _engine: &Engine, _r: &mut Requirements) {
    match &req.member {
        Some(m) => html_editor_config::set_active_identifier(&html_editor_config_for_cms(&req.store, m)),
        None => html_editor_config::set_active_identifier(""),
    }
}

/// Member::getHTMLEditorConfigForCMS(): the config of the member's groups with the highest priority, else 'cms'
pub fn html_editor_config_for_cms(store: &DataStore, member: &Member) -> String {
    let mut current_name = String::new();
    let mut current_priority = 0.0;
    for group_id in &member.group_ids {
        let config_name = store
            .prepared("SELECT \"HtmlEditorConfig\" FROM \"Group\" WHERE \"ID\" = ?", &[PhpValue::Int(*group_id)])
            .ok()
            .and_then(|rows| rows.first().and_then(|r| r.first()).map(|(_, v)| v.to_php_string()))
            .unwrap_or_default();
        if config_name.is_empty() {
            continue;
        }
        let config = html_editor_config::get(Some(&config_name));
        let priority = config.get_option("priority").to_float();
        if priority > current_priority {
            current_name = config_name;
            current_priority = priority;
        }
    }
    if current_name.is_empty() { "cms".into() } else { current_name }
}

/// The result of FormSchemaController::schema()
pub enum SchemaResult {
    /// getSchemaResponse(): JSON body
    Ok(String),
    /// jsonError(): status code and message
    Error(u16, &'static str),
}

/// Forms of the controller: `(form name, method exists, is an allowed action)`
pub type FormLookup = fn(&'static AdminClass, &str) -> Option<bool>;

/// FormSchemaController::schema() for `schema/$FormName/$ItemID/$OtherItemID`.
/// `has_form(name)` gives `None` when neither `get{Name}()` nor `{Name}()` exists, else
/// whether the form is an allowed action.
pub fn schema(class: &'static AdminClass, form_name: Option<&str>, url: &str, schema_header: Option<&str>, has_form: FormLookup) -> SchemaResult {
    let Some(form_name) = form_name.filter(|f| !f.is_empty()) else {
        return SchemaResult::Error(400, "Missing request params");
    };
    match has_form(class, form_name) {
        None => return SchemaResult::Error(404, "Form not found"),
        Some(false) => return SchemaResult::Error(401, "Form not accessible"),
        Some(true) => {}
    }
    // FormSchema::getMultipartSchema() without an X-Formschema-Request header: only the id
    if schema_header.is_some_and(|h| !h.is_empty()) {
        // TODO: schema/state/errors parts need the FormSchema port
    }
    SchemaResult::Ok(Json::Map(vec![("id".into(), Json::str(url))]).encode())
}

/// FormSchemaController::getSchemaResponse($schemaID, $form): FormSchema::getMultipartSchema() of the
/// X-Formschema-Request parts (`preg_split('#\s*,\s*#', $header)`), plain json_encode()
pub fn schema_response(schema_id: &str, header: Option<&str>, form: &framework::forms::form::Form) -> framework::control::Response {
    use framework::forms::schema::form_schema::FormSchema;
    let header = header.unwrap_or("");
    let parts: Vec<&str> = header.split(',').map(str::trim).collect();
    match FormSchema::get_multipart_schema(&parts, schema_id, Some(form), None) {
        Ok(data) => crate::admin_root_controller::json_response(200, data.json_encode()),
        Err(_) => crate::admin_root_controller::plain_error(500, ""),
    }
}

/// FormSchemaController::getSchemaResponse($schemaID, $form, $errors, $extraData): the parts of the
/// `X-Formschema-Request` header (`preg_split('#\s*,\s*#', …)`), the extra data merged over them
pub fn get_schema_response(
    schema_id: &str,
    header: Option<&str>,
    form: Option<&framework::forms::form::Form>,
    errors: Option<&framework::forms::validation::ValidationResult>,
    extra_data: Vec<(&str, PhpValue)>,
) -> framework::control::Response {
    use framework::forms::schema::form_schema::FormSchema;
    let parts: Vec<&str> = header.unwrap_or("").split(',').map(str::trim).collect();
    match FormSchema::get_multipart_schema(&parts, schema_id, form, errors) {
        Ok(mut data) => {
            for (k, v) in extra_data {
                data.set(k, v);
            }
            crate::admin_root_controller::json_response(200, data.json_encode())
        }
        Err(_) => crate::admin_root_controller::plain_error(500, ""),
    }
}
