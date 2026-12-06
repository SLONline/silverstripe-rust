//! `Symfony\Component\DomCrawler\Field\FormField` – a field of a form: its name, value and node; the kind
//! carries what the subclasses add

use html5::dom::{Dom, NodeId};
use html5::xpath::{self, XNode};

use super::choice_form_field::ChoiceFormField;

/// `string|array|null` value of a field
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    /// `null`.
    Null,
    /// A string.
    Str(String),
    /// an array: key => value, in order
    List(Vec<(String, String)>),
}

/// A value given to setValue()
#[derive(Clone, Debug, PartialEq)]
pub enum SetValue {
    /// `null`.
    Null,
    /// A bool (ticks or unticks a checkbox).
    Bool(bool),
    /// A string.
    Str(String),
    /// An array: key => value, in order.
    List(Vec<(String, String)>),
}

impl From<&str> for SetValue {
    fn from(s: &str) -> Self {
        SetValue::Str(s.to_string())
    }
}

/// The subclass of the field
#[derive(Clone, Debug)]
pub enum Kind {
    /// InputFormField
    Input,
    /// TextareaFormField
    Textarea,
    /// ChoiceFormField
    Choice(ChoiceFormField),
    /// FileFormField
    File,
}

/// A field of a form.
#[derive(Clone, Debug)]
pub struct FormField {
    /// The node of the field.
    pub node: NodeId,
    /// The name of the field (`[]` removed from a multiple select).
    pub name: String,
    /// The value of the field.
    pub value: FieldValue,
    /// What the subclass of the field adds.
    pub kind: Kind,
}

impl FormField {
    /// getName()
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// getValue()
    pub fn get_value(&self) -> &FieldValue {
        &self.value
    }

    /// setValue($value) of the field's class
    pub fn set_value(&mut self, value: SetValue) -> Result<(), String> {
        match &self.kind {
            Kind::Choice(_) => self.choice_set_value(value),
            Kind::File => {
                let path = match value {
                    SetValue::Str(s) => Some(s),
                    _ => None,
                };
                self.file_set_value(path.as_deref());
                Ok(())
            }
            _ => {
                self.base_set_value(value);
                Ok(())
            }
        }
    }

    /// FormField::setValue(): `$value ?? ''`
    pub(crate) fn base_set_value(&mut self, value: SetValue) {
        self.value = match value {
            SetValue::Null => FieldValue::Str(String::new()),
            SetValue::Bool(b) => FieldValue::Str(if b { "1".into() } else { String::new() }),
            SetValue::Str(s) => FieldValue::Str(s),
            SetValue::List(l) => FieldValue::List(l),
        };
    }

    /// hasValue()
    pub fn has_value(&self) -> bool {
        match &self.kind {
            Kind::Choice(c) => !(matches!(c.r#type.as_str(), "checkbox" | "radio" | "select") && self.value == FieldValue::Null),
            _ => true,
        }
    }

    /// isDisabled()
    pub fn is_disabled(&self, dom: &Dom) -> bool {
        match &self.kind {
            Kind::Choice(_) => self.choice_is_disabled(dom),
            _ => self.base_is_disabled(dom),
        }
    }

    pub(crate) fn base_is_disabled(&self, dom: &Dom) -> bool {
        dom.attr(self.node, "disabled").is_some() || is_in_disabled_fieldset(dom, self.node)
    }

    /// getLabel(): the label for the field's id, else the label around it
    pub fn get_label(&self, dom: &Dom) -> Option<NodeId> {
        if let Some(id) = dom.attr(self.node, "id") {
            let q = format!("descendant::label[@for={}]", xpath::xpath_literal(id));
            if let Some(XNode::Elem(l)) = xpath::query(dom, &q, XNode::Root).and_then(|r| r.into_iter().next()) {
                return Some(l);
            }
        }
        match xpath::query(dom, "ancestor::label[1]", XNode::Elem(self.node)).and_then(|r| r.into_iter().next()) {
            Some(XNode::Elem(l)) => Some(l),
            _ => None,
        }
    }
}

/// isInDisabledFieldset(): inside a disabled fieldset, outside its first legend
pub(crate) fn is_in_disabled_fieldset(dom: &Dom, node: NodeId) -> bool {
    let mut child = node;
    while let Some(parent) = dom.parent(child).filter(|&p| dom.is_element(p)) {
        if dom.tag_name(parent) == Some("fieldset") && dom.attr(parent, "disabled").is_some() && Some(child) != first_legend(dom, parent) {
            return true;
        }
        child = parent;
    }
    false
}

fn first_legend(dom: &Dom, fieldset: NodeId) -> Option<NodeId> {
    dom.nodes[fieldset].children.iter().copied().find(|&c| dom.tag_name(c) == Some("legend"))
}

/// DOMNode::$textContent
pub(crate) fn text_content(dom: &Dom, node: NodeId) -> String {
    xpath::string_value(dom, xpath::node(dom, node))
}
