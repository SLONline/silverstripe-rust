//! `Symfony\Component\DomCrawler\Field\InputFormField` – an input (not a checkbox or file) or a button

use html5::dom::{Dom, NodeId};

use super::form_field::{FieldValue, FormField, Kind};

impl FormField {
    /// new InputFormField($node); `name` / `value` replace the node's attributes (an image button's .x / .y)
    pub fn input(dom: &Dom, node: NodeId, name: Option<&str>, value: Option<&str>) -> Result<FormField, String> {
        let tag = dom.tag_name(node).unwrap_or("");
        if tag != "input" && tag != "button" {
            return Err(format!("An InputFormField can only be created from an input or button tag ({tag} given)."));
        }
        let r#type = dom.attr(node, "type").unwrap_or("").to_lowercase();
        if r#type == "checkbox" {
            return Err("Checkboxes should be instances of ChoiceFormField.".into());
        }
        if r#type == "file" {
            return Err("File inputs should be instances of FileFormField.".into());
        }
        Ok(FormField {
            node,
            name: name.map(str::to_string).unwrap_or_else(|| dom.attr(node, "name").unwrap_or("").to_string()),
            value: FieldValue::Str(value.map(str::to_string).unwrap_or_else(|| dom.attr(node, "value").unwrap_or("").to_string())),
            kind: Kind::Input,
        })
    }
}
