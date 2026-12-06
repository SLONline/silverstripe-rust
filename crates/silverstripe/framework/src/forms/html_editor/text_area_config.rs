//! `SilverStripe\Forms\HTMLEditor\TextAreaConfig` – a plain textarea as the "editor".

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::html_editor_config::{self, HTMLEditorConfig};
use super::html_editor_rule_set::HTMLEditorRuleSet;
use crate::php_serialize::PhpValue;

/// PHP class name (`SilverStripe\Forms\HTMLEditor\TextAreaConfig`).
pub const TEXT_AREA_CONFIG: &str = "SilverStripe\\Forms\\HTMLEditor\\TextAreaConfig";

#[derive(Clone)]
/// `TextAreaConfig`: the HTMLEditorConfig of a plain textarea.
pub struct TextAreaConfig {
    ruleset: RefCell<Option<HTMLEditorRuleSet>>,
    options: RefCell<PhpValue>,
    rows: Cell<Option<i64>>,
}

impl Default for TextAreaConfig {
    fn default() -> Self {
        TextAreaConfig { ruleset: RefCell::new(None), options: RefCell::new(PhpValue::arr()), rows: Cell::new(None) }
    }
}

impl HTMLEditorConfig for TextAreaConfig {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn class_name(&self) -> &'static str {
        TEXT_AREA_CONFIG
    }
    fn config_type(&self) -> &'static str {
        "textarea"
    }
    fn get_schema_component(&self) -> &'static str {
        "TextField"
    }
    fn clone_config(&self) -> Rc<dyn HTMLEditorConfig> {
        Rc::new(self.clone())
    }
    fn get_option(&self, key: &str) -> PhpValue {
        self.options.borrow().get(key).cloned().unwrap_or(PhpValue::Null)
    }
    fn set_option(&self, key: &str, value: PhpValue) {
        self.options.borrow_mut().set(key, value);
    }
    fn get_options(&self) -> PhpValue {
        self.options.borrow().clone()
    }
    /// TextAreaConfig::setOptions(): array_merge
    fn set_options(&self, options: &PhpValue) {
        let merged = self.get_options().merge(options);
        *self.options.borrow_mut() = merged;
    }
    /// TextAreaConfig::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        html_editor_config::get_attributes(self).merge(&PhpValue::assoc(vec![("rows", self.rows.get().into())]))
    }
    fn get_element_rule_set(&self) -> HTMLEditorRuleSet {
        self.ruleset.borrow().clone().unwrap_or_default()
    }
    fn set_element_rule_set(&self, ruleset: HTMLEditorRuleSet) {
        *self.ruleset.borrow_mut() = Some(ruleset);
    }
    fn get_rows(&self) -> Option<i64> {
        self.rows.get()
    }
    fn set_rows(&self, num_rows: i64) {
        self.rows.set(Some(num_rows));
    }
}
