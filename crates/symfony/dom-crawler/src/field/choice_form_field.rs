//! `Symfony\Component\DomCrawler\Field\ChoiceFormField` – a checkbox, a radio group or a select: the
//! options, which of them are chosen, and the checks a new value must pass

use html5::dom::{Dom, NodeId};
use html5::xpath::{self, XNode};
use regex::Regex;

use super::form_field::{is_in_disabled_fieldset, text_content, FieldValue, FormField, Kind, SetValue};
use crate::loose_eq;

/// An option: its value and whether it is disabled
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceOption {
    /// The value of the option.
    pub value: String,
    /// Whether the option is disabled.
    pub disabled: bool,
}

/// The ChoiceFormField part of a [`FormField`].
#[derive(Clone, Debug)]
pub struct ChoiceFormField {
    /// checkbox, radio or select
    pub r#type: String,
    /// Whether the select allows several values.
    pub multiple: bool,
    /// The options in document order.
    pub options: Vec<ChoiceOption>,
    /// The index of the chosen option of a single select.
    pub selected_option: Option<usize>,
    /// key of the value => index of the option
    pub selected_options: Vec<(String, usize)>,
    /// `disableValidation()` was called: any value is accepted.
    pub validation_disabled: bool,
    /// The index of the checked radio button.
    pub checked_radio: Option<usize>,
    /// the node of the field (the select, or the first input)
    field_node: NodeId,
    is_select: bool,
}

fn next_key(list: &[(String, String)]) -> String {
    list.iter().filter_map(|(k, _)| k.parse::<i64>().ok()).max().map(|m| m + 1).unwrap_or(0).to_string()
}

impl ChoiceFormField {
    /// buildOptionValue(): the value (the text of an option without one; `on` for an input without one)
    /// and whether it is disabled
    fn build_option_value(&self, dom: &Dom, node: NodeId) -> ChoiceOption {
        let default_default_value = if self.is_select { "" } else { "on" };
        let tag = dom.tag_name(node).unwrap_or("");
        let mut text = text_content(dom, node);
        if tag == "option" && dom.attr(node, "value").is_none() {
            text = xpath::query(
                dom,
                "descendant::text()[not(ancestor::*[local-name()=\"script\" and (namespace-uri()=\"\" or namespace-uri()=\"http://www.w3.org/1999/xhtml\" or namespace-uri()=\"http://www.w3.org/2000/svg\")])]",
                XNode::Elem(node),
            )
            .unwrap_or_default()
            .into_iter()
            .map(|t| xpath::string_value(dom, t))
            .collect();
        }
        let ws = Regex::new(r"[ \t\n\x0c\r]+").unwrap();
        let text = ws.replace_all(&text, " ").trim_matches([' ', '\t', '\n', '\x0c', '\r']).to_string();
        let default_value = if text.is_empty() { default_default_value.to_string() } else { text };
        let parent = dom.parent(node).filter(|&p| dom.is_element(p));
        ChoiceOption {
            value: dom.attr(node, "value").map(str::to_string).unwrap_or(default_value),
            disabled: dom.attr(node, "disabled").is_some()
                || (tag == "option" && parent.is_some_and(|p| dom.tag_name(p) == Some("optgroup") && dom.attr(p, "disabled").is_some()))
                || (tag == "input" && is_in_disabled_fieldset(dom, node)),
        }
    }

    /// containsOption($optionValue, $options)
    pub fn contains_option(&self, option_value: &str) -> bool {
        self.validation_disabled || self.options.iter().any(|o| loose_eq(&o.value, option_value))
    }

    /// availableOptionValues()
    pub fn available_option_values(&self) -> Vec<String> {
        self.options.iter().map(|o| o.value.clone()).collect()
    }
}

impl FormField {
    /// new ChoiceFormField($node)
    pub fn choice(dom: &Dom, node: NodeId) -> Result<FormField, String> {
        let tag = dom.tag_name(node).unwrap_or("").to_string();
        if tag != "input" && tag != "select" {
            return Err(format!("A ChoiceFormField can only be created from an input or select tag ({tag} given)."));
        }
        let input_type = dom.attr(node, "type").unwrap_or("").to_string();
        if tag == "input" && !input_type.eq_ignore_ascii_case("checkbox") && !input_type.eq_ignore_ascii_case("radio") {
            return Err(format!("A ChoiceFormField can only be created from an input tag with a type of checkbox or radio (given type is \"{input_type}\")."));
        }
        let mut name = dom.attr(node, "name").unwrap_or("").to_string();
        let mut c = ChoiceFormField {
            r#type: String::new(),
            multiple: false,
            options: vec![],
            selected_option: None,
            selected_options: vec![],
            validation_disabled: false,
            checked_radio: None,
            field_node: node,
            is_select: tag == "select",
        };
        let mut value = FieldValue::Null;
        if tag == "input" {
            c.r#type = input_type.to_lowercase();
            let option_value = c.build_option_value(dom, node);
            c.options.push(option_value.clone());
            if dom.attr(node, "checked").is_some() {
                value = FieldValue::Str(option_value.value);
                c.checked_radio = (c.r#type == "radio").then_some(0);
            }
        } else {
            c.r#type = "select".into();
            if dom.attr(node, "multiple").is_some() {
                c.multiple = true;
                value = FieldValue::List(vec![]);
                name = name.replace("[]", "");
            }
            let mut found = false;
            for option in xpath::query(dom, "descendant::option", XNode::Elem(node)).unwrap_or_default() {
                let XNode::Elem(option) = option else { continue };
                let option_value = c.build_option_value(dom, option);
                c.options.push(option_value.clone());
                if dom.attr(option, "selected").is_some() {
                    found = true;
                    if c.multiple {
                        if let FieldValue::List(l) = &mut value {
                            let k = next_key(l);
                            l.push((k, option_value.value));
                        }
                        c.selected_options.push(((c.selected_options.len()).to_string(), c.options.len() - 1));
                    } else {
                        value = FieldValue::Str(option_value.value);
                        c.selected_option = Some(c.options.len() - 1);
                    }
                }
            }
            // if no option is selected and if it is a simple select box, take the first option as the value
            if !found && !c.multiple && !c.options.is_empty() {
                let size = Regex::new(r"^[\t\n\x0c\r ]*\+?([0-9]+)").unwrap();
                let big = size.captures(dom.attr(node, "size").unwrap_or("")).and_then(|m| m[1].parse::<u64>().ok()).is_some_and(|n| n > 1);
                if !big {
                    value = FieldValue::Str(c.options[0].value.clone());
                    c.selected_option = Some(0);
                    if let Some(i) = c.options.iter().position(|o| !o.disabled) {
                        value = FieldValue::Str(c.options[i].value.clone());
                        c.selected_option = Some(i);
                    }
                }
            }
        }
        Ok(FormField { node, name, value, kind: Kind::Choice(c) })
    }

    fn choice_mut(&mut self) -> &mut ChoiceFormField {
        match &mut self.kind {
            Kind::Choice(c) => c,
            _ => unreachable!(),
        }
    }

    fn choice_ref(&self) -> &ChoiceFormField {
        match &self.kind {
            Kind::Choice(c) => c,
            _ => unreachable!(),
        }
    }

    /// ChoiceFormField::isDisabled()
    pub(crate) fn choice_is_disabled(&self, dom: &Dom) -> bool {
        let c = self.choice_ref();
        if c.r#type == "checkbox" {
            return self.base_is_disabled(dom);
        }
        if self.base_is_disabled(dom) && c.r#type == "select" {
            return true;
        }
        if c.r#type == "radio" {
            return c.checked_radio.is_some_and(|i| c.options[i].disabled);
        }
        if c.r#type == "select" && !c.multiple {
            return c.selected_option.is_some_and(|i| c.options[i].disabled);
        }
        match &self.value {
            FieldValue::Str(v) => c.options.iter().any(|o| loose_eq(&o.value, v) && o.disabled),
            _ => false,
        }
    }

    /// select($value)
    pub fn select(&mut self, value: SetValue) -> Result<(), String> {
        self.choice_set_value(value)
    }

    /// tick()
    pub fn tick(&mut self) -> Result<(), String> {
        let c = self.choice_ref();
        if c.r#type != "checkbox" {
            return Err(format!("You cannot tick \"{}\" as it is not a checkbox ({}).", self.name, c.r#type));
        }
        self.choice_set_value(SetValue::Bool(true))
    }

    /// untick()
    pub fn untick(&mut self) -> Result<(), String> {
        let c = self.choice_ref();
        if c.r#type != "checkbox" {
            return Err(format!("You cannot untick \"{}\" as it is not a checkbox ({}).", self.name, c.r#type));
        }
        self.choice_set_value(SetValue::Bool(false))
    }

    /// ChoiceFormField::setValue()
    pub(crate) fn choice_set_value(&mut self, value: SetValue) -> Result<(), String> {
        let name = self.name.clone();
        let c = self.choice_ref().clone();
        if c.r#type == "checkbox" && value == SetValue::Bool(false) {
            // uncheck
            self.value = FieldValue::Null;
            return Ok(());
        }
        if c.r#type == "checkbox" && value == SetValue::Bool(true) {
            // check
            self.value = FieldValue::Str(c.options[0].value.clone());
            return Ok(());
        }
        let not_possible = |v: &str| format!("Input \"{name}\" cannot take \"{v}\" as a value (possible values: \"{}\").", c.available_option_values().join("\", \""));
        let value = match value {
            SetValue::Null => SetValue::Str(String::new()),
            SetValue::Bool(b) => SetValue::Str(if b { "1".into() } else { String::new() }),
            v => v,
        };
        match &value {
            SetValue::List(l) => {
                if !c.multiple {
                    return Err(format!("The value for \"{name}\" cannot be an array."));
                }
                for (_, v) in l {
                    if !c.contains_option(v) {
                        return Err(not_possible(v));
                    }
                }
            }
            SetValue::Str(v) => {
                if !c.contains_option(v) {
                    return Err(not_possible(v));
                }
            }
            _ => {}
        }
        let value = match value {
            SetValue::Str(v) if c.multiple => SetValue::List(vec![("0".into(), v)]),
            v => v,
        };
        match value {
            SetValue::List(l) => {
                let mut selected: Vec<(String, usize)> = vec![];
                for (key, v) in &l {
                    if let Some(i) = c.options.iter().enumerate().position(|(i, o)| loose_eq(&o.value, v) && !selected.iter().any(|(_, s)| *s == i)) {
                        selected.push((key.clone(), i));
                    }
                }
                self.value = FieldValue::List(l);
                self.choice_mut().selected_options = selected;
            }
            v => {
                self.base_set_value(v);
                let current = match &self.value {
                    FieldValue::Str(s) => s.clone(),
                    _ => String::new(),
                };
                if c.r#type == "radio" {
                    self.check_radio(&current);
                } else if c.r#type == "select" {
                    let i = c.options.iter().position(|o| loose_eq(&o.value, &current));
                    self.choice_mut().selected_option = i;
                }
            }
        }
        Ok(())
    }

    /// addChoice($node): another radio button (or option of a multiple field)
    pub fn add_choice(&mut self, dom: &Dom, node: NodeId) -> Result<(), String> {
        let c = self.choice_ref();
        if !c.multiple && c.r#type != "radio" {
            return Err(format!("Unable to add a choice for \"{}\" as it is not multiple or is not a radio button.", self.name));
        }
        let option = c.build_option_value(dom, node);
        let multiple = c.multiple;
        self.choice_mut().options.push(option.clone());
        if dom.attr(node, "checked").is_some() {
            let last_option = self.choice_ref().options.len() - 1;
            if multiple {
                let key = match &mut self.value {
                    FieldValue::List(l) => {
                        let k = next_key(l);
                        l.push((k.clone(), option.value));
                        k
                    }
                    _ => {
                        self.value = FieldValue::List(vec![("0".into(), option.value)]);
                        "0".into()
                    }
                };
                self.choice_mut().selected_options.push((key, last_option));
            } else {
                self.value = FieldValue::Str(option.value);
                self.choice_mut().checked_radio = Some(last_option);
            }
        }
        Ok(())
    }

    /// getSubmittedValue(): a multiple field without its disabled options
    pub fn get_submitted_value(&self) -> FieldValue {
        let c = self.choice_ref();
        if !c.multiple {
            return self.value.clone();
        }
        let FieldValue::List(list) = &self.value else { return self.value.clone() };
        let is_list = list.iter().enumerate().all(|(i, (k, _))| *k == i.to_string());
        let mut value: Vec<(String, String)> = list.clone();
        for (key, i) in &c.selected_options {
            if c.options[*i].disabled {
                value.retain(|(k, _)| k != key);
            }
        }
        if is_list {
            value = value.into_iter().enumerate().map(|(i, (_, v))| (i.to_string(), v)).collect();
        }
        FieldValue::List(value)
    }

    /// getType()
    pub fn get_type(&self) -> &str {
        &self.choice_ref().r#type
    }

    /// isMultiple()
    pub fn is_multiple(&self) -> bool {
        self.choice_ref().multiple
    }

    /// disableValidation()
    pub fn disable_validation(&mut self) {
        if let Kind::Choice(c) = &mut self.kind {
            c.validation_disabled = true;
        }
    }

    /// checkRadio(): the first enabled option of the value, else the first one of it
    fn check_radio(&mut self, value: &str) {
        let c = self.choice_mut();
        c.checked_radio = None;
        for (i, o) in c.options.iter().enumerate() {
            if loose_eq(&o.value, value) {
                c.checked_radio.get_or_insert(i);
                if !o.disabled {
                    c.checked_radio = Some(i);
                    return;
                }
            }
        }
    }

    /// the node the choice field was created from
    pub fn choice_node(&self) -> NodeId {
        self.choice_ref().field_node
    }
}
