//! `SilverStripe\Admin\Forms\DependentCompositeField` – a field that shows its child fields and updates them by
//! dependency callbacks when the value of another child changes (react forms only, `@internal` in SS6).
//!
//! The field manages its children itself ([`ChildFieldManager`]), so the form's data fields, field states and
//! `field/<child>` requests reach the children. The react component posts a changed value to
//! `field/<name>/getUpdatedChildrenSchema`; the change is kept in the session, so later requests under the form
//! (a child field's own AJAX request) build the children in the same state.
//!
//! PHP exceptions are `Err(message)` of the constructor and the setters (InvalidArgumentException) and a panic
//! with the message when a callback returns a wrong field (LogicException).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use framework::control::session::Session;
use framework::control::request::HttpRequest;
use framework::control::Response;
use framework::forms::child_field_manager::ChildFieldManager;
use framework::forms::composite_field::COMPOSITE_FIELD;
use framework::forms::confirmed_password_field::CONFIRMED_PASSWORD_FIELD;
use framework::forms::form::Form;
use framework::forms::form_request_handler::FormRequestHandler;
use framework::forms::form_field::{self, FieldRc, FormField, FormFieldTrait};
use framework::forms::money_field::MONEY_FIELD;
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::Renderer;
use framework::view::value::Value;
use md5::{Digest, Md5};

/// The PHP class name of DependentCompositeField.
pub const DEPENDENT_COMPOSITE_FIELD: &str = "SilverStripe\\Admin\\Forms\\DependentCompositeField";
const ANCESTRY: &[&str] = &[DEPENDENT_COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `private static array $disallowed_field_types`
pub const DISALLOWED_FIELD_TYPES: &[&str] = &[COMPOSITE_FIELD, CONFIRMED_PASSWORD_FIELD, DEPENDENT_COMPOSITE_FIELD, MONEY_FIELD];

/// `private static array $allowed_actions`
pub const ALLOWED_ACTIONS: &[&str] = &["getUpdatedChildrenSchema"];

/// `callable(array<string,FormField> $dependencyFields, FormField $originalField): ?FormField`
pub type DependencyCallback = Rc<dyn Fn(&[(String, FieldRc)], &FieldRc) -> Option<FieldRc>>;

/// one entry of `$dependencyCallbacks`: `['fields' => [...], 'callback' => ...]`
#[derive(Clone)]
pub struct Dependency {
    /// The names of the fields the callback depends on.
    pub fields: Vec<String>,
    /// Builds the replacement field from the dependency fields.
    pub callback: DependencyCallback,
}

/// The request getChildren() reads the session of (`getRequestForSession()`): its URL and the session value
/// data of its session (a copy of `$session->getAll()`).
#[derive(Clone)]
pub struct SessionRequest {
    /// `$request->getURL()` (relative, no leading slash)
    pub url: String,
    /// The session data of the request.
    pub session: PhpValue,
}

impl SessionRequest {
    /// Captures the URL and a copy of the session data.
    pub fn new(url: &str, session: &Session) -> SessionRequest {
        SessionRequest { url: url.trim_start_matches('/').to_string(), session: session.get_all().clone() }
    }
}

/// `SilverStripe\Admin\Forms\DependentCompositeField`: a composite field whose children are rebuilt from the values of other fields.
pub struct DependentCompositeField {
    /// The FormField base.
    pub form_field: FormField,
    /// FieldSetTrait
    pub tag: String,
    /// `$legend` (FieldSetTrait).
    pub legend: Option<String>,
    /// `$children` (name → field, in order)
    children: RefCell<Vec<(String, FieldRc)>>,
    children_are_cached: Cell<bool>,
    dependency_callbacks: Vec<(String, Dependency)>,
    session_prefix: String,
    /// `$this->getRequest()` once the field handles a request
    request: RefCell<Option<SessionRequest>>,
    /// `Injector::inst()->get(HTTPRequest::class)` – the current request of the application
    current_request: RefCell<Option<SessionRequest>>,
}

impl DependentCompositeField {
    /// __construct($name, $sessionPrefix, $children, $dependencyCallbacks = [])
    pub fn new(name: &str, session_prefix: &str, children: Vec<FieldRc>, dependency_callbacks: Vec<(String, Dependency)>) -> Result<DependentCompositeField, String> {
        let mut form_field = FormField::new(name, Some(PhpValue::Bool(false)));
        form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL_CUSTOM.into());
        form_field.schema_component = Some("DependentCompositeField".into());
        let mut field = DependentCompositeField {
            form_field,
            tag: "div".into(),
            legend: None,
            children: RefCell::new(vec![]),
            children_are_cached: Cell::new(false),
            dependency_callbacks: vec![],
            session_prefix: session_prefix.into(),
            request: RefCell::new(None),
            current_request: RefCell::new(None),
        };
        field.set_children(children)?;
        if !dependency_callbacks.is_empty() {
            field.set_dependency_callbacks(dependency_callbacks)?;
        }
        Ok(field)
    }

    /// getDependencyCallbacks()
    pub fn get_dependency_callbacks(&self) -> &[(String, Dependency)] {
        &self.dependency_callbacks
    }

    /// setDependencyCallbacks()
    pub fn set_dependency_callbacks(&mut self, dependency_callbacks: Vec<(String, Dependency)>) -> Result<(), String> {
        self.dependency_callbacks = vec![];
        for (dependant, data) in dependency_callbacks {
            self.add_dependency_callback(&dependant, data.fields, data.callback)?;
        }
        Ok(())
    }

    /// addDependencyCallback()
    pub fn add_dependency_callback(&mut self, dependant: &str, dependency_field_names: Vec<String>, callback: DependencyCallback) -> Result<(), String> {
        if dependant.is_empty() || dependant == "0" {
            return Err("Must provide a dependant field name".into());
        }
        if dependency_field_names.is_empty() {
            return Err(format!("Must provide an array of dependency field names for dependant {dependant}"));
        }
        let order: Vec<String> = self.children.borrow().iter().map(|(n, _)| n.clone()).collect();
        let pos = |n: &str| order.iter().position(|x| x == n);
        if pos(dependant).is_none() {
            return Err(format!("No field named {dependant} for dependant field"));
        }
        for dependency in &dependency_field_names {
            if dependant == dependency {
                return Err(format!("Field {dependant} must not depend on itself"));
            }
            if pos(dependency).is_none() {
                return Err(format!("No field named {dependency} for dependency field"));
            }
            if pos(dependant) < pos(dependency) {
                return Err(format!("Dependant field {dependant} must be after its dependency {dependency}"));
            }
        }
        let entry = Dependency { fields: dependency_field_names, callback };
        match self.dependency_callbacks.iter_mut().find(|(n, _)| n == dependant) {
            Some((_, d)) => *d = entry,
            None => self.dependency_callbacks.push((dependant.to_string(), entry)),
        }
        self.children_are_cached.set(false);
        Ok(())
    }

    /// getSessionPrefix()
    pub fn get_session_prefix(&self) -> &str {
        &self.session_prefix
    }

    /// setSessionPrefix()
    pub fn set_session_prefix(&mut self, prefix: &str) {
        self.session_prefix = prefix.into();
    }

    /// setTag() (FieldSetTrait)
    pub fn set_tag(&mut self, tag: &str) {
        self.tag = tag.into();
    }

    /// setLegend() (FieldSetTrait)
    pub fn set_legend(&mut self, legend: Option<&str>) {
        self.legend = legend.map(str::to_string);
    }

    /// `$this->setRequest($request)` – the field handles a request (RequestHandler::handleRequest)
    pub fn set_request(&self, request: Option<SessionRequest>) {
        *self.request.borrow_mut() = request;
    }

    /// the application's current request (`Injector::inst()->get(HTTPRequest::class)`)
    pub fn set_current_request(&self, request: Option<SessionRequest>) {
        *self.current_request.borrow_mut() = request;
    }

    /// setChildren() (private: only the constructor and `__clone`)
    fn set_children(&mut self, children: Vec<FieldRc>) -> Result<(), String> {
        if children.is_empty() {
            return Err("$children must not be empty as this cannot be set after instantiation.".into());
        }
        let mut list: Vec<(String, FieldRc)> = vec![];
        for child in children {
            let name = child.borrow().get_name();
            for disallowed in DISALLOWED_FIELD_TYPES {
                if child.borrow().as_dyn().is_a(disallowed) {
                    return Err(format!("The child field named {name} must not be an instance of {disallowed}"));
                }
            }
            if list.iter().any(|(n, _)| *n == name) {
                return Err(format!("The child field named {name} appeared twice."));
            }
            child.borrow_mut().set_form(self.form_field.form.clone());
            list.push((name, child));
        }
        *self.children.borrow_mut() = list;
        Ok(())
    }

    /// getChildren(): the children updated by the dependency callbacks (cached once the form is set)
    pub fn get_children(&self) -> Vec<(String, FieldRc)> {
        let mut children = self.children.borrow().clone();
        if self.children_are_cached.get() {
            return children;
        }
        let form = self.form_field.get_form();
        let base_url = form.as_ref().and_then(|f| form_action(f));
        let request = self.get_request_for_session();
        if let (Some(base), Some(request)) = (&base_url, &request) {
            if request.url.starts_with(&framework::control::make_relative(base)) {
                let session_data = request.session.get(&self.get_session_name()).cloned().filter(|v| !v.is_null());
                if let Some(data) = session_data.filter(|d| !d.is_empty()) {
                    let values = data.get("origValues").cloned().unwrap_or(PhpValue::Null);
                    for (name, child) in &children {
                        if let Some(v) = values.get(name) {
                            child.borrow_mut().set_submitted_value(v.clone());
                        }
                    }
                    self.update_dependant_fields(&mut children, &values);
                    let field_name = data.get("fieldName").map(php_key).unwrap_or_default();
                    let new_value = data.get("newValue").cloned().unwrap_or(PhpValue::Null);
                    match children.iter().find(|(n, _)| *n == field_name) {
                        Some((_, child)) => child.borrow_mut().set_submitted_value(new_value),
                        // `$children[$name]->setSubmittedValue()` on null
                        None => panic!("Error: Call to a member function setSubmittedValue() on null"),
                    }
                }
            }
        }
        self.update_dependant_fields(&mut children, &PhpValue::arr());
        if base_url.is_some() {
            *self.children.borrow_mut() = children.clone();
            self.children_are_cached.set(true);
        }
        children
    }

    /// updateDependantFields(&$children, $values)
    fn update_dependant_fields(&self, children: &mut [(String, FieldRc)], values: &PhpValue) {
        for i in 0..children.len() {
            let (field_name, original) = children[i].clone();
            let Some((_, dependency)) = self.dependency_callbacks.iter().find(|(n, _)| *n == field_name) else { continue };
            let dependency_fields: Vec<(String, FieldRc)> = dependency
                .fields
                .iter()
                .map(|n| {
                    let f = children.iter().find(|(c, _)| c == n).map(|(_, f)| f.clone()).expect("dependency field");
                    (n.clone(), f)
                })
                .collect();
            if let Some(new_dependant) = self.get_updated_dependant_field(&dependency.callback, &original, &dependency_fields) {
                if values.get(&field_name).is_some_and(|v| !v.is_empty()) {
                    let value = original.borrow().data_value();
                    new_dependant.borrow_mut().set_submitted_value(value);
                }
                children[i].1 = new_dependant;
            }
        }
    }

    /// getUpdatedDependantField(): the new field of a callback (None keeps the original)
    fn get_updated_dependant_field(&self, callback: &DependencyCallback, original: &FieldRc, dependency_fields: &[(String, FieldRc)]) -> Option<FieldRc> {
        let new_dependant = callback(dependency_fields, original)?;
        if Rc::ptr_eq(&new_dependant, original) {
            return None;
        }
        let name = original.borrow().get_name();
        for disallowed in DISALLOWED_FIELD_TYPES {
            if new_dependant.borrow().as_dyn().is_a(disallowed) {
                panic!("LogicException: The child field named {name} must not be an instance of {disallowed}.");
            }
        }
        let new_name = new_dependant.borrow().get_name();
        if new_name != name {
            panic!("LogicException: Return from callback for {name} must have the same name as the field it is replacing. Got {new_name} instead");
        }
        if self.form_field.readonly {
            new_dependant.borrow_mut().set_readonly(true);
        }
        if self.form_field.disabled {
            new_dependant.borrow_mut().set_disabled(true);
        }
        new_dependant.borrow_mut().set_form(self.form_field.form.clone());
        Some(new_dependant)
    }

    /// getRequestForSession(): the field's own request, else the current one
    fn get_request_for_session(&self) -> Option<SessionRequest> {
        self.request.borrow().clone().or_else(|| self.current_request.borrow().clone())
    }

    /// getSessionName(): `<prefix>_<ID>_<md5 of the child names>`
    pub fn get_session_name(&self) -> String {
        let names: Vec<String> = self.children.borrow().iter().map(|(n, _)| n.clone()).collect();
        let hash: String = Md5::digest(names.join("_").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        format!("{}_{}_{hash}", self.session_prefix, self.id())
    }

    /// getUpdatedChildrenSchema($request): the schema and state of the children after a value change
    pub fn get_updated_children_schema(&self, req: &HttpRequest, session: &mut Session) -> Response {
        let json = |status: u16, body: String| Response { status, headers: vec![("content-type", "application/json".into())], body };
        let vars = req.request_vars_array();
        let values = vars.get("origValues").cloned().unwrap_or(PhpValue::Null);
        if !is_associative(&values) {
            return json(400, r#"{"message":"Invalid or missing origValues"}"#.into());
        }
        let updated = vars.get("fieldName").cloned().unwrap_or(PhpValue::Null);
        let updated_name = match &updated {
            PhpValue::Str(s) if !s.is_empty() && s != "0" && self.children.borrow().iter().any(|(n, _)| n == s) => s.clone(),
            _ => return json(400, r#"{"message":"Invalid or missing fieldName"}"#.into()),
        };
        let new_value = vars.get("newValue").cloned().unwrap_or(PhpValue::Null);
        let data = PhpValue::assoc(vec![("origValues", values), ("fieldName", PhpValue::Str(updated_name)), ("newValue", new_value)]);
        let session_name = self.get_session_name();
        session.set(&session_name, data);
        // the field's request reads the session just written
        self.set_request(Some(SessionRequest::new(&req.path, session)));
        self.children_are_cached.set(false);
        let mut schema = vec![];
        let mut state = vec![];
        for (_, child) in self.get_children() {
            let c = child.borrow();
            schema.push(c.as_dyn().get_schema_data());
            state.push(c.as_dyn().get_schema_state());
        }
        let body = PhpValue::assoc(vec![
            ("schema", PhpValue::list(schema)),
            ("state", PhpValue::assoc(vec![("fields", PhpValue::list(state))])),
        ]);
        json(200, body.json_encode())
    }

    /// `__clone()`: the (current) children cloned
    fn clone_inner(&self) -> DependentCompositeField {
        let children: Vec<(String, FieldRc)> =
            self.children.borrow().iter().map(|(n, c)| (n.clone(), c.borrow().clone_field())).collect();
        let field = DependentCompositeField {
            form_field: self.form_field.clone(),
            tag: self.tag.clone(),
            legend: self.legend.clone(),
            children: RefCell::new(vec![]),
            children_are_cached: Cell::new(self.children_are_cached.get()),
            dependency_callbacks: self.dependency_callbacks.clone(),
            session_prefix: self.session_prefix.clone(),
            request: RefCell::new(self.request.borrow().clone()),
            current_request: RefCell::new(self.current_request.borrow().clone()),
        };
        // setChildren(): the clones get the form of the field
        for (_, c) in &children {
            c.borrow_mut().set_form(field.form_field.form.clone());
        }
        *field.children.borrow_mut() = children;
        field
    }
}

/// `$form?->FormAction()`: null for a form without a form action and without a controller
/// (FormRequestHandler::Link() of a form without controller)
fn form_action(form: &Form) -> Option<String> {
    let action = form.form_action();
    if form.get_controller_link().is_none() && Some(&action) == FormRequestHandler::link_for(form, None).as_ref() {
        return None;
    }
    Some(action).filter(|a| !a.is_empty())
}

fn php_key(v: &PhpValue) -> String {
    match v {
        PhpValue::Str(s) => s.clone(),
        PhpValue::Int(i) => i.to_string(),
        _ => String::new(),
    }
}

/// ArrayLib::is_associative(): a non-empty array that is not a list
fn is_associative(v: &PhpValue) -> bool {
    match v {
        PhpValue::Array(a) => !a.is_empty() && a.iter().enumerate().any(|(i, (k, _))| *k != Key::Int(i as i64)),
        _ => false,
    }
}

impl ChildFieldManager for DependentCompositeField {
    fn is_managed_field(&self, field_name: &str) -> bool {
        self.children.borrow().iter().any(|(n, _)| n == field_name)
    }
    fn get_managed_field_by_name(&self, field_name: &str) -> Option<FieldRc> {
        self.get_children().into_iter().find(|(n, _)| n == field_name).map(|(_, f)| f)
    }
    fn get_managed_fields(&self) -> Vec<FieldRc> {
        self.get_children().into_iter().map(|(_, f)| f).collect()
    }
}

impl FormFieldTrait for DependentCompositeField {
    framework::form_field_boilerplate!(form_field);

    fn clone_field(&self) -> FieldRc {
        form_field::rc_clone(self.clone_inner())
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn as_child_field_manager(&self) -> Option<&dyn ChildFieldManager> {
        Some(self)
    }
    fn has_data(&self) -> bool {
        false
    }
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::arr()
    }
    /// CompositeFieldValidator's value: the children
    fn get_children_for_validation(&self) -> Vec<FieldRc> {
        self.get_children().into_iter().map(|(_, f)| f).collect()
    }
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        self.form_field.form = form.clone();
        for (_, f) in self.get_children() {
            f.borrow_mut().set_form(form.clone());
        }
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.form_field.disabled = disabled;
        for (_, f) in self.get_children() {
            f.borrow_mut().set_disabled(disabled);
        }
    }
    fn set_readonly(&mut self, readonly: bool) {
        self.form_field.readonly = readonly;
        for (_, f) in self.get_children() {
            f.borrow_mut().set_readonly(readonly);
        }
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        let mut f = self.clone_inner();
        f.set_disabled(true);
        form_field::rc_clone(f)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        let mut f = self.clone_inner();
        f.set_readonly(true);
        form_field::rc_clone(f)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut defaults = form_field::get_schema_data_defaults(self);
        let child_schema: Vec<PhpValue> = self.get_children().iter().map(|(_, c)| c.borrow().as_dyn().get_schema_data()).collect();
        defaults.set("children", PhpValue::list(child_schema));
        if self.form_field.get_form().is_none() {
            panic!("LogicException: Field must be associated with a form to call Link(). Please use $field->setForm($form);");
        }
        let data = defaults.get_mut("data").unwrap();
        data.set("tag", PhpValue::str(self.tag.as_str()));
        data.set("legend", self.legend.clone().into());
        data.set("updateChildrenURL", PhpValue::Str(form_field::link(self, Some("getUpdatedChildrenSchema"))));
        data.set("inherited", PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("fieldholder", PhpValue::str("small"))]))]));
        defaults
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "tag" | "gettag" => Some(Value::text(self.tag.as_str())),
            "legend" | "getlegend" => Some(self.legend.as_deref().map(Value::text).unwrap_or(Value::Null)),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
