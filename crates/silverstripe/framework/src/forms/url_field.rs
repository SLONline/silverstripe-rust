//! `SilverStripe\Forms\UrlField` – a TextField validated with Symfony's `Url` constraint.
//!
//! The constraint is a simplified port of Symfony's Url pattern: the protocol (or `//` with a relative
//! protocol), an optional user info, a host (a dotted domain, `localhost`, an IPv4 or a bracketed IPv6
//! address), an optional port, then a path, query or fragment without white space.

use super::form_field::{self, FormFieldTrait};
use super::text_field::{self, TextField, TEXT_FIELD};
use super::validation::{ValidationResult, CAST_TEXT, TYPE_ERROR};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Forms\UrlField`.
pub const URL_FIELD: &str = "SilverStripe\\Forms\\UrlField";
const ANCESTRY: &[&str] = &[URL_FIELD, TEXT_FIELD, form_field::FORM_FIELD];

/// UrlField.default_protocols
const DEFAULT_PROTOCOLS: &[&str] = &["https", "http"];
/// UrlField.default_allow_relative_protocol
const DEFAULT_ALLOW_RELATIVE_PROTOCOL: bool = false;

/// `UrlField`: a TextField validated with Symfony's `Url` constraint.
#[derive(Clone)]
pub struct UrlField {
    /// The parent class part (`TextField`); PHP inheritance is modelled by embedding.
    pub text_field: TextField,
    protocols: Vec<String>,
    allow_relative_protocol: Option<bool>,
}

impl UrlField {
    /// `UrlField::__construct($name, $title = null, $value = '', $maxLength = null)` (TextField constructor).
    pub fn new(name: &str, title: Option<PhpValue>, value: PhpValue, max_length: Option<i64>) -> UrlField {
        let mut f = UrlField { text_field: TextField::parent(name, title, max_length), protocols: vec![], allow_relative_protocol: None };
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// setAllowedProtocols()
    pub fn set_allowed_protocols(&mut self, protocols: Vec<String>) {
        self.protocols = protocols;
    }

    /// getAllowedProtocols()
    pub fn get_allowed_protocols(&self) -> Vec<String> {
        if self.protocols.is_empty() {
            return DEFAULT_PROTOCOLS.iter().map(|p| p.to_string()).collect();
        }
        self.protocols.clone()
    }

    /// setAllowRelativeProtocol()
    pub fn set_allow_relative_protocol(&mut self, allow: Option<bool>) {
        self.allow_relative_protocol = allow;
    }

    /// getAllowRelativeProtocol()
    pub fn get_allow_relative_protocol(&self) -> bool {
        self.allow_relative_protocol.unwrap_or(DEFAULT_ALLOW_RELATIVE_PROTOCOL)
    }
}

/// Symfony `Url` constraint (protocols, relativeProtocol)
pub fn is_valid_url(value: &str, protocols: &[String], relative_protocol: bool) -> bool {
    let protocols: Vec<String> = protocols.iter().map(|p| regex::escape(p)).collect();
    let scheme = if relative_protocol {
        format!("(?:(?:{}):)?//", protocols.join("|"))
    } else {
        format!("(?:{})://", protocols.join("|"))
    };
    let pattern = format!(
        r"(?i)^{scheme}(?:[\pL\pN\-._~!$&'()*+,;=:%]+@)?(?:(?:[\pL\pN\pS\-_]+\.)+[\pL\pN\-]{{2,63}}\.?|localhost|\d{{1,3}}(?:\.\d{{1,3}}){{3}}|\[[0-9a-f:.]+\])(?::\d+)?(?:[/?#]\S*)?$"
    );
    regex::Regex::new(&pattern).is_ok_and(|re| re.is_match(value))
}

impl FormFieldTrait for UrlField {
    crate::form_field_boilerplate!(text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// UrlField::Type()
    fn type_(&self) -> Option<String> {
        Some("text url".into())
    }
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.text_field)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        text_field::get_schema_data_defaults(self, &self.text_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
    /// UrlField::validate(): the Url constraint, then parent::validate()
    fn validate(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        let value = self.get_value();
        let s = value.to_php_string();
        if !value.is_null() && !s.is_empty() {
            let protocols = self.get_allowed_protocols();
            if !is_valid_url(&s, &protocols, self.get_allow_relative_protocol()) {
                let message = t.t(
                    &format!("{URL_FIELD}.INVALID_WITH_PROTOCOL"),
                    "Please enter a valid URL including a protocol, e.g {protocol}://example.com",
                    &[("protocol", protocols[0].clone())],
                );
                result.add_field_error_cast(&self.get_name(), &message, TYPE_ERROR, CAST_TEXT);
            }
        }
        result.combine_and(&form_field::validate(self, t));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let p = vec!["https".to_string(), "http".to_string()];
        assert!(is_valid_url("https://example.com", &p, false));
        assert!(is_valid_url("http://example.com/a?b=c#d", &p, false));
        assert!(!is_valid_url("//example.com", &p, false));
        assert!(is_valid_url("//example.com", &p, true));
        assert!(!is_valid_url("ftp://example.com", &p, false));
        assert!(!is_valid_url("example.com", &p, true));
    }
}
