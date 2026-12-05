//! GridField_FormAction (framework/src/Forms/GridField/GridField_FormAction.php) – a button
//! that posts `action_gridFieldAlterAction?StateID=gf_…`; the action's state is kept in the
//! session (FormAction\SessionStore).

use std::collections::HashMap;
use std::rc::Rc;

use md5::{Digest, Md5};

use crate::php_serialize::{Key, PhpValue};
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value, ViewData};

use super::grid_field::{GridField, TRUE_ATTR};

pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridField_FormAction";
/// GridField_FormAction::STATE_KEY_PREFIX
pub const STATE_KEY_PREFIX: &str = "gf_";

pub struct GridFieldFormAction {
    /// FormAction name: `action_<name>`
    pub name: String,
    pub title: String,
    pub action_name: String,
    pub args: PhpValue,
    pub extra_classes: Vec<String>,
    /// setAttribute() values
    pub attributes: Vec<(String, String)>,
    pub icon: Option<String>,
    pub disabled: bool,
    pub button_content: Option<String>,
    /// setForm(): the form's HTML ID prefixes the field ID
    pub form_id: Option<String>,
}

impl GridFieldFormAction {
    pub fn new(name: &str, title: &str, action_name: &str, args: PhpValue) -> GridFieldFormAction {
        GridFieldFormAction {
            name: format!("action_{name}"),
            title: title.to_string(),
            action_name: action_name.to_string(),
            args,
            extra_classes: vec![],
            attributes: vec![],
            icon: None,
            disabled: false,
            button_content: None,
            form_id: None,
        }
    }

    pub fn add_extra_class(mut self, class: &str) -> Self {
        for c in class.split_whitespace() {
            if !self.extra_classes.iter().any(|e| e == c) {
                self.extra_classes.push(c.to_string());
            }
        }
        self
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.extra_classes.iter().any(|c| c == class)
    }

    pub fn set_attribute(mut self, k: &str, v: &str) -> Self {
        match self.attributes.iter_mut().find(|(ak, _)| ak == k) {
            Some(e) => e.1 = v.to_string(),
            None => self.attributes.push((k.to_string(), v.to_string())),
        }
        self
    }

    /// performDisabledTransformation()
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    /// The action state and its key `gf_<md5(serialize($state))[0..8]>`
    fn state(&self, gf: &GridField) -> (String, PhpValue) {
        let state = PhpValue::Array(vec![
            (Key::Str("grid".into()), PhpValue::str(gf.name.as_str())),
            (Key::Str("actionName".into()), PhpValue::str(self.action_name.as_str())),
            (Key::Str("args".into()), self.args.clone()),
        ]);
        let hash: String = Md5::digest(state.to_serialized().as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        (format!("{STATE_KEY_PREFIX}{}", &hash[..8]), state)
    }

    /// The `name` attribute (SessionStore::save() of the state)
    pub fn state_name(&self, gf: &GridField) -> String {
        let (key, state) = self.state(gf);
        let mut w = gf.session_writes.borrow_mut();
        match w.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = state,
            None => w.push((key.clone(), state)),
        }
        format!("action_gridFieldAlterAction?StateID={key}")
    }

    /// FormAction::extraClass()
    pub fn extra_class(&self) -> String {
        let mut classes = vec!["action".to_string()];
        classes.extend(self.extra_classes.iter().cloned());
        if self.title.is_empty() {
            classes.push("form-group--no-label".into());
        }
        classes.join(" ")
    }

    /// getAttributes(): FormField defaults, setAttribute() values, FormAction and
    /// GridField_FormAction additions
    pub fn attributes(&self, gf: &GridField) -> Vec<(String, String)> {
        let mut a: Vec<(String, String)> = vec![
            ("type".into(), "button".into()),
            ("name".into(), self.state_name(gf)),
            ("value".into(), self.title.clone()),
            ("class".into(), self.extra_class()),
            ("id".into(), match &self.form_id {
                Some(f) => format!("{f}_{}", self.name),
                None => self.name.clone(),
            }),
            ("disabled".into(), if self.disabled { TRUE_ATTR.into() } else { String::new() }),
        ];
        for (k, v) in &self.attributes {
            match a.iter_mut().find(|(ak, _)| ak == k) {
                Some(e) => e.1 = v.clone(),
                None => a.push((k.clone(), v.clone())),
            }
        }
        a.push(("data-url".into(), gf.link("")));
        a.push(("icon".into(), self.icon.clone().unwrap_or_default()));
        a
    }

    /// getAttributesHTML()
    pub fn attributes_html(&self, gf: &GridField) -> String {
        self.attributes(gf)
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| if v == TRUE_ATTR { format!("{k}=\"{k}\"") } else { format!("{k}=\"{}\"", raw2xml(&v)) })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Field(): the GridField_FormAction template
    pub fn field(&self, gf: &GridField, r: &Renderer) -> String {
        let scope = ActionScope { attrs: self.attributes_html(gf), title: self.title.clone(), button_content: self.button_content.clone(), name: self.name.clone(), icon: self.icon.clone() };
        let html = super::grid_field::render_with(r, &[CLASS, "SilverStripe\\Forms\\FormAction"], Value::Obj(Rc::new(scope)), HashMap::new());
        html.trim().to_string()
    }
}

struct ActionScope {
    attrs: String,
    title: String,
    button_content: Option<String>,
    name: String,
    icon: Option<String>,
}

impl ViewData for ActionScope {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "attributeshtml" | "getattributeshtml" => Value::html(self.attrs.as_str()),
            "title" => Value::text(self.title.as_str()),
            "buttoncontent" | "getbuttoncontent" => match &self.button_content {
                Some(c) => Value::html(c.as_str()),
                None => Value::Null,
            },
            "usebuttontag" => Value::Bool(true),
            "icon" | "geticon" => self.icon.clone().map(Value::text).unwrap_or(Value::Null),
            "name" | "getname" => Value::text(self.name.as_str()),
            _ => return None,
        })
    }
}
