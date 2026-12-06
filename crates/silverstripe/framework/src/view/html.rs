//! `SilverStripe\View\HTML` – building HTML tags.

use crate::core::convert::raw2att;
use crate::php_serialize::PhpValue;

/// HTML.void_elements
fn void_elements() -> Vec<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\View\\HTML").get_strings("void_elements")
}
/// HTML.legal_empty_attributes
fn legal_empty_attributes() -> Vec<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\View\\HTML").get_strings("legal_empty_attributes")
}

/// `SilverStripe\View\HTML`: helpers that build HTML tags.
pub struct HTML;

impl HTML {
    /// HTML::createTag($tag, $attributes, $content) where a void element's content is dropped (see
    /// [`HTML::try_create_tag`] for the exception)
    pub fn create_tag(tag: &str, attributes: &[(&str, PhpValue)], content: Option<&str>) -> String {
        Self::build(tag, attributes, content)
    }

    /// HTML::createTag(): Err is the InvalidArgumentException of content on a void element
    pub fn try_create_tag(tag: &str, attributes: &[(&str, PhpValue)], content: Option<&str>) -> Result<String, String> {
        let lower = tag.to_lowercase();
        if void_elements().iter().any(|e| *e == lower) && content.is_some_and(|c| !c.is_empty() && c != "0") {
            return Err(format!("Void element \"{lower}\" cannot have content"));
        }
        Ok(Self::build(tag, attributes, content))
    }

    fn build(tag: &str, attributes: &[(&str, PhpValue)], content: Option<&str>) -> String {
        let tag = tag.to_lowercase();
        let mut prepared = String::new();
        for (key, value) in attributes {
            let whitelisted = legal_empty_attributes().iter().any(|a| a == key);
            if !value.to_php_string().is_empty() || whitelisted {
                if *value == PhpValue::Bool(true) {
                    prepared.push_str(&format!(" {key}"));
                } else {
                    prepared.push_str(&format!(" {key}=\"{}\"", raw2att(&value.to_php_string())));
                }
            }
        }
        if void_elements().iter().any(|e| e == tag.as_str()) {
            return format!("<{tag}{prepared}>");
        }
        format!("<{tag}{prepared}>{}</{tag}>", content.unwrap_or(""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// outputs of PHP HTML::createTag() (framework config: void_elements, legal_empty_attributes)
    #[test]
    fn create_tag_matches_php() {
        let _lock = crate::core::config::config::Config::test_lock();
        {
            assert_eq!(
                HTML::create_tag("A", &[("href", PhpValue::str("/x?a=1&b=\"2\"")), ("title", PhpValue::str("")), ("alt", PhpValue::str("")), ("data-n", PhpValue::Int(0)), ("hidden", PhpValue::Bool(true)), ("x", PhpValue::Bool(false))], Some("t")),
                "<a href=\"/x?a=1&amp;b=&quot;2&quot;\" alt=\"\" data-n=\"0\" hidden>t</a>"
            );
            assert_eq!(HTML::try_create_tag("img", &[("src", PhpValue::str("a.png"))], Some("0")).unwrap(), "<img src=\"a.png\">");
            assert_eq!(HTML::try_create_tag("br", &[], Some("x")).unwrap_err(), "Void element \"br\" cannot have content");
        }
    }
}
