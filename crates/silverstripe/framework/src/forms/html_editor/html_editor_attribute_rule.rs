//! `SilverStripe\Forms\HTMLEditor\HTMLEditorAttributeRule` – a rule for an attribute of an element in the
//! HTML editor (TinyMCE valid_elements syntax, HTMLEditorSanitiser).

use super::html_editor_rule_set::HTMLEditorRuleSet;
use crate::php_serialize::PhpValue;

/// `HTMLEditorAttributeRule::VALUE_DEFAULT`: the value is set when the attribute is missing.
pub const VALUE_DEFAULT: &str = "default";
/// `HTMLEditorAttributeRule::VALUE_FORCED`: the value always replaces the attribute's value.
pub const VALUE_FORCED: &str = "forced";
/// `HTMLEditorAttributeRule::VALUE_VALID`: the value(s) are the allowed values.
pub const VALUE_VALID: &str = "valid";

#[derive(Clone, Debug, PartialEq)]
/// `HTMLEditorAttributeRule`: which values an attribute may have, its default or forced value and whether it is required.
pub struct HTMLEditorAttributeRule {
    name: String,
    name_is_pattern: bool,
    default_value: Option<String>,
    forced_value: Option<String>,
    valid_values: Vec<String>,
    is_required: bool,
}

/// `$value` of the constructor: `null|array|string`
#[derive(Clone, Debug)]
pub enum RuleValue {
    /// `null`: no value.
    None,
    /// A single string value.
    One(String),
    /// An array of values.
    List(Vec<String>),
}

impl RuleValue {
    /// a config value (`$ruleArray['value'] ?? null`)
    pub fn from_php(v: Option<&PhpValue>) -> RuleValue {
        match v {
            None | Some(PhpValue::Null) => RuleValue::None,
            Some(PhpValue::Array(a)) => RuleValue::List(a.iter().map(|(_, v)| v.to_php_string()).collect()),
            Some(v) => RuleValue::One(v.to_php_string()),
        }
    }

    /// `(array) $value`
    fn to_list(&self) -> Vec<String> {
        match self {
            RuleValue::None => vec![],
            RuleValue::One(s) => vec![s.clone()],
            RuleValue::List(l) => l.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            RuleValue::None => true,
            RuleValue::One(s) => s.is_empty() || s == "0",
            RuleValue::List(l) => l.is_empty(),
        }
    }
}

impl HTMLEditorAttributeRule {
    /// HTMLEditorAttributeRule::fromArray()
    pub fn from_array(name: &str, rule_array: &PhpValue) -> Result<HTMLEditorAttributeRule, String> {
        if !rule_array.entries().is_empty() && !is_associative(rule_array) {
            return Err("Attribute rule array must be associative.".into());
        }
        let name_is_pattern = HTMLEditorRuleSet::name_is_pattern(name);
        let name = if name_is_pattern { HTMLEditorRuleSet::pattern_to_regex(name) } else { name.to_string() };
        let value_type = rule_array.get("valueType").map(|v| v.to_php_string()).unwrap_or_else(|| VALUE_VALID.into());
        let mut rule = HTMLEditorAttributeRule::new(&name, name_is_pattern, RuleValue::from_php(rule_array.get("value")), &value_type)?;
        if rule_array.get("isRequired").is_some_and(PhpValue::truthy) {
            rule.set_is_required(true);
        }
        Ok(rule)
    }

    /// HTMLEditorAttributeRule::__construct()
    pub fn new(name: &str, name_is_pattern: bool, value: RuleValue, value_type: &str) -> Result<HTMLEditorAttributeRule, String> {
        if name_is_pattern && value_type != VALUE_VALID && !value.is_empty() {
            return Err("Cannot set forced or default values for attributes with regex pattern. Define this rule with explicit attribute names.".into());
        }
        if matches!(value, RuleValue::List(_)) && value_type != VALUE_VALID {
            return Err("$value can only be an array when setting allowed values. Forced or default values must be a single string value.".into());
        }
        let mut rule = HTMLEditorAttributeRule {
            name: name.to_string(),
            name_is_pattern,
            default_value: None,
            forced_value: None,
            valid_values: vec![],
            is_required: false,
        };
        let single = |v: &RuleValue| match v {
            RuleValue::One(s) => Some(s.clone()),
            _ => None,
        };
        if !matches!(value, RuleValue::None) {
            match value_type {
                VALUE_DEFAULT => {
                    rule.default_value = single(&value);
                    rule.valid_values = vec![];
                }
                VALUE_FORCED => {
                    rule.forced_value = single(&value);
                    rule.valid_values = value.to_list();
                }
                VALUE_VALID => rule.valid_values = value.to_list(),
                _ => return Err("$valueType must be one of the HTMLEditorAttributeRule::VALUE_* consts.".into()),
            }
        }
        Ok(rule)
    }

    /// `getName()`: the attribute name, or the regex when the name is a pattern.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// `getNameIsPattern()`.
    pub fn get_name_is_pattern(&self) -> bool {
        self.name_is_pattern
    }

    /// `getDefaultValue()`.
    pub fn get_default_value(&self) -> Option<&str> {
        self.default_value.as_deref()
    }

    /// `getForcedValue()`.
    pub fn get_forced_value(&self) -> Option<&str> {
        self.forced_value.as_deref()
    }

    /// HTMLEditorAttributeRule::hasForcedOrDefaultValue()
    pub fn has_forced_or_default_value(&self) -> bool {
        self.forced_value.is_some() || self.default_value.is_some()
    }

    /// `getValidValues()`: empty means any value is allowed.
    pub fn get_valid_values(&self) -> &[String] {
        &self.valid_values
    }

    /// `setIsRequired()`.
    pub fn set_is_required(&mut self, is_required: bool) -> &mut Self {
        self.is_required = is_required;
        self
    }

    /// `getIsRequired()`.
    pub fn get_is_required(&self) -> bool {
        self.is_required
    }

    /// HTMLEditorAttributeRule::isAttributeAllowed() for the value of a DOMAttr
    pub fn is_attribute_allowed(&self, value: &str) -> bool {
        self.valid_values.is_empty() || self.valid_values.iter().any(|v| v == value)
    }
}

/// ArrayLib::is_associative()
pub fn is_associative(arr: &PhpValue) -> bool {
    let entries = arr.entries();
    !entries.is_empty() && entries.iter().enumerate().any(|(i, (k, _))| *k != crate::php_serialize::Key::Int(i as i64))
}
