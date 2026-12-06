//! `SilverStripe\Forms\HTMLEditor\HTMLEditorElementRule` – a rule for an element in the HTML editor: its
//! attribute rules and how empty elements are treated.
//!
//! The global rule (setGlobalRule() of HTMLEditorRuleSet::addElementRule(): the rule set's global rule object) is
//! not kept here: the DOM checks get it from the rule set.

use super::html_editor_attribute_rule::{is_associative, HTMLEditorAttributeRule};
use super::html_editor_rule_set::HTMLEditorRuleSet;
use html5::dom::{Dom, NodeData, NodeId};
use crate::php_serialize::PhpValue;

/// HTMLEditorElementRule::GLOBAL_NAME
pub const GLOBAL_NAME: &str = "_global";

#[derive(Clone, Debug, PartialEq)]
/// `HTMLEditorElementRule`: an allowed element with its attribute rules and empty-element handling.
pub struct HTMLEditorElementRule {
    name: String,
    name_is_pattern: bool,
    /// `$attributeRules` / `$attributePatternRules` (PHP arrays keyed by name: insertion order)
    attribute_rules: Vec<HTMLEditorAttributeRule>,
    attribute_pattern_rules: Vec<HTMLEditorAttributeRule>,
    required_attribute_rules: Vec<String>,
    pad_empty: bool,
    remove_if_empty: bool,
    remove_if_no_attributes: bool,
}

/// `$arr[$rule->getName()] = $rule`
fn upsert(list: &mut Vec<HTMLEditorAttributeRule>, rule: HTMLEditorAttributeRule) {
    match list.iter_mut().find(|r| r.get_name() == rule.get_name()) {
        Some(r) => *r = rule,
        None => list.push(rule),
    }
}

impl HTMLEditorElementRule {
    /// HTMLEditorElementRule::fromArray()
    pub fn from_array(name: &str, rule_array: &PhpValue) -> Result<HTMLEditorElementRule, String> {
        if !rule_array.entries().is_empty() && !is_associative(rule_array) {
            return Err("Element rule array must be associative.".into());
        }
        let name_is_pattern = HTMLEditorRuleSet::name_is_pattern(name);
        let name = if name_is_pattern { HTMLEditorRuleSet::pattern_to_regex(name) } else { name.to_string() };
        let flag = |k: &str| rule_array.get(k).is_some_and(PhpValue::truthy);
        Ok(HTMLEditorElementRule::new(&name, name_is_pattern, flag("padEmpty"), flag("removeIfEmpty"), flag("removeIfNoAttributes")))
    }

    /// HTMLEditorElementRule::__construct()
    pub fn new(name: &str, name_is_pattern: bool, pad_empty: bool, remove_if_empty: bool, remove_if_no_attributes: bool) -> HTMLEditorElementRule {
        HTMLEditorElementRule {
            name: name.to_string(),
            name_is_pattern,
            attribute_rules: vec![],
            attribute_pattern_rules: vec![],
            required_attribute_rules: vec![],
            pad_empty,
            remove_if_empty,
            remove_if_no_attributes,
        }
    }

    /// `getName()`: the element name, or the regex when the name is a pattern.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// `getNameIsPattern()`.
    pub fn get_name_is_pattern(&self) -> bool {
        self.name_is_pattern
    }

    /// HTMLEditorElementRule::getAttributeRules(): the named rules, then the pattern rules
    pub fn get_attribute_rules(&self) -> Vec<&HTMLEditorAttributeRule> {
        self.attribute_rules.iter().chain(self.attribute_pattern_rules.iter()).collect()
    }

    /// `getPadEmpty()`: pad an empty element with `&nbsp;`.
    pub fn get_pad_empty(&self) -> bool {
        self.pad_empty
    }

    /// `getRemoveIfEmpty()`: remove the element when it has no content.
    pub fn get_remove_if_empty(&self) -> bool {
        self.remove_if_empty
    }

    /// `getRemoveIfNoAttributes()`: remove the element when it has no attributes.
    pub fn get_remove_if_no_attributes(&self) -> bool {
        self.remove_if_no_attributes
    }

    /// HTMLEditorElementRule::addAttributeRule()
    pub fn add_attribute_rule(&mut self, rule: HTMLEditorAttributeRule) -> &mut Self {
        let name = rule.get_name().to_string();
        self.required_attribute_rules.retain(|n| *n != name);
        if rule.get_is_required() {
            self.required_attribute_rules.push(name);
        }
        if rule.get_name_is_pattern() {
            upsert(&mut self.attribute_pattern_rules, rule);
        } else {
            upsert(&mut self.attribute_rules, rule);
        }
        self
    }

    /// HTMLEditorElementRule::removeAttributeRule(). PHP unsets the rules of an undefined `$elementRule`, so the
    /// rule stays (kept 1:1).
    pub fn remove_attribute_rule(&mut self, _rule_name: &str) -> &mut Self {
        self
    }

    /// HTMLEditorElementRule::isElementAllowed()
    pub fn is_element_allowed(&self, dom: &Dom, el: NodeId) -> bool {
        // a required attribute with a forced or default value counts as present
        if !self.required_attribute_rules.is_empty() {
            let has_match = self.required_attribute_rules.iter().any(|name| {
                let rule = self.attribute_rules.iter().chain(self.attribute_pattern_rules.iter()).find(|r| r.get_name() == name);
                rule.is_some_and(|r| r.has_forced_or_default_value()) || dom.attr(el, name).is_some_and(php_truthy)
            });
            if !has_match {
                return false;
            }
        }
        let has_attributes = matches!(&dom.nodes[el].data, NodeData::Element { attrs, .. } if !attrs.is_empty());
        if self.remove_if_no_attributes && !has_attributes && !self.has_default_attribute_values() {
            return false;
        }
        if self.remove_if_empty && dom.nodes[el].children.is_empty() {
            return false;
        }
        true
    }

    /// HTMLEditorElementRule::isAttributeAllowed() for an attribute `$name="$value"`; `global` is the global rule
    /// linked by the rule set (None for the global rule itself)
    pub fn is_attribute_allowed(&self, name: &str, value: &str, global: Option<&HTMLEditorElementRule>) -> bool {
        self.get_rule_for_attribute(name, global).is_some_and(|r| r.is_attribute_allowed(value))
    }

    /// HTMLEditorElementRule::getRuleForAttribute()
    pub fn get_rule_for_attribute<'a>(&'a self, name: &str, global: Option<&'a HTMLEditorElementRule>) -> Option<&'a HTMLEditorAttributeRule> {
        self.get_own_rule_for_attribute(name).or_else(|| global.and_then(|g| g.get_own_rule_for_attribute(name)))
    }

    /// HTMLEditorElementRule::hasDefaultAttributeValues()
    fn has_default_attribute_values(&self) -> bool {
        self.get_attribute_rules().iter().any(|r| r.has_forced_or_default_value())
    }

    /// HTMLEditorElementRule::getRuleForAttribute() without the global rule fallback
    pub fn get_own_rule_for_attribute(&self, name: &str) -> Option<&HTMLEditorAttributeRule> {
        if let Some(r) = self.attribute_rules.iter().find(|r| r.get_name() == name) {
            return Some(r);
        }
        self.attribute_pattern_rules.iter().find(|r| super::html_editor_rule_set::preg_match(r.get_name(), name))
    }
}

/// A DOMElement::getAttribute() value in a PHP boolean context ("" and "0" are false)
pub fn php_truthy(v: &str) -> bool {
    !v.is_empty() && v != "0"
}
