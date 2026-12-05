//! `Symfony\Component\DomCrawler\Field\TextareaFormField` – a textarea: its text is the value

use html5::dom::{Dom, NodeId};

use super::form_field::{text_content, FieldValue, FormField, Kind};

impl FormField {
    /// new TextareaFormField($node)
    pub fn textarea(dom: &Dom, node: NodeId) -> Result<FormField, String> {
        let tag = dom.tag_name(node).unwrap_or("");
        if tag != "textarea" {
            return Err(format!("A TextareaFormField can only be created from a textarea tag ({tag} given)."));
        }
        Ok(FormField { node, name: dom.attr(node, "name").unwrap_or("").to_string(), value: FieldValue::Str(text_content(dom, node)), kind: Kind::Textarea })
    }
}
