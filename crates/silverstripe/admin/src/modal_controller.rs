//! `SilverStripe\Admin\ModalController` (admin/code/ModalController.php) – link modal form schemas for the WYSIWYG.
//!
//! Extensions of the controller (asset-admin's RemoteFileModalExtension) register their forms and actions
//! with `register_extension()`; their allowed actions are part of the class config (PHP merges the
//! extension's `allowed_actions`).

use std::rc::Rc;
use std::sync::RwLock;

use framework::control::Response;
use framework::forms::form::Form;
use framework::view::render::Renderer;

use crate::admin_controller::{AdminClass, RequiredPermissionCodes};
use crate::form_schema_controller::FORM_SCHEMA_CONTROLLER;
use crate::forms::link_form_factory::{LinkContext, LinkFormFactory};
use crate::left_and_main::LeftAndMain;

/// The PHP class name of ModalController.
pub const MODAL_CONTROLLER: &str = "SilverStripe\\Admin\\ModalController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: MODAL_CONTROLLER,
    parent: FORM_SCHEMA_CONTROLLER,
    url_segment: Some("modals"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS"]),
    // RemoteFileModalExtension: remoteCreateForm, remoteEditForm, remoteEditFormSchema
    allowed_actions: &["linkModalForm", "linkModalFormSchema", "remoteCreateForm", "remoteEditForm", "remoteEditFormSchema"],
    action: Some(action),
    url_handler: Some(url_handler),
    ..AdminClass::BASE
};

/// An extension of ModalController: the forms it adds (`$this->{$formName}()`) and its other actions
pub struct ModalExtension {
    /// the form methods (also the URL of each form's submission)
    pub forms: &'static [&'static str],
    /// `{$formName}()`: the form of one of `forms`
    pub form: fn(&Rc<LeftAndMain>, &str, &Renderer) -> Rc<Form>,
    /// the extension's other actions: Some when it handled the action
    pub action: fn(&Rc<LeftAndMain>, &str, &[&str], &Renderer) -> Option<Response>,
}

static EXTENSIONS: RwLock<Vec<&'static ModalExtension>> = RwLock::new(Vec::new());

/// Register an extension of ModalController
pub fn register_extension(ext: &'static ModalExtension) {
    EXTENSIONS.write().unwrap().push(ext);
}

fn extension_form(name: &str) -> Option<&'static ModalExtension> {
    EXTENSIONS.read().unwrap().iter().copied().find(|e| e.forms.iter().any(|f| f.eq_ignore_ascii_case(name)))
}

/// The actions of ModalController and its extensions
fn action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<Response> {
    let st = &lam.st;
    // url_handlers: 'linkModalForm/$ModalName/$ItemID' and 'GET linkModalFormSchema/$ModalName/$ItemID'
    if action.eq_ignore_ascii_case("linkModalFormSchema") {
        let exact = params.first() == Some(&"linkModalFormSchema") && st.http.method.eq_ignore_ascii_case("GET");
        let (modal, item) = if exact { (params.get(1).copied(), params.get(2).copied()) } else { (None, None) };
        return Some(match link_modal_form(lam, modal, item, r) {
            Ok(form) => {
                let schema_id = st.req.url.trim_start_matches('/').to_string();
                crate::form_schema_controller::get_schema_response(&schema_id, st.header("x-formschema-request"), Some(&form), None, vec![])
            }
            Err(res) => res,
        });
    }
    if action.eq_ignore_ascii_case("linkModalForm") {
        // the url_handlers rule is case-sensitive: otherwise `$Action/$ID/$OtherID` gives no ModalName
        let exact = params.first() == Some(&"linkModalForm");
        let (modal, item) = if exact { (params.get(1).copied(), params.get(2).copied()) } else { (None, None) };
        let form = match link_modal_form(lam, modal, item, r) {
            Ok(form) => form,
            Err(res) => return Some(res),
        };
        // the rest of the URL goes to the form's LeftAndMainFormRequestHandler
        return Some(match params.get(3..).unwrap_or(&[]) {
            [f, rest @ ..] if f.eq_ignore_ascii_case("field") => field_request(lam, &form, rest, r),
            // httpSubmission() of a GET request (the form method is POST)
            [] if st.http.method.eq_ignore_ascii_case("GET") => crate::admin_root_controller::plain_error(405, "This form requires a POST submission"),
            _ => crate::admin_root_controller::plain_error(404, crate::admin_root_controller::SUB_URLS_ERROR),
        });
    }
    if action.eq_ignore_ascii_case("schema") {
        // FormSchemaController::schema(): `{$formName}()` of an extension's form
        let form_name = params.get(1).copied().filter(|f| !f.is_empty());
        let url = st.req.url.clone();
        let header = st.header("x-formschema-request");
        let Some(name) = form_name else {
            return Some(crate::admin_root_controller::json_response(400, crate::admin_controller::json_error_body(400, "Missing request params")));
        };
        return Some(match extension_form(name) {
            Some(ext) => crate::form_schema_controller::schema_response(&url, header, &(ext.form)(lam, name, r)),
            None => crate::admin_root_controller::json_response(404, crate::admin_controller::json_error_body(404, "Form not found")),
        });
    }
    // Form::httpSubmission() of a GET request to a form's own URL (its method is POST)
    if extension_form(action).is_some() && st.http.method.eq_ignore_ascii_case("GET") {
        return Some(crate::admin_root_controller::plain_error(405, "This form requires a POST submission"));
    }
    let exts: Vec<&'static ModalExtension> = EXTENSIONS.read().unwrap().clone();
    exts.iter().find_map(|e| (e.action)(lam, action, params, r))
}

/// `ModalController.link_modal_form_factories`: modal name → factory (other modules add theirs in manifest order)
static LINK_MODAL_FORM_FACTORIES: RwLock<Vec<(&'static str, &'static dyn LinkFormFactory)>> = RwLock::new(Vec::new());

static EXTERNAL: crate::forms::editor_external_link_form_factory::EditorExternalLinkFormFactory =
    crate::forms::editor_external_link_form_factory::EditorExternalLinkFormFactory;
static EMAIL: crate::forms::editor_email_link_form_factory::EditorEmailLinkFormFactory = crate::forms::editor_email_link_form_factory::EditorEmailLinkFormFactory;
static PHONE: crate::forms::editor_phone_link_form_factory::EditorPhoneLinkFormFactory = crate::forms::editor_phone_link_form_factory::EditorPhoneLinkFormFactory;

/// The factories of admin's own config
fn default_factories() -> Vec<(&'static str, &'static dyn LinkFormFactory)> {
    vec![("EditorExternalLink", &EXTERNAL), ("EditorEmailLink", &EMAIL), ("EditorPhoneLink", &PHONE)]
}

/// Register `link_modal_form_factories` entries of a module
pub fn add_link_modal_form_factories(factories: &[(&'static str, &'static dyn LinkFormFactory)]) {
    let mut f = LINK_MODAL_FORM_FACTORIES.write().unwrap();
    for (n, factory) in factories {
        if !f.iter().any(|(k, _)| k == n) {
            f.push((n, *factory));
        }
    }
}

fn factories() -> Vec<(&'static str, &'static dyn LinkFormFactory)> {
    let mut out = default_factories();
    for (n, f) in LINK_MODAL_FORM_FACTORIES.read().unwrap().iter() {
        if !out.iter().any(|(k, _)| k == n) {
            out.push((n, *f));
        }
    }
    out
}

/// The names of `link_modal_form_factories`
pub fn link_modal_form_factories() -> Vec<&'static str> {
    factories().into_iter().map(|(n, _)| n).collect()
}

/// linkModalForm(): the form of the modal, or the error response (jsonError 400 without the params,
/// httpError 400 for an unknown modal)
pub fn link_modal_form(lam: &Rc<LeftAndMain>, modal_name: Option<&str>, item_id: Option<&str>, r: &Renderer) -> Result<Rc<Form>, Response> {
    let (Some(modal_name), Some(item_id)) = (modal_name.filter(|s| !s.is_empty()), item_id.filter(|s| !s.is_empty())) else {
        return Err(crate::admin_root_controller::json_response(400, crate::admin_controller::json_error_body(400, "Missing request params")));
    };
    // array_key_exists(): case-sensitive
    let Some((_, factory)) = factories().into_iter().find(|(n, _)| *n == modal_name) else {
        return Err(crate::admin_root_controller::error_response(lam, r, 400, ""));
    };
    // Show link text field if requested (isset: any value)
    let show_link_text = framework::control::parse_query(lam.st.req.query.as_deref().unwrap_or("")).iter().any(|(k, _)| k == "requireLinkText");
    let context = LinkContext { require_link_text: show_link_text, item_id: Some(item_id.to_string()) };
    let form = crate::forms::link_form_factory::get_form(factory, lam, r.engine, &format!("linkModalForm/{modal_name}"), &context)
        .map_err(|_| crate::admin_root_controller::plain_error(500, ""))?;
    // Set url handler that handles ItemID param correctly
    form.set_controller_link(Some(&lam.class.link("")));
    form.set_request_handler_extra(vec![item_id.to_string()]);
    Ok(form)
}

/// An action of a form field class (`$allowed_actions` of the field): Some when the field is of the class
pub type FieldAction = fn(&Rc<LeftAndMain>, &framework::forms::form_field::FieldRc, &str, &[&str], &Renderer) -> Option<Response>;

static FIELD_ACTIONS: RwLock<Vec<FieldAction>> = RwLock::new(Vec::new());

/// Register the actions of a form field class of another module (e.g. AnchorSelectorField::anchors())
pub fn register_field_action(f: FieldAction) {
    FIELD_ACTIONS.write().unwrap().push(f);
}

/// FormRequestHandler::handleField() and the field's action: TreeDropdownField::tree() or a registered one
pub fn field_request(lam: &Rc<LeftAndMain>, form: &Rc<Form>, params: &[&str], r: &Renderer) -> Response {
    use framework::forms::form_request_handler::FormRequestHandler;
    use framework::forms::tree_dropdown_field::TreeDropdownField;
    let handler = FormRequestHandler::new(form.clone());
    // no such field: the null result of the action is an empty response, or "I can't handle sub-URLs" when the
    // URL goes on
    let Some(field) = params.first().and_then(|n| handler.handle_field(n)) else {
        return if params.len() <= 1 {
            Response { status: 200, headers: vec![("content-type", "text/html; charset=utf-8".into())], body: String::new() }
        } else {
            crate::admin_root_controller::plain_error(404, crate::admin_root_controller::SUB_URLS_ERROR)
        };
    };
    let action = params.get(1).copied().unwrap_or("index");
    let rest = params.get(2..).unwrap_or(&[]);
    let actions: Vec<FieldAction> = FIELD_ACTIONS.read().unwrap().clone();
    if let Some(res) = actions.iter().find_map(|f| f(lam, &field, action, rest, r)) {
        return res;
    }
    let f = field.borrow();
    let Some(tree) = f.as_dyn().downcast_ref::<TreeDropdownField>().filter(|_| action.eq_ignore_ascii_case("tree")) else {
        return crate::admin_root_controller::plain_error(404, &format!("Action '{action}' isn't available on this handler."));
    };
    let var = |name: &str| lam.st.get_var(name);
    // Hierarchy.node_threshold_leaf
    let mut res = tree.tree(&var, rest.first().copied(), 250, r);
    res.headers.push(("cache-control", crate::admin_root_controller::NO_CACHE.into()));
    res
}

/// url_handlers `linkModalForm/$ModalName/$ItemID` with the rest of the URL (the form's field handler); the
/// shorter URLs go to the action hook
fn url_handler(lam: &Rc<LeftAndMain>, params: &[&str], engine: &framework::view::Engine) -> Option<Response> {
    if params.len() <= 3 || params[0] != "linkModalForm" {
        return None;
    }
    let st = &lam.st;
    let globals = crate::template_globals::AdminGlobals::new(lam.value(), &st.store, st.member.clone(), &st.env_type);
    // the DataStore that DataLists of the templates query ($List)
    let _store = st.store.enter();
    let r = Renderer::new(engine, &st.req, &globals);
    action(lam, "linkModalForm", params, &r)
}
