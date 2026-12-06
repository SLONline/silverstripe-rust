//! `SilverStripe\Admin\LeftAndMain` (admin/code/LeftAndMain.php) – the CMS shell: menu, header, preview panel,
//! client config and the generic actions (index/show/schema, error pages).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::RwLock;

use framework::control::join_links;
use framework::manifest::version_provider::VersionProvider;
use framework::forms::{FieldKind, Form, FormField, FormRef};
use framework::json::Json;
use framework::security::permission::PermissionDef;
use framework::array_data::ArrayData;
use framework::view::render::Renderer;
use framework::view::requirements::Requirements;
use framework::view::value::{Value, ViewData};
use framework::view::Engine;

use crate::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
use crate::admin_root_controller::AdminRootController;
use crate::cms_menu::{CMSMenu, Sort};
use crate::form_schema_controller::FORM_SCHEMA_CONTROLLER;
use crate::modal_controller;

/// The PHP class name of LeftAndMain.
pub const LEFT_AND_MAIN: &str = "SilverStripe\\Admin\\LeftAndMain";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: LEFT_AND_MAIN,
    parent: FORM_SCHEMA_CONTROLLER,
    required_permission_codes: RequiredPermissionCodes::Default,
    allowed_actions: &["index", "save", "printable", "show", "EditForm", "AddForm", "batchactions", "BatchActionsForm"],
    client_config: Some(client_config),
    ..AdminClass::BASE
};

/// LeftAndMain.application_name / application_link
pub fn application_name() -> String {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\LeftAndMain").get_string("application_name").unwrap_or_default()
}
/// `LeftAndMain.application_link` config.
pub const APPLICATION_LINK: &str = "//www.silverstripe.org/";
/// LeftAndMain.frame_options
pub fn frame_options() -> String {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\LeftAndMain").get_string("frame_options").unwrap_or_default()
}
/// LeftAndMain.client_debugging
pub fn client_debugging() -> bool {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\LeftAndMain").get_bool("client_debugging")
}
/// LeftAndMain.session_keepalive_ping
pub fn session_keepalive_ping() -> bool {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\LeftAndMain").get_bool("session_keepalive_ping")
}
/// LeftAndMain.help_links
pub fn help_links() -> Vec<(String, String)> {
    framework::core::config::config::Config::for_class("SilverStripe\\Admin\\LeftAndMain").get_string_map("help_links")
}

/// LeftAndMain config contributed by other modules' `_config` (extra_requirements_*)
#[derive(Default)]
pub struct ExtraRequirements {
    /// `extra_requirements_javascript`
    pub javascript: Vec<&'static str>,
    /// `extra_requirements_css`
    pub css: Vec<&'static str>,
    /// `extra_requirements_i18n`
    pub i18n: Vec<&'static str>,
}

static EXTRA_REQUIREMENTS: RwLock<ExtraRequirements> =
    RwLock::new(ExtraRequirements { javascript: Vec::new(), css: Vec::new(), i18n: Vec::new() });

/// `LeftAndMain: extra_requirements_javascript / _css / _i18n` of a module (in manifest order)
pub fn add_extra_requirements(javascript: &[&'static str], css: &[&'static str], i18n: &[&'static str]) {
    let mut e = EXTRA_REQUIREMENTS.write().unwrap();
    e.javascript.extend_from_slice(javascript);
    e.css.extend_from_slice(css);
    e.i18n.extend_from_slice(i18n);
}

/// `onInit` extensions of LeftAndMain (e.g. cms LeftAndMainRecordIconsExtension)
pub type OnInitExtension = fn(&AdminRequest, &Engine, &mut Requirements);
static ON_INIT: RwLock<Vec<OnInitExtension>> = RwLock::new(Vec::new());

/// Registers an `onInit` extension of LeftAndMain.
pub fn add_on_init_extension(f: OnInitExtension) {
    ON_INIT.write().unwrap().push(f);
}

/// `LeftAndMain::SiteConfig()` – provided by silverstripe/siteconfig (class_exists check)
pub type SiteConfigProvider = fn(&framework::orm::DataStore) -> Value;
static SITE_CONFIG: RwLock<Option<SiteConfigProvider>> = RwLock::new(None);

/// Registers the provider of `LeftAndMain::SiteConfig()`.
pub fn set_site_config_provider(f: SiteConfigProvider) {
    *SITE_CONFIG.write().unwrap() = Some(f);
}

/// LeftAndMain::getClientConfig(): the link modal forms are added before the extensions run
fn client_config(_class: &'static AdminClass, _req: &AdminRequest, config: &mut Json) {
    for name in modal_controller::link_modal_form_factories() {
        let url = modal_controller::CLASS.link(&format!("linkModalFormSchema/{name}/:pageid"));
        config.set_path(&["form", name, "schemaUrl"], Json::str(url));
    }
}

/// LeftAndMain::menu_title()
pub fn menu_title(class: &AdminClass, engine: &Engine, localise: bool) -> String {
    let title = match class.menu_title {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => class.class.strip_suffix("Admin").unwrap_or(class.class).to_string(),
    };
    if !localise {
        return title;
    }
    engine.translate(&format!("{}.MENUTITLE", class.class), &title)
}

/// LeftAndMain::getCombinedClientConfig()
pub fn get_combined_client_config(req: &AdminRequest) -> String {
    let mut sections = vec![];
    for c in CMSMenu::get_cms_classes(Some(crate::admin_controller::ADMIN_CONTROLLER), Sort::UrlPriority) {
        sections.push(c.get_client_config(req));
    }
    sections.push(CLASS.get_client_config(req));
    Json::Map(vec![
        ("sections".into(), Json::List(sections)),
        ("baseUrl".into(), Json::str(req.req.base_url())),
        ("absoluteBaseUrl".into(), Json::str(req.req.absolute_base_url())),
        ("adminUrl".into(), Json::str(AdminRootController::admin_url(""))),
        ("SecurityID".into(), Json::str(req.security_id.as_str())),
        ("environment".into(), Json::str(req.env_type.as_str())),
        ("debugging".into(), Json::Bool(client_debugging())),
    ])
    .encode()
}

/// Requirements::add_i18n_javascript(): `en`, `en_US` and the variants of the default and the current
/// locale that exist
pub fn add_i18n_javascript(lang_dir: &str, locale: &str, engine: &Engine, req: &mut Requirements) {
    let default_locale = framework::view::i18n::default_locale(&engine.base_path);
    req.add_i18n_javascript(lang_dir, locale, &default_locale, false);
}

/// ModuleResourceLoader::resolvePath(): `vendor/module: path` → project-relative path
pub fn module_path(res: &str) -> String {
    match res.split_once(':') {
        Some((module, path)) if module.contains('/') => format!("vendor/{}/{}", module.trim(), path.trim()),
        _ => res.to_string(),
    }
}

/// LeftAndMain::init() requirements (the `beforeExtending('onInit')` callback), then the
/// onInit extensions and the init() additions of the subclasses
pub fn init_requirements(class: &'static AdminClass, req: &AdminRequest, engine: &Engine, r: &mut Requirements) {
    r.custom_script(
        format!(
            "\n                window.ss = window.ss || {{}};\n                window.ss.config = {};\n            ",
            get_combined_client_config(req)
        ),
        None,
    );
    for js in [
        "silverstripe/admin: client/dist/js/vendor.js",
        "silverstripe/admin: client/dist/js/bundle.js",
        "silverstripe/admin: thirdparty/popper/popper.min.js",
        "silverstripe/admin: thirdparty/bootstrap/js/dist/collapse.js",
        "silverstripe/admin: thirdparty/bootstrap/js/dist/tooltip.js",
    ] {
        r.javascript(js);
    }
    r.custom_script("window.jQuery('[data-bs-toggle=tooltip]').tooltip();", Some("bootstrap.tooltip-boot"));
    r.css("silverstripe/admin: client/dist/styles/bundle.css", None);
    add_i18n_javascript("silverstripe/admin:client/lang", &req.locale, engine, r);
    add_i18n_javascript("silverstripe/admin:client/dist/moment-locales", &req.locale, engine, r);
    if session_keepalive_ping() {
        r.javascript("silverstripe/admin: client/dist/js/LeftAndMain.Ping.js");
    }
    let extra = EXTRA_REQUIREMENTS.read().unwrap();
    for js in &extra.javascript {
        r.javascript(js);
    }
    for dir in &extra.i18n {
        add_i18n_javascript(dir, &req.locale, engine, r);
    }
    for css in &extra.css {
        r.css(css, None);
    }
    drop(extra);
    // AdminController::init(): $this->extend('onInit')
    for f in ON_INIT.read().unwrap().iter() {
        f(req, engine, r);
    }
    // subclasses: parent::init() first, then their own requirements
    for c in class.ancestry() {
        if let Some(init) = c.init {
            init(req, engine, r);
        }
    }
}

/// The record of LeftAndMain::getEditForm(): what the form asks of the DataObject
pub trait EditFormRecord {
    /// The record ID.
    fn id(&self) -> i64;
    /// canView()
    fn can_view(&self) -> bool;
    /// canEdit()
    fn can_edit(&self) -> bool;
    /// canDelete()
    fn can_delete(&self) -> bool;
    /// getCMSFields()
    fn get_cms_fields(&self, r: &Renderer) -> framework::forms::field_list::FieldList;
    /// getCMSActions()
    fn get_cms_actions(&self, r: &Renderer) -> framework::forms::field_list::FieldList;
    /// the record as Form::loadDataFrom($record) reads it (field name => value)
    fn load_data(&self) -> framework::php_serialize::PhpValue;
    /// the record as a CMSPreviewable (None: not previewable)
    fn navigator_record(&self) -> Option<Rc<dyn crate::navigator::silver_stripe_navigator_item::NavigatorRecord>> {
        None
    }
    /// DataObject::getRequireSudoMode()
    fn require_sudo_mode(&self) -> bool {
        false
    }
    /// getCMSCompositeValidator() (None: no required fields)
    fn cms_composite_validator(&self) -> Option<Box<dyn framework::forms::validation::validator::Validator>> {
        None
    }
}

/// A LeftAndMain (or subclass) controller handling one request
pub struct LeftAndMain {
    /// The admin class (and its config) of the controller.
    pub class: &'static AdminClass,
    /// The request state.
    pub st: Rc<AdminRequest>,
    /// LeftAndMain::$recordID
    pub record_id: Cell<Option<i64>>,
    menu_cache: RefCell<Option<Vec<Value>>>,
    /// `LeftAndMain::$httpErrorMessage`
    pub http_error_message: RefCell<String>,
    /// RequestHandler::getAction()
    pub action: RefCell<String>,
    /// ModelAdmin::$modelTab
    pub model_tab: RefCell<Option<String>>,
    /// the named URL parameters of the matched url_rule (`$request->param()`)
    pub url_params: RefCell<Vec<(String, String)>>,
    /// a Link() override (ReportAdmin: the report's link)
    pub link_base: RefCell<Option<String>>,
    /// session values set while rendering (GridField_FormAction states)
    pub session_writes: RefCell<Vec<(String, framework::php_serialize::PhpValue)>>,
    /// session values cleared while rendering (Form::clearFormState() of a rendered form)
    pub session_clears: RefCell<Vec<String>>,
    /// the session's `FormInfo.Form_EditForm.result` at the start of the request (Form::restoreFormState() of
    /// the EditForm)
    pub edit_form_session_result: RefCell<Option<framework::php_serialize::PhpValue>>,
    /// the session's `FormInfo.Form_ImportForm.result` at the start of the request (Form::restoreFormState() of
    /// ModelAdmin's ImportForm)
    pub import_form_session_result: RefCell<Option<framework::php_serialize::PhpValue>>,
}

impl LeftAndMain {
    /// A controller of `class` for the request.
    pub fn new(class: &'static AdminClass, st: Rc<AdminRequest>) -> Rc<LeftAndMain> {
        Rc::new(LeftAndMain {
            class,
            st,
            record_id: Cell::new(None),
            menu_cache: RefCell::new(None),
            http_error_message: RefCell::new(String::new()),
            action: RefCell::new(String::new()),
            model_tab: RefCell::new(None),
            url_params: RefCell::new(vec![]),
            link_base: RefCell::new(None),
            session_writes: RefCell::new(vec![]),
            session_clears: RefCell::new(vec![]),
            edit_form_session_result: RefCell::new(None),
            import_form_session_result: RefCell::new(None),
        })
    }

    /// The controller as template data.
    pub fn value(self: &Rc<Self>) -> Value {
        Value::Obj(Rc::new(LeftAndMainRef(self.clone())))
    }

    /// Link($action)
    pub fn link(&self, action: &str) -> String {
        if let Some(base) = self.link_base.borrow().as_deref() {
            return framework::control::join_links(&[base, action]);
        }
        // ModelAdmin::Link(): the model tab is the default action
        if action.is_empty() {
            if let Some(tab) = self.model_tab.borrow().as_deref() {
                return self.class.link(&crate::model_admin::sanitise_class_name(tab));
            }
        }
        self.class.link(action)
    }

    /// LeftAndMain::MainMenu()
    pub fn main_menu(&self, engine: &Engine) -> Vec<Value> {
        if let Some(m) = self.menu_cache.borrow().as_ref() {
            return m.clone();
        }
        let Some(member) = self.st.member.as_deref() else { return vec![] };
        let mut menu = vec![];
        let link = self.link("");
        for (code, item) in CMSMenu::get_viewable_menu_items(Some(member), engine) {
            let mut linking_mode = "link";
            if item.controller == Some(self.class.class) {
                linking_mode = "current";
            } else if link.contains(&item.url) {
                if link == item.url {
                    linking_mode = "current";
                } else if item.controller.and_then(crate::admin_controller::get).is_some_and(|c| c.url_segment.unwrap_or("").is_empty()) {
                    if link == AdminRootController::admin_url("") {
                        linking_mode = "current";
                    }
                } else {
                    linking_mode = "current";
                }
            }
            let controller = item.controller.and_then(crate::admin_controller::get);
            let title = match controller {
                Some(c) => menu_title(c, engine, true),
                None => item.title.clone(),
            };
            // LeftAndMain::menu_icon_for_class() needs `menu_icon`, which no installed module sets
            let icon_class = match controller {
                Some(c) => c.menu_icon_class.map(str::to_string),
                None => item.icon_class.clone(),
            };
            menu.push(
                ArrayData::new([
                    ("AttributesHTML", Value::html(item.get_attributes_html())),
                    ("Title", Value::text(title)),
                    ("Code", Value::text(code.as_str())),
                    ("Icon", Value::text(code.to_ascii_lowercase())),
                    ("IconClass", icon_class.map(Value::text).unwrap_or(Value::text(""))),
                    ("HasCSSIcon", Value::Bool(false)),
                    ("Link", Value::text(item.url.as_str())),
                    ("LinkingMode", Value::text(linking_mode)),
                ])
                .value(),
            );
        }
        *self.menu_cache.borrow_mut() = Some(menu.clone());
        menu
    }

    /// LeftAndMain::Title()
    pub fn title(&self, engine: &Engine) -> String {
        match self.section_title(engine) {
            Some(s) if !s.is_empty() => format!("{} - {s}", application_name()),
            _ => application_name().to_string(),
        }
    }

    /// LeftAndMain::SectionTitle()
    pub fn section_title(&self, engine: &Engine) -> Option<String> {
        let title = menu_title(self.class, engine, true);
        if !title.is_empty() {
            return Some(title);
        }
        None
    }

    /// LeftAndMain::currentRecordID()
    /// `$request->param($name)`
    pub fn param(&self, name: &str) -> Option<String> {
        self.url_params.borrow().iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
    }

    /// currentRecordID(): the record ID from the URL or the `ID` / `CMSMainCurrentRecordID` request vars.
    pub fn current_record_id(&self) -> Option<i64> {
        if let Some(id) = self.record_id.get() {
            return Some(id);
        }
        let q = framework::control::parse_query(self.st.req.query.as_deref().unwrap_or(""));
        for name in ["ID", "CMSMainCurrentRecordID"] {
            if let Some(id) = q.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.parse::<i64>().ok()) {
                // requestVar('ID') "0" is falsy in PHP
                if id == 0 {
                    continue;
                }
                return Some(id);
            }
        }
        None
    }

    /// SSViewer::get_templates_by_class(static::class, $suffix, LeftAndMain::class)
    pub fn get_templates_with_suffix(&self, suffix: &str) -> Vec<(String, Option<&'static str>)> {
        templates_by_class(self.class, suffix, LEFT_AND_MAIN)
    }

    /// ModelData::CSSClasses(Controller::class) / BaseCSSClasses()
    pub fn base_css_classes(&self) -> String {
        for c in self.class.ancestry().iter().rev() {
            if let Some(f) = c.base_css_classes {
                return f(self.class);
            }
        }
        self.class.ancestry().iter().rev().map(|c| c.short_name()).collect::<Vec<_>>().join(" ")
    }

    /// LeftAndMain::EmptyForm()
    pub fn empty_form(self: &Rc<Self>) -> Form {
        let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_EditForm", &self.link("EditForm"), vec![], vec![]);
        form.fields.push(Rc::new(FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&self.st.security_id), "Form_EditForm")));
        form.add_extra_class("cms-edit-form");
        form.add_extra_class("root-form");
        form.template = Some(self.get_templates_with_suffix("_EditForm"));
        form.set_attribute("data-pjax-fragment", "CurrentForm");
        form.controller = Some(self.value());
        form
    }

    /// EmptyForm() as a framework Form (the form schema of a missing record); CMSMain::getEditForm() puts its
    /// "doesn't exist" label in it
    pub fn empty_framework_form(self: &Rc<Self>, r: &Renderer) -> Rc<framework::forms::form::Form> {
        use framework::forms::form::{Form as FwForm, SecurityToken};
        let form = FwForm::new(&[], "EditForm", None, None, None, Some(SecurityToken { name: "SecurityID".into(), value: self.st.security_id.clone() }));
        form.set_controller_link(Some(&self.link("")));
        form.set_html_id("Form_EditForm");
        form.add_extra_class("cms-edit-form");
        form.add_extra_class("root-form");
        form.set_templates(self.get_templates_with_suffix("_EditForm"));
        form.set_attribute("data-pjax-fragment", "CurrentForm");
        if self.class.ancestry().iter().any(|c| c.class == "SilverStripe\\CMS\\Controllers\\CMSMain") {
            let title = r.engine.translate("SilverStripe\\CMS\\Controllers\\CMSMain.RECORDNOTEXISTS", "This record doesn't exist");
            let label = framework::forms::label_field::LabelField::new("RecordDoesntExistLabel", Some(framework::php_serialize::PhpValue::Str(title)));
            form.set_fields(framework::forms::field_list::FieldList::new(vec![framework::forms::form_field::rc(label)]));
        }
        form.set_controller_value(self.value());
        form
    }

    /// getEditForm(): the class override, else EmptyForm() (no record)
    pub fn get_edit_form(self: &Rc<Self>, r: &Renderer) -> Form {
        for c in self.class.ancestry().iter().rev() {
            if let Some(f) = c.edit_form {
                return f(self, r);
            }
        }
        self.empty_form()
    }

    /// The SilverStripeNavigator of a CMSPreviewable record, read in the CMS
    pub fn navigator_for(self: &Rc<Self>, record: Rc<dyn crate::navigator::silver_stripe_navigator_item::NavigatorRecord>) -> crate::navigator::silver_stripe_navigator::SilverStripeNavigator {
        crate::navigator::silver_stripe_navigator::SilverStripeNavigator::new(
            record,
            crate::navigator::silver_stripe_navigator_item::NavigatorContext { stage: Some(self.st.store.stage), archived_date: None, in_admin: true },
        )
    }

    /// LeftAndMain::getEditForm($record) of an existing record (the canView() permission failure is the caller's)
    pub fn get_edit_form_for_record(
        self: &Rc<Self>,
        record: &dyn EditFormRecord,
        fields: Option<framework::forms::field_list::FieldList>,
        model_has_hierarchy: bool,
        r: &Renderer,
    ) -> Rc<framework::forms::form::Form> {
        use framework::forms::form::{Form as FwForm, SecurityToken, MERGE_AS_INTERNAL_VALUE};
        use framework::forms::form_field::{rc, FormFieldTrait};
        use framework::forms::form_action::FormAction;
        use framework::forms::hidden_field::HiddenField;
        use framework::forms::literal_field::LiteralField;
        let e = r.engine;
        let fields = fields.unwrap_or_else(|| record.get_cms_fields(r));

        // Add hidden fields which are required for saving the record
        // and loading the UI state
        if fields.data_field_by_name("ClassName").is_none() {
            fields.push(rc(HiddenField::new("ClassName", None, framework::php_serialize::PhpValue::Null)));
        }
        if model_has_hierarchy && fields.data_field_by_name("ParentID").is_none() {
            fields.push(rc(HiddenField::new("ParentID", None, framework::php_serialize::PhpValue::Null)));
        }

        // Added in-line to the form, but plucked into different view by frontend scripts.
        let navigator = record.navigator_record();
        if let Some(nav) = &navigator {
            let html = self.get_silver_stripe_navigator(&self.navigator_for(nav.clone()), r);
            fields.push(rc(LiteralField::new("SilverStripeNavigator", &html)));
        }

        let actions = record.get_cms_actions(r);
        // add default actions if none are defined
        if actions.count() == 0 {
            if record.can_edit() {
                let mut save = FormAction::new("save", &e.translate(&format!("{LEFT_AND_MAIN}.SAVE"), "Save"));
                save.base_mut().add_extra_class("btn btn-primary");
                save.icon = Some("add-circle".into());
                actions.push(rc(save));
            }
            if record.can_delete() {
                let mut delete = FormAction::new("delete", &e.translate(&format!("{LEFT_AND_MAIN}.DELETE"), "Delete"));
                delete.base_mut().add_extra_class("btn btn-secondary");
                actions.push(rc(delete));
            }
        }
        actions.push(rc(crate::forms::unsaved_changes_indicator::UnsavedChangesIndicator::new()));

        let form = FwForm::new(
            &[],
            "EditForm",
            Some(fields),
            Some(actions),
            None,
            Some(SecurityToken { name: "SecurityID".into(), value: self.st.security_id.clone() }),
        );
        form.set_controller_link(Some(&self.link("")));
        form.set_html_id("Form_EditForm");
        form.add_extra_class("cms-edit-form");
        form.load_data_from(&record.load_data(), MERGE_AS_INTERNAL_VALUE, &[]);
        // Form::__construct(): restoreFormState() – the session's form message; a rendered form (forTemplate()
        // clears the form state) is the page of a GET request, a submission writes its own state
        let restored = self.edit_form_session_result.borrow().as_ref().and_then(|v| framework::forms::validation::ValidationResult::parse(&v.to_php_string()));
        if let Some(result) = restored {
            form.load_messages_from(&result);
            if !self.st.http.is_post() {
                self.session_clears.borrow_mut().extend(["FormInfo.Form_EditForm.result".to_string(), "FormInfo.Form_EditForm.data".to_string()]);
            }
        }
        form.set_templates(self.get_templates_with_suffix("_EditForm"));
        form.set_attribute("data-pjax-fragment", "CurrentForm");
        // setValidationResponseCallback(): the CurrentForm / ValidationResult response of a failed save is the
        // saving side's

        // Announce the capability so the frontend can decide whether to allow preview or not.
        if navigator.is_some() {
            form.add_extra_class("cms-previewable");
        }
        form.add_extra_class("fill-height");
        // setValidator($record->getCMSCompositeValidator())
        if let Some(validator) = record.cms_composite_validator() {
            form.set_validator(Some(validator));
        }

        // Check if this form is readonly
        if !record.can_edit() {
            form.set_fields(form.fields().make_readonly());
        }

        // Check if the the record is a DataObject and if that DataObject requires sudo mode
        // If so then require sudo mode for the edit form
        if record.require_sudo_mode() {
            form.require_sudo_mode(true, self.st.sudo_mode_active);
        }
        form.set_controller_value(self.value());
        form
    }

    /// getEditForm() of a class building a framework Form for its current record
    pub fn get_record_edit_form(self: &Rc<Self>, r: &Renderer) -> Option<Rc<framework::forms::form::Form>> {
        for c in self.class.ancestry().iter().rev() {
            if let Some(f) = c.record_edit_form {
                return f(self, r);
            }
        }
        None
    }

    /// getEditForm() rendered (forTemplate())
    pub fn edit_form_html(self: &Rc<Self>, r: &Renderer) -> String {
        match self.get_record_edit_form(r) {
            Some(f) => f.for_template(r),
            None => FormRef(Rc::new(self.get_edit_form(r))).for_template(r),
        }
    }

    /// getSilverStripeNavigator($record): the navigator rendered with `<Class>_SilverStripeNavigator`
    pub fn get_silver_stripe_navigator(self: &Rc<Self>, navigator: &crate::navigator::silver_stripe_navigator::SilverStripeNavigator, r: &Renderer) -> String {
        match r.engine.find_template_typed(&self.get_templates_with_suffix("_SilverStripeNavigator"), None) {
            Some(t) => r.render_template(&t, navigator.value(r.engine), HashMap::new()),
            None => String::new(),
        }
    }

    /// The PjaxResponseNegotiator callbacks of getResponseNegotiator() (class overrides first)
    pub fn pjax_fragment(self: &Rc<Self>, fragment: &str, r: &Renderer) -> Option<Json> {
        for c in self.class.ancestry().iter().rev() {
            if let Some(f) = c.pjax {
                if let Some(res) = f(self, fragment, r) {
                    return Some(res);
                }
            }
        }
        let html = Json::Str;
        Some(match fragment {
            "CurrentForm" => html(self.edit_form_html(r)),
            "Content" => html(self.render_with(&self.get_templates_with_suffix("_Content"), r, HashMap::new()).unwrap_or_default()),
            "Breadcrumbs" => html(
                self.render_with(&[("SilverStripe\\Admin\\CMSBreadcrumbs".to_string(), Some("Includes"))], r, HashMap::new()).unwrap_or_default(),
            ),
            "ValidationResult" => Json::Str(framework::control::pjax_response_negotiator::prepare_data_for_pjax(&Json::Map(vec![
                ("isValid".into(), Json::Bool(true)),
                ("messages".into(), Json::List(vec![])),
            ]))),
            _ => return None,
        })
    }

    /// renderWith() of the first template found among `templates`
    pub fn render_with(self: &Rc<Self>, templates: &[(String, Option<&'static str>)], r: &Renderer, overlay: HashMap<String, Value>) -> Option<String> {
        let t = r.engine.find_template_typed(templates, None)?;
        Some(r.render_template(&t, self.value(), overlay))
    }

    /// LeftAndMain::getHelpLinks()
    fn help_links(&self, engine: &Engine) -> Value {
        Value::List(Rc::new(
            help_links()
                .iter()
                .map(|(k, url)| {
                    let key = k.replace(' ', "");
                    ArrayData::new([("Title", Value::text(engine.translate(&format!("{LEFT_AND_MAIN}.{key}"), k))), ("URL", Value::text(url.clone()))])
                        .value()
                })
                .collect(),
        ))
    }

    /// LeftAndMain::CMSVersionNumber()
    fn cms_version_number(&self, engine: &Engine) -> String {
        let vp = VersionProvider { base_path: &engine.base_path };
        let module = vp.get_modules()[0].0;
        let version = vp.get_module_version(module);
        if version.is_empty() {
            return String::new();
        }
        let re = regex::Regex::new(r"^([0-9]+)\.([0-9]+)").unwrap();
        match re.captures(&version) {
            Some(c) => format!("{}.{}", &c[1], &c[2]),
            None => version,
        }
    }

    /// LeftAndMain::LogoutURL(): Security::logout_url() + `?BackURL=admin`
    fn logout_url(&self) -> String {
        let logout = format!("/Security/logout?SecurityID={}", self.st.security_id);
        join_links(&[&logout, &format!("?BackURL={}", framework::control::urlencode(&AdminRootController::admin_url("")))])
    }
}

/// SSViewer::get_templates_by_class() for an admin class, stopping at `base`
pub fn templates_by_class(class: &'static AdminClass, suffix: &str, base: &str) -> Vec<(String, Option<&'static str>)> {
    let mut out = vec![];
    let re = regex::Regex::new(r"(?i)^(.+?[^\\])_?Controller$").unwrap();
    for c in class.ancestry().iter().rev() {
        let t = format!("{}{suffix}", c.class);
        out.push((t.clone(), None));
        out.push((t, Some("Includes")));
        if let Some(m) = re.captures(c.class) {
            out.push((format!("{}{suffix}", &m[1]), None));
        }
        if c.class == base {
            break;
        }
    }
    out
}

/// DBLocale – `$Locale.RFC1766`
struct LocaleField(String);

impl ViewData for LocaleField {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "rfc1766" => Some(Value::text(self.0.replace('_', "-"))),
            _ => None,
        }
    }

    fn for_template(&self, _r: &Renderer) -> String {
        self.0.clone()
    }
}

/// The controller as template scope
pub struct LeftAndMainRef(pub Rc<LeftAndMain>);

impl ViewData for LeftAndMainRef {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let c = &self.0;
        for k in c.class.ancestry().iter().rev() {
            if let Some(f) = k.lookup {
                if let Some(v) = f(c, name, args, r) {
                    return Some(v);
                }
            }
        }
        let engine = r.engine;
        Some(match name {
            "title" => Value::text(c.title(engine)),
            "sectiontitle" => c.section_title(engine).map(Value::text).unwrap_or(Value::Null),
            "locale" => Value::Obj(Rc::new(LocaleField(c.st.locale.clone()))),
            "menu" => Value::html(c.render_with(&c.get_templates_with_suffix("_Menu"), r, HashMap::new()).unwrap_or_default()),
            "content" => Value::html(c.render_with(&c.get_templates_with_suffix("_Content"), r, HashMap::new()).unwrap_or_default()),
            "previewpanel" => {
                let base = c.class.ancestry().iter().rev().find_map(|k| k.preview_panel_base).unwrap_or(LEFT_AND_MAIN);
                match c.render_with(&templates_by_class(c.class, "_PreviewPanel", base), r, HashMap::new()) {
                    Some(h) => Value::html(h),
                    None => Value::Null,
                }
            }
            "tools" => match c.render_with(&c.get_templates_with_suffix("_Tools"), r, HashMap::new()) {
                Some(h) => Value::html(h),
                None => Value::Bool(false),
            },
            "editformtools" => match c.render_with(&c.get_templates_with_suffix("_EditFormTools"), r, HashMap::new()) {
                Some(h) => Value::html(h),
                None => Value::Bool(false),
            },
            "mainmenu" => Value::List(Rc::new(c.main_menu(engine))),
            "menucurrentitem" => c
                .main_menu(engine)
                .into_iter()
                .find(|m| m.call("linkingmode", &[], r).is_some_and(|v| v.raw(r) == "current"))
                .unwrap_or(Value::Null),
            "editform" | "geteditform" => match c.get_record_edit_form(r) {
                Some(f) => Value::Obj(Rc::new(framework::forms::form::FormView(f))),
                None => Value::Obj(Rc::new(FormRef(Rc::new(c.get_edit_form(r))))),
            },
            "emptyform" => Value::Obj(Rc::new(FormRef(Rc::new(c.empty_form())))),
            "breadcrumbs" => Value::List(Rc::new(vec![
                ArrayData::new([("Title", Value::text(menu_title(c.class, engine, true))), ("Link", Value::text(c.link("")))]).value(),
            ])),
            "currentrecordid" => c.current_record_id().map(Value::Int).unwrap_or(Value::Null),
            "currentrecord" => Value::Null,
            "linkpreview" | "showswitchview" => Value::Bool(false),
            "siteconfig" => match *SITE_CONFIG.read().unwrap() {
                Some(f) => f(&c.st.store),
                None => Value::Null,
            },
            "applicationname" | "getapplicationname" => Value::text(application_name()),
            "applicationlink" => Value::text(APPLICATION_LINK),
            "logouturl" => Value::text(c.logout_url()),
            "helplinks" | "gethelplinks" => c.help_links(engine),
            "cmsversion" => Value::text(VersionProvider { base_path: &engine.base_path }.get_version()),
            "cmsversionnumber" => Value::text(c.cms_version_number(engine)),
            "basecssclasses" => Value::text(c.base_css_classes()),
            "link" => Value::text(c.link(&args.first().map(|a| a.raw(r)).unwrap_or_default())),
            "httperrormessage" | "gethttperrormessage" => Value::text(c.http_error_message.borrow().clone()),
            _ => return None,
        })
    }
}

/// Methods of LeftAndMain that FormSchemaController::schema() finds (`get{Name}` or `{Name}`)
/// but which are not allowed actions
const NON_ACTION_METHODS: &[&str] = &[
    "EmptyForm", "Menu", "Content", "PreviewPanel", "Breadcrumbs", "Tools", "EditFormTools", "MainMenu", "MenuCurrentItem",
    "Title", "SectionTitle", "SiteConfig", "LinkPreview", "CMSVersion", "CMSVersionNumber", "SwitchView", "ShowSwitchView",
    "ApplicationLink", "ApplicationName", "HelpLinks", "LogoutURL", "BaseCSSClasses", "Locale", "Record", "ModelClass",
    "NewItem", "ResponseNegotiator", "TemplatesWithSuffix", "SilverStripeNavigator", "VersionProvider", "HttpErrorMessage",
    "ClientConfig", "CombinedClientConfig", "FormSchema", "SchemaResponse", "RequiredPermissions",
];

/// FormSchemaController::schema() method lookup for a LeftAndMain: `None` = no such method,
/// `Some(allowed)` otherwise
pub fn has_form(class: &'static AdminClass, name: &str) -> Option<bool> {
    if ["EditForm", "BatchActionsForm"].iter().any(|f| f.eq_ignore_ascii_case(name)) {
        return Some(class.allows_action(name));
    }
    if NON_ACTION_METHODS.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        return Some(false);
    }
    if class.ancestry().iter().any(|c| c.form_methods.iter().any(|f| f.eq_ignore_ascii_case(name))) {
        return Some(class.allows_action(name));
    }
    None
}

/// LeftAndMain::providePermissions(): CMS_ACCESS_LeftAndMain and the sections of the ModelAdmin and
/// SingleRecordAdmin subclasses
pub fn provide_permissions(e: &Engine) -> Vec<PermissionDef> {
    let category = e.t(&format!("{LEFT_AND_MAIN}.CMS_ACCESS_CATEGORY"), "CMS Access", &[]);
    let mut perms = vec![PermissionDef::new(
        "CMS_ACCESS_LeftAndMain",
        e.t(&format!("{LEFT_AND_MAIN}.ACCESSALLINTERFACES"), "Access to all CMS sections", &[]),
        category.clone(),
        Some(e.t(&format!("{LEFT_AND_MAIN}.ACCESSALLINTERFACESHELP"), "Overrules more specific access settings.", &[])),
        -100,
    )];
    // Add any custom ModelAdmin or SingleRecordAdmin subclasses.
    let classes = crate::admin_controller::subclasses_for(crate::model_admin::MODEL_ADMIN)
        .into_iter()
        .filter(|c| c.class != crate::model_admin::MODEL_ADMIN)
        .chain(
            crate::admin_controller::subclasses_for(crate::single_record_admin::SINGLE_RECORD_ADMIN)
                .into_iter()
                .filter(|c| c.class != crate::single_record_admin::SINGLE_RECORD_ADMIN),
        );
    for class in classes {
        if class.skip_permission_generation {
            continue;
        }
        // Check if modeladmin has explicit required_permission_codes option.
        let Some(codes) = class.get_required_permissions() else { continue };
        // Get first permission if multiple specified
        let Some(code) = codes.first() else { continue };
        let title = menu_title(class, e, true);
        let def = PermissionDef::new(code, e.t(&format!("{LEFT_AND_MAIN}.ACCESS"), "Access to '{title}' section", &[("title", title)]), category.clone(), None, 0);
        match perms.iter_mut().find(|p| p.code == *code) {
            Some(p) => *p = def,
            None => perms.push(def),
        }
    }
    perms
}

/// `"CMS_ACCESS_<Class>"` of a section's own providePermissions() (AssetAdmin, ReportAdmin, CMSMain)
pub fn section_permission(e: &Engine, class: &AdminClass, code: &str, help: Option<String>, sort: i64) -> PermissionDef {
    PermissionDef::new(
        code,
        e.t(&format!("{LEFT_AND_MAIN}.ACCESS"), "Access to '{title}' section", &[("title", menu_title(class, e, true))]),
        e.t(&format!("{LEFT_AND_MAIN}.CMS_ACCESS_CATEGORY"), "CMS Access", &[]),
        help,
        sort,
    )
}
