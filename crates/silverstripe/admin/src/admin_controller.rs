//! `SilverStripe\Admin\AdminController` (admin/code/AdminController.php) – base of every CMS controller.
//!
//! PHP keeps the controller config in `private static` properties merged by the Config system;
//! here each controller class is an [`AdminClass`] descriptor with the merged values, registered at
//! startup in manifest order (the ClassInfo / Injector equivalent). Overridden methods are hooks.

use std::rc::Rc;
use std::sync::RwLock;

use framework::control::request::HttpRequest;
use framework::control::session::Session;
use framework::control::{join_links, RequestContext, Response};
use framework::forms::grid_field::grid_field::{GridModel, GridRecord};
use framework::forms::Form;
use framework::view::render::Renderer;
use framework::view::value::Value;
use framework::json::Json;
use framework::orm::DataStore;
use framework::security::Member;
use framework::view::requirements::Requirements;
use framework::view::Engine;

use crate::admin_root_controller::AdminRootController;
use crate::left_and_main::{LeftAndMain, LEFT_AND_MAIN};

/// The PHP class name of AdminController.
pub const ADMIN_CONTROLLER: &str = "SilverStripe\\Admin\\AdminController";

/// `private static $required_permission_codes`
#[derive(Clone, Copy, Debug)]
pub enum RequiredPermissionCodes {
    /// not set (or `[]`): `CMS_ACCESS_<class>`
    Default,
    /// explicit `false`: no subclass check
    Disabled,
    /// explicit codes: the member needs any of them
    Codes(&'static [&'static str]),
}

/// The request-wide state a CMS controller works with (Controller::getRequest(), the current
/// member, the session values the CMS shell needs).
pub struct AdminRequest {
    /// The data store of the request.
    pub store: DataStore,
    /// The logged-in member (`Security::getCurrentUser()`), if any.
    pub member: Option<Rc<Member>>,
    /// HTTPRequest::getURL() without the query string is `req.url`
    pub req: RequestContext,
    /// request headers (lower-cased names)
    pub headers: Vec<(String, String)>,
    /// SecurityToken::inst()->getValue()
    pub security_id: String,
    /// SudoModeService::check()
    pub sudo_mode_active: bool,
    /// Director::get_environment_type()
    pub env_type: String,
    /// i18n::get_locale()
    pub locale: String,
    /// Controller::getRequest(): method, POST body and headers of the request
    pub http: HttpRequest,
}

impl AdminRequest {
    /// A request header by name (case-insensitive), like `HTTPRequest::getHeader()`.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// HTTPRequest::getVar()
    pub fn get_var(&self, name: &str) -> Option<String> {
        framework::control::parse_query(self.req.query.as_deref().unwrap_or("")).into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// HTTPRequest::isAjax()
    pub fn is_ajax(&self) -> bool {
        self.header("x-requested-with").is_some_and(|v| v == "XMLHttpRequest")
            || self.req.query.as_deref().is_some_and(|q| framework::control::parse_query(q).iter().any(|(k, v)| k == "ajax" && !v.is_empty()))
    }
}

/// getClientConfig() override of a class, run after its parent's
pub type ClientConfigHook = fn(&'static AdminClass, &AdminRequest, &mut Json);
/// init() additions of a class, run after `parent::init()`
pub type InitHook = fn(&AdminRequest, &Engine, &mut Requirements);

/// Template methods / properties a class adds or overrides (`$name` is lower-cased); `None` falls
/// through to the parent class
pub type LookupHook = fn(&Rc<LeftAndMain>, &str, &[Value], &Renderer) -> Option<Value>;
/// getEditForm() override
pub type EditFormHook = fn(&Rc<LeftAndMain>, &Renderer) -> Form;
/// getEditForm() override building a framework Form for the current record: `None` falls back to
/// `edit_form` (no record)
pub type RecordEditFormHook = fn(&Rc<LeftAndMain>, &Renderer) -> Option<Rc<framework::forms::form::Form>>;
/// extra PjaxResponseNegotiator callbacks (getResponseNegotiator() override)
pub type PjaxHook = fn(&Rc<LeftAndMain>, &str, &Renderer) -> Option<Json>;
/// an allowed action the class implements: `Some(response)` when it handled `action`
pub type ActionHook = fn(&Rc<LeftAndMain>, &str, &[&str], &Renderer) -> Option<Response>;
/// `url_handlers` of a class handled before the `url_rule` (`'GET api/read' => 'apiRead'`): Some when the
/// method and the URL parts left after the URL segment match one of them
pub type UrlHandlerHook = fn(&Rc<LeftAndMain>, &[&str], &Engine) -> Option<Response>;
/// a Form of the class handling its own submission (Form::httpSubmission() of a form action URL such as
/// `AddForm`): `Some(response)` when the action is the URL of such a form
pub type FormSubmitHook = fn(&Rc<LeftAndMain>, &str, &[&str], &Renderer, &mut Session) -> Option<Response>;
/// FormSchemaController::schema(): `$this->{"get{$formName}"}($itemID)` of one of the class's `form_methods`;
/// Err is the response of an error the form method throws (jsonError(), a PHP error)
pub type SchemaFormHook = fn(&Rc<LeftAndMain>, &str, Option<&str>, &Renderer) -> Result<Rc<framework::forms::form::Form>, Response>;

/// ModelAdmin.managed_models entry: the URL tab, the model class and the tab title
#[derive(Clone, Copy)]
pub struct ManagedModel {
    /// The URL segment (tab) of the model (the managed_models key or the sanitised class name).
    pub tab: &'static str,
    /// The managed DataObject class.
    pub data_class: &'static str,
    /// translation key and default of the title (getManagedModels())
    pub title: (&'static str, &'static str),
}

/// ModelAdmin::getList() + the model's GridField metadata for a managed model class
pub type ModelListHook = fn(&Rc<LeftAndMain>, &str, &Renderer) -> Option<(GridModel, Vec<Rc<dyn GridRecord>>)>;

/// One AdminController subclass: its merged config and overridden methods.
pub struct AdminClass {
    /// The PHP class name of the controller.
    pub class: &'static str,
    /// parent class ("" for AdminController)
    pub parent: &'static str,
    /// abstract classes are left out of CMSMenu::get_cms_classes()
    pub is_abstract: bool,
    /// `url_segment` config.
    pub url_segment: Option<&'static str>,
    /// `url_rule` config.
    pub url_rule: &'static str,
    /// `url_priority` config.
    pub url_priority: i64,
    /// `menu_priority` (null for controllers without a menu)
    pub menu_priority: f64,
    /// `menu_title` config.
    pub menu_title: Option<&'static str>,
    /// `menu_icon_class` config.
    pub menu_icon_class: Option<&'static str>,
    /// `required_permission_codes` config.
    pub required_permission_codes: RequiredPermissionCodes,
    /// `ignore_menuitem` config.
    pub ignore_menuitem: bool,
    /// The `$section` name used for menu highlighting (`LeftAndMain::getSectionName()` override).
    pub section_name: Option<&'static str>,
    /// `model_class` config (`LeftAndMain::$model_class`).
    pub model_class: Option<&'static str>,
    /// `allowed_actions` declared on this class (inherited ones are looked up along the ancestry)
    pub allowed_actions: &'static [&'static str],
    /// getClientConfig() override.
    pub client_config: Option<ClientConfigHook>,
    /// init() override.
    pub init: Option<InitHook>,
    /// BaseCSSClasses() override
    pub base_css_classes: Option<fn(&'static AdminClass) -> String>,
    /// PreviewPanel() override that only looks for templates down to this class (AssetAdmin)
    pub preview_panel_base: Option<&'static str>,
    /// Record lookup override (`getRecord()`).
    pub lookup: Option<LookupHook>,
    /// getEditForm() override.
    pub edit_form: Option<EditFormHook>,
    /// The edit form of one record (e.g. `getRecordEditForm()` overrides).
    pub record_edit_form: Option<RecordEditFormHook>,
    /// PJAX fragment override (`getResponseNegotiator()` callbacks).
    pub pjax: Option<PjaxHook>,
    /// Action handler for the class's own `allowed_actions`.
    pub action: Option<ActionHook>,
    /// URL handler override for the rest of the URL (`handleRequest()`).
    pub url_handler: Option<UrlHandlerHook>,
    /// Form submission handler (the form's action methods).
    pub form_submit: Option<FormSubmitHook>,
    /// a request handler for the rest of the URL that needs the session (a Form's field handler such as
    /// ModelAdmin's `EditForm/field/<GridField>/item/<ID>/ItemEditForm`): `Some(response)` when it handled it
    pub sub_url_handler: Option<FormSubmitHook>,
    /// the form methods (`get{Name}()` / `{Name}()`) the class declares, built by `schema_form`
    pub form_methods: &'static [&'static str],
    /// Builds a form of `form_methods` for the form schema (`getSchemaForm`).
    pub schema_form: Option<SchemaFormHook>,
    /// url_handlers `show/...` handled by `action` with all the URL parts
    pub show_handler: bool,
    /// `url_handlers` rules (`[METHOD ]literal/$Var/$Required!` => action) declared on this class: a matching
    /// URL calls `action` with the handler's action and all the URL parts
    pub url_handlers: &'static [(&'static str, &'static str)],
    /// ModelAdmin.managed_models
    pub managed_models: &'static [ManagedModel],
    /// getManagedModels() computed at run time (ArchiveAdmin: the versioned models depend on config); takes
    /// precedence over `managed_models`
    pub managed_models_fn: Option<fn() -> &'static [ManagedModel]>,
    /// ModelAdmin::getList() override for the managed models.
    pub model_list: Option<ModelListHook>,
    /// ModelAdmin::$showSearchForm / $showImportForm
    pub show_search_form: bool,
    /// ModelAdmin::$showImportForm.
    pub show_import_form: bool,
    /// skip_permission_generation (LeftAndMain::providePermissions())
    pub skip_permission_generation: bool,
}

impl AdminClass {
    /// defaults of AdminController (`url_rule`, `url_priority`)
    pub const BASE: AdminClass = AdminClass {
        class: ADMIN_CONTROLLER,
        parent: "",
        is_abstract: false,
        url_segment: None,
        url_rule: "/$Action/$ID/$OtherID",
        url_priority: 50,
        menu_priority: 0.0,
        menu_title: None,
        menu_icon_class: None,
        required_permission_codes: RequiredPermissionCodes::Default,
        ignore_menuitem: false,
        section_name: None,
        model_class: None,
        allowed_actions: &[],
        client_config: None,
        init: None,
        base_css_classes: None,
        preview_panel_base: None,
        lookup: None,
        edit_form: None,
        record_edit_form: None,
        pjax: None,
        action: None,
        url_handler: None,
        form_submit: None,
        sub_url_handler: None,
        form_methods: &[],
        schema_form: None,
        show_handler: false,
        url_handlers: &[],
        managed_models: &[],
        managed_models_fn: None,
        model_list: None,
        show_search_form: true,
        show_import_form: true,
        skip_permission_generation: false,
    };

    /// ClassInfo::shortName()
    pub fn short_name(&self) -> &'static str {
        self.class.rsplit('\\').next().unwrap_or(self.class)
    }

    /// ClassInfo::ancestry() restricted to the admin classes: AdminController first, this class last
    pub fn ancestry(&'static self) -> Vec<&'static AdminClass> {
        let mut out = vec![self];
        let mut cur = self;
        while !cur.parent.is_empty() {
            match get(cur.parent) {
                Some(p) => {
                    out.push(p);
                    cur = p;
                }
                None => break,
            }
        }
        out.reverse();
        out
    }

    /// `$this instanceof $class`
    pub fn is_a(&'static self, class: &str) -> bool {
        self.ancestry().iter().any(|c| c.class == class)
    }

    /// AdminController::getRequiredPermissions(); `None` is an explicit `false`
    pub fn get_required_permissions(&self) -> Option<Vec<String>> {
        if self.class == LEFT_AND_MAIN {
            return Some(vec!["CMS_ACCESS".into()]);
        }
        match self.required_permission_codes {
            RequiredPermissionCodes::Disabled => None,
            RequiredPermissionCodes::Codes(c) if !c.is_empty() => Some(c.iter().map(|s| s.to_string()).collect()),
            _ => Some(vec![format!("CMS_ACCESS_{}", self.class)]),
        }
    }

    /// AdminController::canView()
    pub fn can_view(&self, member: Option<&Member>) -> bool {
        // don't allow unauthenticated users
        let Some(member) = member else { return false };
        // Check for "Access to all CMS sections" permission
        if member.check(&["CMS_ACCESS_LeftAndMain"]) {
            return true;
        }
        // Check for permission to access this specific controller
        let Some(codes) = self.get_required_permissions() else { return true };
        codes.iter().all(|code| member.check(&[code.as_str()]))
    }

    /// AdminController::Link()
    pub fn link(&self, action: &str) -> String {
        // LeftAndMain methods have a top-level uri access
        let segment = if self.class == LEFT_AND_MAIN { "" } else { self.url_segment.unwrap_or("") };
        join_links(&[&AdminRootController::admin_url(""), segment, action])
    }

    /// AdminController::getClientConfig() followed by the overrides along the class ancestry
    pub fn get_client_config(&'static self, req: &AdminRequest) -> Json {
        // Allows the section name to be overridden in config
        let name = self.section_name.unwrap_or(self.class);
        // Trim leading/trailing slash to make it easier to concatenate URL
        let url = self.link("").trim_matches('/').to_string();
        let admin = AdminRootController::admin_url("").trim_matches('/').to_string();
        let react_route_path = url.strip_prefix(&admin).unwrap_or(&url).trim_start_matches('/').to_string();
        let mut config = Json::Map(vec![
            ("name".into(), Json::str(name)),
            ("url".into(), Json::str(url)),
            ("reactRoutePath".into(), Json::str(react_route_path)),
        ]);
        for c in self.ancestry() {
            if let Some(hook) = c.client_config {
                hook(self, req, &mut config);
            }
        }
        config
    }

    /// RequestHandler::findAction() over the `url_handlers` of the class and its parents (subclass rules first): the
    /// action of the first rule matching the HTTP method and the URL parts
    pub fn match_url_handler(&'static self, method: &str, params: &[&str]) -> Option<&'static str> {
        self.ancestry().iter().rev().flat_map(|c| c.url_handlers.iter()).find(|(rule, _)| url_rule_matches(rule, method, params)).map(|(_, a)| *a)
    }

    /// Controller::hasAction() for the declared `allowed_actions` of the class and its parents
    pub fn allows_action(&'static self, action: &str) -> bool {
        self.ancestry().iter().any(|c| c.allowed_actions.iter().any(|a| a.eq_ignore_ascii_case(action)))
    }
}

/// HTTPRequest::match() of an url_handlers rule: an optional HTTP method, literal parts, `$Var` (optional) and
/// `$Var!` (required) parts; the URL may not have more parts than the rule
fn url_rule_matches(rule: &str, method: &str, params: &[&str]) -> bool {
    let (rule_method, pattern) = match rule.split_once(' ') {
        Some((m, p)) => (Some(m), p),
        None => (None, rule),
    };
    if rule_method.is_some_and(|m| !m.eq_ignore_ascii_case(method)) {
        return false;
    }
    let parts: Vec<&str> = pattern.trim_matches('/').split('/').collect();
    let params: Vec<&str> = params.iter().copied().filter(|p| !p.is_empty()).collect();
    if params.len() > parts.len() {
        return false;
    }
    parts.iter().enumerate().all(|(i, part)| match part.strip_prefix('$') {
        Some(var) => !var.ends_with('!') || params.get(i).is_some(),
        None => params.get(i) == Some(part),
    })
}

/// Registered AdminController subclasses in manifest order
static REGISTRY: RwLock<Vec<&'static AdminClass>> = RwLock::new(Vec::new());

/// Add a class to the manifest (once, at startup)
pub fn register(class: &'static AdminClass) {
    let mut r = REGISTRY.write().unwrap();
    if !r.iter().any(|c| c.class == class.class) {
        r.push(class);
    }
}

/// The registered AdminClass of `class`, if any.
pub fn get(class: &str) -> Option<&'static AdminClass> {
    REGISTRY.read().unwrap().iter().copied().find(|c| c.class == class)
}

/// ClassInfo::subclassesFor($root): the root, then its descendants level by level, children in
/// manifest order under their parents
pub fn subclasses_for(root: &str) -> Vec<&'static AdminClass> {
    let all: Vec<&'static AdminClass> = REGISTRY.read().unwrap().clone();
    let mut out: Vec<&'static AdminClass> = all.iter().copied().filter(|c| c.class == root).collect();
    let mut level: Vec<&'static AdminClass> = out.clone();
    while !level.is_empty() {
        let mut next = vec![];
        for p in &level {
            next.extend(all.iter().copied().filter(|c| c.parent == p.class));
        }
        out.extend(next.iter().copied());
        level = next;
    }
    out
}

/// jsonError(): `{"status":"error","errors":[{"type":"error","code":..,"value":..}]}`
pub fn json_error_body(code: u16, message: &str) -> String {
    Json::Map(vec![
        ("status".into(), Json::str("error")),
        (
            "errors".into(),
            Json::List(vec![Json::Map(vec![
                ("type".into(), Json::str("error")),
                ("code".into(), Json::Int(code as i64)),
                ("value".into(), Json::str(message)),
            ])]),
        ),
    ])
    .encode()
}

/// jsonSuccess(): a 2xx response with the JSON body (JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), empty
/// without data
pub fn json_success(code: u16, data: Option<Json>) -> Response {
    assert!((200..300).contains(&code), "Status code {code} must be between 200 and 299");
    crate::admin_root_controller::json_response(code, data.map(|d| d.encode_unescaped()).unwrap_or_default())
}

/// getPostedJsonValue(): the root key of the JSON body; None = jsonError(400) (a body that is not a JSON array
/// is a TypeError of array_key_exists(): Err)
pub fn get_posted_json_value(body: &[u8], key: &str) -> Result<Option<framework::php_serialize::PhpValue>, ()> {
    let data = framework::php_serialize::PhpValue::json_decode(&String::from_utf8_lossy(body)).filter(|d| d.is_array()).ok_or(())?;
    Ok(data.get(key).cloned())
}

/// AdminController itself (abstract root of the CMS controllers)
pub static ADMIN_CLASS: AdminClass = AdminClass { is_abstract: true, init: Some(admin_init), ..AdminClass::BASE };

/// SSViewer::get_themes() of the front end (set by the application at startup)
static FRONTEND_THEMES: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Set the front-end themes (SSViewer.themes) the CMS replaces with its admin themes
pub fn set_frontend_themes(themes: Vec<String>) {
    *FRONTEND_THEMES.write().unwrap() = themes;
}

/// AdminController::init(): load the editor with original user themes before overwriting them with admin
/// themes (the admin themes are those of the CMS template engine)
fn admin_init(_req: &AdminRequest, _engine: &Engine, _r: &mut Requirements) {
    use framework::forms::html_editor::html_editor_config;
    if html_editor_config::get_themes().is_empty() {
        html_editor_config::set_themes(FRONTEND_THEMES.read().unwrap().clone());
    }
}
