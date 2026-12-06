//! The first, enum based Form/FormField used by the Security forms (login, lost password, change password).
//! New code uses the class-per-file port (`form_field.rs`, `text_field.rs`, `form.rs` …); security/login.rs moves
//! over to it later.

use super::validation;

use std::collections::HashMap;
use std::rc::Rc;

use crate::control::request::HttpRequest;
use crate::php_serialize::{Key, PhpValue};

use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value, ViewData};

#[derive(Clone, Copy, Debug, PartialEq)]
/// The field types of the legacy form model.
pub enum FieldKind {
    /// TextField.
    Text,
    /// EmailField.
    Email,
    /// PasswordField.
    Password,
    /// HiddenField.
    Hidden,
    /// CheckboxField.
    Checkbox,
    /// FormAction.
    Action,
    /// LiteralField (renders `content`).
    Literal,
    /// ConfirmedPasswordField: renders its `children` (PasswordFields + strength LiteralField)
    ConfirmedPassword,
}

/// A FormField (or FormAction / LiteralField)
pub struct FormField {
    /// The field type.
    pub kind: FieldKind,
    /// The field name.
    pub name: String,
    /// The title (label).
    pub title: Option<String>,
    /// The value.
    pub value: Option<String>,
    /// The `FormName()` of the form the field belongs to (for its HTML id).
    pub form_name: String,
    /// attributes added with setAttribute() (after the default ones)
    pub extra_attributes: Vec<(String, String)>,
    /// LiteralField content
    pub content: String,
    /// FormMessage (message, type) – set from a restored ValidationResult
    pub message: Option<(String, String)>,
    /// child fields of a composite field
    pub children: Vec<Rc<FormField>>,
    /// FormField::addExtraClass()
    pub extra_classes: Vec<String>,
}

impl FormField {
    /// A field of the given type.
    pub fn new(kind: FieldKind, name: &str, title: Option<&str>, value: Option<&str>, form_name: &str) -> FormField {
        FormField {
            kind,
            name: name.into(),
            title: title.map(str::to_string),
            value: value.map(str::to_string),
            form_name: form_name.into(),
            extra_attributes: vec![],
            content: String::new(),
            message: None,
            children: vec![],
            extra_classes: vec![],
        }
    }

    /// A LiteralField with the given HTML content.
    pub fn literal(name: &str, content: &str) -> FormField {
        let mut f = FormField::new(FieldKind::Literal, name, None, None, "");
        f.content = content.into();
        f
    }

    /// FormField::addExtraClass()
    pub fn add_extra_class(mut self, class: &str) -> Self {
        for c in class.split_whitespace() {
            if !self.extra_classes.iter().any(|e| e == c) {
                self.extra_classes.push(c.into());
            }
        }
        self
    }

    /// Adds an attribute (`setAttribute()`), builder style.
    pub fn attr(mut self, k: &str, v: &str) -> Self {
        self.extra_attributes.push((k.into(), v.into()));
        self
    }

    /// class ancestry (templates are looked up along it)
    fn classes(&self) -> &'static [&'static str] {
        match self.kind {
            FieldKind::Text => &["SilverStripe\\Forms\\TextField", "SilverStripe\\Forms\\FormField"],
            FieldKind::Email => &["SilverStripe\\Forms\\EmailField", "SilverStripe\\Forms\\TextField", "SilverStripe\\Forms\\FormField"],
            FieldKind::Password => {
                &["SilverStripe\\Forms\\PasswordField", "SilverStripe\\Forms\\TextField", "SilverStripe\\Forms\\FormField"]
            }
            FieldKind::Hidden => &["SilverStripe\\Forms\\HiddenField", "SilverStripe\\Forms\\FormField"],
            FieldKind::Checkbox => &["SilverStripe\\Forms\\CheckboxField", "SilverStripe\\Forms\\FormField"],
            FieldKind::Action => &["SilverStripe\\Forms\\FormAction", "SilverStripe\\Forms\\FormField"],
            FieldKind::Literal => &["SilverStripe\\Forms\\LiteralField", "SilverStripe\\Forms\\DatalessField", "SilverStripe\\Forms\\FormField"],
            FieldKind::ConfirmedPassword => &["SilverStripe\\Forms\\ConfirmedPasswordField", "SilverStripe\\Forms\\FormField"],
        }
    }

    /// FormField::ID()
    pub fn id(&self) -> String {
        match self.kind {
            FieldKind::Action => format!("{}_action_{}", self.form_name, raw2htmlid(&self.name)),
            _ => format!("{}_{}", self.form_name, raw2htmlid(&self.name)),
        }
    }

    /// FormField::extraClass() – the lower-cased class names below FormField, plus `holder-<type>`
    /// when the field has a validation message
    fn extra_class(&self) -> String {
        let base: String = match self.kind {
            FieldKind::Text => "text".into(),
            FieldKind::Email => "email text".into(),
            FieldKind::Password => "text password".into(),
            FieldKind::Hidden => "hidden".into(),
            FieldKind::Checkbox => "checkbox".into(),
            FieldKind::Action => "action".into(),
            FieldKind::Literal => String::new(),
            // ConfirmedPasswordField::Title() is empty
            FieldKind::ConfirmedPassword => "confirmedpassword form-group--no-label".into(),
        };
        let mut classes: Vec<String> = base.split_whitespace().map(str::to_string).collect();
        classes.extend(self.extra_classes.iter().cloned());
        // an explicitly empty Title()
        if self.title.as_deref() == Some("") {
            classes.push("form-group--no-label".into());
        }
        let base = classes.join(" ");
        match &self.message {
            Some((_, t)) => format!("{base} holder-{t}"),
            None => base,
        }
    }

    /// ConfirmedPasswordField::Field(): the children's holders, each with the composite's
    /// `required` attributes
    fn composite_field(&self, r: &Renderer) -> String {
        let mut out = String::new();
        for c in &self.children {
            match c.kind {
                FieldKind::Literal => out.push_str(&c.content),
                _ => out.push_str(&c.render("_holder", r, c)),
            }
        }
        out
    }

    /// fields that hold data (FieldList::dataFields())
    pub fn is_data_field(&self) -> bool {
        !matches!(self.kind, FieldKind::Action | FieldKind::Literal)
    }

    /// FormField::getAttributes()
    fn attributes(&self) -> Vec<(String, Option<String>)> {
        let mut a: Vec<(String, Option<String>)> = vec![];
        let push = |a: &mut Vec<(String, Option<String>)>, k: &str, v: Option<String>| a.push((k.into(), v));
        match self.kind {
            FieldKind::Action => {
                push(&mut a, "type", Some("submit".into()));
                push(&mut a, "name", Some(format!("action_{}", self.name)));
                push(&mut a, "value", self.title.clone());
                push(&mut a, "class", Some(self.extra_class()));
                push(&mut a, "id", Some(self.id()));
            }
            FieldKind::Checkbox => {
                push(&mut a, "type", Some("checkbox".into()));
                push(&mut a, "name", Some(self.name.clone()));
                push(&mut a, "value", Some("1".into()));
                push(&mut a, "class", Some(self.extra_class()));
                push(&mut a, "id", Some(self.id()));
                let checked = self.value.as_deref().is_some_and(|v| !v.is_empty() && v != "0");
                push(&mut a, "checked", checked.then(|| "checked".into()));
            }
            _ => {
                let ty = match self.kind {
                    FieldKind::Password => "password",
                    FieldKind::Hidden => "hidden",
                    FieldKind::Email => "email",
                    _ => "text",
                };
                push(&mut a, "type", Some(ty.into()));
                push(&mut a, "name", Some(self.name.clone()));
                // PasswordField never renders its value
                let value = if self.kind == FieldKind::Password { None } else { self.value.clone() };
                push(&mut a, "value", value);
                push(&mut a, "class", Some(self.extra_class()));
                push(&mut a, "id", Some(self.id()));
            }
        }
        for (k, v) in &self.extra_attributes {
            match a.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = Some(v.clone()),
                None => a.push((k.clone(), Some(v.clone()))),
            }
        }
        a
    }

    /// AttributesHTML::getAttributesHTML($exclude...)
    fn attributes_html(&self, exclude: &[String]) -> String {
        self.attributes()
            .into_iter()
            .filter(|(k, v)| !exclude.contains(k) && v.as_deref().is_some_and(|v| !v.is_empty()))
            .map(|(k, v)| format!("{k}=\"{}\"", raw2xml(&v.unwrap_or_default())))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn render(&self, suffix: &str, r: &Renderer, me: &Rc<FormField>) -> String {
        let candidates: Vec<String> = self.classes().iter().map(|c| format!("{c}{suffix}")).collect();
        let refs: Vec<&str> = candidates.iter().map(String::as_str).collect();
        match r.engine.find_template(&refs, None) {
            Some(t) => r.render_template(&t, Value::Obj(Rc::new(FieldRef(me.clone()))), HashMap::new()),
            None => String::new(),
        }
    }
}

/// Convert::raw2htmlid()
pub fn raw2htmlid(s: &str) -> String {
    let re = regex::Regex::new(r"[^a-zA-Z0-9\-_:.]+").unwrap();
    let v = re.replace_all(s, "_");
    let re2 = regex::Regex::new(r"_+").unwrap();
    re2.replace_all(&v, "_").trim_matches('_').to_string()
}

/// Rc wrapper so templates can render the field with itself as scope
pub struct FieldRef(pub Rc<FormField>);

impl ViewData for FieldRef {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let f = &self.0;
        Some(match name {
            "field" => match f.kind {
                FieldKind::Literal => Value::html(f.content.as_str()),
                FieldKind::ConfirmedPassword => Value::html(f.composite_field(r)),
                // FormField::Field() trims the rendered template
                _ => Value::html(f.render("", r, &self.0).trim()),
            },
            "fieldholder" => match f.kind {
                FieldKind::Literal => Value::html(f.content.as_str()),
                // HiddenField::FieldHolder() = Field()
                FieldKind::Hidden => Value::html(f.render("", r, &self.0).trim()),
                _ => Value::html(f.render("_holder", r, &self.0)),
            },
            "attributeshtml" | "getattributeshtml" => {
                let ex: Vec<String> = args.iter().map(|a| a.raw(r)).collect();
                Value::html(f.attributes_html(&ex))
            }
            "getattribute" => {
                let k = args.first().map(|a| a.raw(r)).unwrap_or_default();
                f.attributes().into_iter().find(|(n, _)| *n == k).and_then(|(_, v)| v).map(Value::text).unwrap_or(Value::Null)
            }
            "id" => Value::text(f.id()),
            "holderid" => Value::text(format!("{}_Holder", f.id())),
            "name" => Value::text(f.name.as_str()),
            "title" if f.kind == FieldKind::ConfirmedPassword => Value::Null,
            "title" => Value::opt_text(&f.title),
            "value" => Value::opt_text(&f.value),
            "extraclass" => Value::text(f.extra_class()),
            "usebuttontag" => Value::Bool(false),
            "message" => match &f.message {
                Some((m, _)) => Value::text(m.as_str()),
                None => Value::Null,
            },
            "messagetype" => match &f.message {
                Some((_, t)) => Value::text(t.as_str()),
                None => Value::Null,
            },
            "righttitle" | "description" | "buttoncontent" => Value::Null,
            _ => return None,
        })
    }

    fn for_template(&self, r: &Renderer) -> String {
        match self.0.kind {
            FieldKind::Literal => self.0.content.clone(),
            _ => self.0.render("", r, &self.0).trim().to_string(),
        }
    }
}

/// A Form of the legacy form model.
pub struct Form {
    /// class ancestry of the form (template candidates)
    pub classes: Vec<&'static str>,
    /// The form name.
    pub name: String,
    /// The form action URL.
    pub action: String,
    /// The fields.
    pub fields: Vec<Rc<FormField>>,
    /// The actions (buttons).
    pub actions: Vec<Rc<FormField>>,
    /// The form message.
    pub message: Option<String>,
    /// The message type (`good`, `bad` …).
    pub message_type: String,
    /// the message is ValidationResult::CAST_HTML (not escaped)
    pub message_cast_html: bool,
    /// Form::addExtraClass()
    pub extra_classes: Vec<String>,
    /// Form::setAttribute() – after the default attributes
    pub attributes: Vec<(String, String)>,
    /// Form::setTemplate() (typed candidates as SSViewer::get_templates_by_class() builds them)
    pub template: Option<Vec<(String, Option<&'static str>)>>,
    /// Form::getController()
    pub controller: Option<Value>,
}

/// Form::loadDataFrom($request->requestVars(), MERGE_CLEAR_MISSING) followed by getData():
/// the submitted value of every data field (null when missing or empty, checkbox = 1)
pub fn submitted_data(fields: &[FormField], req: &HttpRequest) -> PhpValue {
    PhpValue::Array(
        fields
            .iter()
            .filter(|f| f.is_data_field())
            .map(|f| {
                let v = req.request_var(&f.name).filter(|v| !v.is_empty());
                let v = match (f.kind, v) {
                    (FieldKind::Checkbox, Some(v)) if v != "0" => PhpValue::Int(1),
                    (FieldKind::Checkbox, _) | (_, None) => PhpValue::Null,
                    (_, Some(v)) => PhpValue::Str(v),
                };
                (Key::Str(f.name.clone()), v)
            })
            .collect(),
    )
}

/// Form::restoreFormState(): load session data and validation messages into the fields
pub fn restore_fields(fields: &mut [FormField], data: Option<&PhpValue>, result: Option<&validation::ValidationResult>) {
    for f in fields.iter_mut().filter(|f| f.is_data_field()) {
        if let Some(v) = data.and_then(|d| d.get(&f.name)) {
            f.value = match v {
                PhpValue::Str(s) => Some(s.clone()),
                PhpValue::Int(i) => Some(i.to_string()),
                PhpValue::Bool(true) => Some("1".into()),
                _ => None,
            };
        }
        if let Some(r) = result {
            f.message = r.field_message(&f.name);
        }
    }
}

impl Form {
    /// A form with the given class ancestry, name, action URL, fields and actions.
    pub fn new(classes: &[&'static str], name: &str, action: &str, fields: Vec<FormField>, actions: Vec<FormField>) -> Form {
        Form {
            classes: classes.to_vec(),
            name: name.into(),
            action: action.into(),
            fields: fields.into_iter().map(Rc::new).collect(),
            actions: actions.into_iter().map(Rc::new).collect(),
            message: None,
            message_type: String::new(),
            message_cast_html: false,
            extra_classes: vec![],
            attributes: vec![],
            template: None,
            controller: None,
        }
    }

    /// Form::addExtraClass()
    pub fn add_extra_class(&mut self, class: &str) {
        for c in class.split(' ').filter(|c| !c.is_empty()) {
            if !self.extra_classes.iter().any(|e| e == c) {
                self.extra_classes.push(c.to_string());
            }
        }
    }

    /// Form::extraClass()
    pub fn extra_class(&self) -> String {
        self.extra_classes.join(" ")
    }

    /// Form::setAttribute()
    pub fn set_attribute(&mut self, k: &str, v: &str) {
        match self.attributes.iter_mut().find(|(n, _)| n == k) {
            Some(e) => e.1 = v.to_string(),
            None => self.attributes.push((k.to_string(), v.to_string())),
        }
    }

    /// `Form::FormName()`: here simply the form name.
    pub fn form_name(&self) -> String {
        self.name.clone()
    }

    /// Form::getAttributesHTML(): default attributes (id, action, method, enctype, target, class)
    /// merged with setAttribute() values, empty ones dropped
    fn attributes_html(&self) -> String {
        let mut attrs: Vec<(String, String)> = vec![
            ("id".into(), self.name.clone()),
            ("action".into(), self.action.clone()),
            ("method".into(), "POST".to_string()),
            ("enctype".into(), "application/x-www-form-urlencoded".to_string()),
            ("class".into(), self.extra_class()),
        ];
        for (k, v) in &self.attributes {
            match attrs.iter_mut().find(|(n, _)| n == k) {
                Some(e) => e.1 = v.clone(),
                None => attrs.push((k.clone(), v.clone())),
            }
        }
        attrs.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}=\"{}\"", raw2xml(v))).collect::<Vec<_>>().join(" ")
    }
}

/// Template access to a legacy [`Form`].
pub struct FormRef(pub Rc<Form>);

impl ViewData for FormRef {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let f = &self.0;
        let list = |l: &Vec<Rc<FormField>>| Value::List(Rc::new(l.iter().map(|x| Value::Obj(Rc::new(FieldRef(x.clone())))).collect()));
        Some(match name {
            "includeformtag" => Value::Bool(true),
            "attributeshtml" | "getattributeshtml" | "formattributes" => Value::html(f.attributes_html()),
            // FormMessageBootstrapExtension::getAlertType()
            "alerttype" => Value::text(alert_type(&f.message_type)),
            "controller" => f.controller.clone().unwrap_or(Value::Null),
            "extraclass" => Value::text(f.extra_class()),
            "hasextraclass" => {
                let want = args.first().map(|a| a.raw(r)).unwrap_or_default();
                Value::Bool(want.split(' ').filter(|c| !c.is_empty()).all(|c| f.extra_classes.iter().any(|e| e == c)))
            }
            "formname" => Value::text(f.form_name()),
            "message" => match &f.message {
                Some(m) if f.message_cast_html => Value::html(m.clone()),
                _ => Value::opt_text(&f.message),
            },
            "messagetype" => Value::text(f.message_type.as_str()),
            "legend" => Value::Null,
            "fields" => list(&f.fields),
            "actions" => list(&f.actions),
            _ => return None,
        })
    }

    /// Form::forTemplate()
    fn for_template(&self, r: &Renderer) -> String {
        let mut cands: Vec<(String, Option<&str>)> = vec![];
        if let Some(t) = &self.0.template {
            cands.extend(t.iter().cloned());
        }
        for c in &self.0.classes {
            cands.push((c.to_string(), None));
            cands.push((c.to_string(), Some("Includes")));
        }
        match r.engine.find_template_typed(&cands, None) {
            Some(t) => r.render_template(&t, Value::Obj(Rc::new(FormRef(self.0.clone()))), HashMap::new()),
            None => String::new(),
        }
    }
}

/// FormMessageBootstrapExtension::getAlertType() (silverstripe/admin extension on Form)
fn alert_type(message_type: &str) -> &str {
    match message_type {
        "good" => "alert-success",
        "bad" | "required" => "alert-danger",
        "validation" => "alert-danger validation",
        "warning" => "alert-warning",
        t => t,
    }
}

// ---------------------------------------------------------------- LabelField

/// The LabelField of the legacy CMS form model (rendered on its own, outside a Form)
pub struct LegacyLabelField {
    /// The field name.
    pub name: String,
    /// The title (label text).
    pub title: Option<String>,
    /// FormField::getForm()->FormName()
    pub form_name: String,
    /// `FormField::addExtraClass()` classes.
    pub extra_classes: Vec<String>,
}

impl LegacyLabelField {
    /// A label field for the given name, title and form name.
    pub fn new(name: &str, title: Option<&str>, form_name: &str) -> LegacyLabelField {
        LegacyLabelField { name: name.into(), title: title.map(str::to_string), form_name: form_name.into(), extra_classes: vec![] }
    }

    /// FormField::ID()
    pub fn id(&self) -> String {
        format!("{}_{}", self.form_name, crate::forms::raw2htmlid(&self.name))
    }

    /// FormField::extraClass(): Type() (DatalessField: `readonly`), extra classes, no-label marker
    pub fn extra_class(&self) -> String {
        let mut c = vec!["readonly".to_string()];
        c.extend(self.extra_classes.iter().cloned());
        if self.title.as_deref().unwrap_or("").is_empty() {
            c.push("form-group--no-label".into());
        }
        c.join(" ")
    }

    /// DatalessField::FieldHolder() → Field(): the `LabelField` template, trimmed
    pub fn field_holder(self: &std::rc::Rc<Self>, r: &Renderer) -> String {
        match r.engine.find_template(&["SilverStripe\\Forms\\LabelField"], None) {
            Some(t) => r.render_template(&t, crate::view::value::Value::Obj(self.clone()), std::collections::HashMap::new()).trim().to_string(),
            None => String::new(),
        }
    }
}

impl ViewData for LegacyLabelField {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "id" => Value::text(self.id()),
            "name" => Value::text(self.name.as_str()),
            "title" => Value::opt_text(&self.title),
            "extraclass" => Value::text(self.extra_class()),
            "message" | "description" | "righttitle" => Value::Null,
            _ => return None,
        })
    }
}
