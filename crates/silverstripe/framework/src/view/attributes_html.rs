//! `SilverStripe\View\AttributesHTML` (trait) – the HTML attributes of an object: its own ones over
//! the defaults, rendered as `name="value"` pairs.

use crate::core::convert::raw2att;
use crate::orm::queries::sql_conditional_expression::array_merge;
use crate::php_serialize::{Key, PhpValue};

/// The PHP trait name `SilverStripe\View\AttributesHTML`.
pub const CLASS: &str = "SilverStripe\\View\\AttributesHTML";

/// `AttributesHTML` (PHP trait): an object with HTML attributes, its own over the defaults.
pub trait AttributesHTML {
    /// `$this->attributes`: the attributes set on the object
    fn attributes(&self) -> &PhpValue;
    /// `$this->attributes` (mutable): the attributes set on the object.
    fn attributes_mut(&mut self) -> &mut PhpValue;

    /// getDefaultAttributes()
    fn get_default_attributes(&self) -> PhpValue;

    /// `$this->extend('updateAttributes', $attributes)` (objects without extensions do nothing)
    fn update_attributes(&self, _attributes: &mut PhpValue) {}

    /// setAttribute($name, $value)
    fn set_attribute(&mut self, name: &str, value: PhpValue) -> &mut Self
    where
        Self: Sized,
    {
        self.attributes_mut().set(name, value);
        self
    }

    /// getAttribute($name): null when not set (or set to null)
    fn get_attribute(&self, name: &str) -> PhpValue {
        match self.get_attributes().get(name) {
            Some(v) if !v.is_null() => v.clone(),
            _ => PhpValue::Null,
        }
    }

    /// getAttributes(): the defaults merged with the own attributes, then updateAttributes
    fn get_attributes(&self) -> PhpValue {
        let mut merged = entries(&self.get_default_attributes());
        array_merge(&mut merged, entries(self.attributes()));
        let mut attributes = PhpValue::Array(merged);
        self.update_attributes(&mut attributes);
        attributes
    }

    /// getAttributesHTML($attributes = null) / getAttributesHTML(...$exclude): `attributes` None (or an
    /// empty array) uses getAttributes()
    fn get_attributes_html(&self, attributes: Option<&PhpValue>, exclude: &[String]) -> String {
        match attributes.filter(|a| a.truthy()) {
            Some(a) if exclude.is_empty() => attributes_html(a, &[]),
            _ => attributes_html(&self.get_attributes(), exclude),
        }
    }
}

fn entries(v: &PhpValue) -> Vec<(Key, PhpValue)> {
    match v {
        PhpValue::Array(a) => a.clone(),
        PhpValue::Null => vec![],
        // (array) of a scalar
        v => vec![(Key::Int(0), v.clone())],
    }
}

/// the markup of getAttributesHTML(): `alt`, truthy values, 0 and "0" kept; the excluded names dropped;
/// `true` renders the name, a non-scalar its JSON
pub fn attributes_html(attributes: &PhpValue, exclude: &[String]) -> String {
    let mut parts = vec![];
    for (k, v) in entries(attributes) {
        let name = match k {
            Key::Str(s) => s,
            Key::Int(i) => i.to_string(),
        };
        let keep = name == "alt" || v.truthy() || matches!(v, PhpValue::Int(0)) || matches!(&v, PhpValue::Str(s) if s == "0");
        if !keep || exclude.contains(&name) {
            continue;
        }
        let value = match &v {
            PhpValue::Bool(true) => name.clone(),
            PhpValue::Array(_) | PhpValue::Object(..) => v.json_encode(),
            _ => v.to_php_string(),
        };
        parts.push(format!("{}=\"{}\"", raw2att(&name), raw2att(&value)));
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tag {
        attributes: PhpValue,
    }

    impl AttributesHTML for Tag {
        fn attributes(&self) -> &PhpValue {
            &self.attributes
        }
        fn attributes_mut(&mut self) -> &mut PhpValue {
            &mut self.attributes
        }
        fn get_default_attributes(&self) -> PhpValue {
            PhpValue::assoc(vec![("class", PhpValue::str("a")), ("alt", PhpValue::str("")), ("title", PhpValue::Null)])
        }
    }

    /// outputs of the PHP trait for the same object
    #[test]
    fn matches_php() {
        let mut t = Tag { attributes: PhpValue::Array(vec![]) };
        t.set_attribute("class", PhpValue::str("b&\"c"))
            .set_attribute("data-x", PhpValue::Int(0))
            .set_attribute("disabled", PhpValue::Bool(true))
            .set_attribute("hidden", PhpValue::Bool(false))
            .set_attribute("data-j", PhpValue::assoc(vec![("k", PhpValue::str("v"))]));
        assert_eq!(t.get_attributes_html(None, &[]), "class=\"b&amp;&quot;c\" alt=\"\" data-x=\"0\" disabled=\"disabled\" data-j=\"{&quot;k&quot;:&quot;v&quot;}\"");
        assert_eq!(t.get_attributes_html(None, &["class".into(), "alt".into()]), "data-x=\"0\" disabled=\"disabled\" data-j=\"{&quot;k&quot;:&quot;v&quot;}\"");
        assert_eq!(t.get_attributes_html(Some(&PhpValue::assoc(vec![("id", PhpValue::str("x"))])), &[]), "id=\"x\"");
        assert_eq!(t.get_attribute("class"), PhpValue::str("b&\"c"));
        assert_eq!(t.get_attribute("title"), PhpValue::Null);
    }
}
