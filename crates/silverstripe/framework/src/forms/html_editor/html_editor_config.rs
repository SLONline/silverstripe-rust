//! `SilverStripe\Forms\HTMLEditor\HTMLEditorConfig` – configuration of the HTML editor behind an HTMLEditorField,
//! and the registry of named configs (`HTMLEditorConfig::get('cms')`).
//!
//! PHP builds the registry per request (static properties, `_config.php` runs at boot). Here the registry is per
//! thread: the config classes, the injector class of HTMLEditorConfig, `default_config_definitions` and the boot
//! hooks of the modules (their `_config.php`) are registered once at startup, and the first access on a thread
//! runs the boot hooks. Configs are shared `Rc`s with interior mutability (PHP objects); `clone_config()` is
//! `clone $config`.
//!
//! Not ported: HTMLEditorSanitiser (the DOM checks of the rule sets).

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{OnceLock, RwLock};

use super::html_editor_attribute_rule::{is_associative, HTMLEditorAttributeRule};
use super::html_editor_element_rule::{HTMLEditorElementRule, GLOBAL_NAME};
use super::html_editor_rule_set::HTMLEditorRuleSet;
use super::text_area_config::{TextAreaConfig, TEXT_AREA_CONFIG};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;

/// PHP class name (`SilverStripe\Forms\HTMLEditor\HTMLEditorConfig`).
pub const HTML_EDITOR_CONFIG: &str = "SilverStripe\\Forms\\HTMLEditor\\HTMLEditorConfig";

/// `HTMLEditorConfig`: the abstract editor configuration (TinyMCEConfig, TextAreaConfig).
pub trait HTMLEditorConfig {
    /// The config as `Any`, for downcasting to its concrete type.
    fn as_any(&self) -> &dyn Any;
    /// PHP class name
    fn class_name(&self) -> &'static str;
    /// `static::$configType`
    fn config_type(&self) -> &'static str;
    /// `static::$schemaComponent`
    fn get_schema_component(&self) -> &'static str;
    /// `clone $this`
    fn clone_config(&self) -> Rc<dyn HTMLEditorConfig>;

    /// `getOption()`: the option's value (`null` when unset).
    fn get_option(&self, key: &str) -> PhpValue;
    /// `setOption()`.
    fn set_option(&self, key: &str, value: PhpValue);
    /// `getOptions()`: all options.
    fn get_options(&self) -> PhpValue;
    /// setOptions(): every option in turn
    fn set_options(&self, options: &PhpValue) {
        for (k, v) in options.entries() {
            self.set_option(&k.to_value().to_php_string(), v.clone());
        }
    }

    /// HTMLEditorConfig::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self)
    }

    /// HTMLEditorConfig::init(): include the editor's requirements
    fn init(&self, _r: &Renderer) {}

    /// `getElementRuleSet()`.
    fn get_element_rule_set(&self) -> HTMLEditorRuleSet;
    /// `setElementRuleSet()`.
    fn set_element_rule_set(&self, ruleset: HTMLEditorRuleSet);

    /// HTMLEditorConfig::getConfigSchemaData()
    fn get_config_schema_data(&self) -> PhpValue {
        get_config_schema_data(self)
    }

    /// `getRows()`: the editor height in rows, if set.
    fn get_rows(&self) -> Option<i64>;
    /// HTMLEditorConfig::setRows()
    fn set_rows(&self, num_rows: i64);
}

/// HTMLEditorConfig::getAttributes()
pub fn get_attributes<C: HTMLEditorConfig + ?Sized>(c: &C) -> PhpValue {
    PhpValue::assoc(vec![("data-editor", PhpValue::str(c.config_type()))])
}

/// HTMLEditorConfig::getConfigSchemaData()
pub fn get_config_schema_data<C: HTMLEditorConfig + ?Sized>(c: &C) -> PhpValue {
    PhpValue::assoc(vec![("attributes", c.get_attributes()), ("editorjs", PhpValue::Null)])
}

/// A config class: `$configClass::create()`
pub type ConfigFactory = fn() -> Rc<dyn HTMLEditorConfig>;

struct Registration {
    classes: Vec<(&'static str, ConfigFactory)>,
    /// Injector: HTMLEditorConfig => class
    injector_class: &'static str,
    /// HTMLEditorConfig.default_config_definitions (merged config)
    definitions: PhpValue,
    /// the modules' `_config.php`
    boot: Vec<fn()>,
}

fn registration() -> &'static RwLock<Registration> {
    static R: OnceLock<RwLock<Registration>> = OnceLock::new();
    R.get_or_init(|| {
        // framework/_config/html.yml and HTMLEditorConfig::$default_config_definitions
        let definitions = PhpValue::json_decode(
            r#"{"cms":{"configClass":"SilverStripe\\Forms\\HTMLEditor\\TextAreaConfig","extraElementRules":{
                "iframe":{"attributes":{"align":true,"frameborder":true,"height":true,"marginheight":true,"marginwidth":true,"name":true,"scrolling":true,"src":true,"width":true}},
                "object":{"attributes":{"data":true,"height":true,"type":true,"width":true}},
                "param":{"attributes":{"name":true,"value":true}},
                "map":{"attributes":{"class":true,"id":true,"name":true}},
                "area":{"attributes":{"alt":true,"coords":true,"href":true,"shape":true,"target":true}}}}}"#,
        )
        .expect("default_config_definitions");
        RwLock::new(Registration {
            classes: vec![(TEXT_AREA_CONFIG, || Rc::new(TextAreaConfig::default()))],
            injector_class: TEXT_AREA_CONFIG,
            definitions,
            boot: vec![],
        })
    })
}

/// Register a config class (`$configClass::create()`)
pub fn register_config_class(class: &'static str, factory: ConfigFactory) {
    let mut r = registration().write().unwrap();
    r.classes.retain(|(c, _)| *c != class);
    r.classes.push((class, factory));
}

/// Injector config: the class created for HTMLEditorConfig
pub fn set_injector_class(class: &'static str) {
    registration().write().unwrap().injector_class = class;
}

/// Merge a YAML fragment into HTMLEditorConfig.default_config_definitions (`{"cms": {"configClass": …}}`)
pub fn merge_default_config_definitions(definitions: &PhpValue) {
    let mut r = registration().write().unwrap();
    let mut merged = r.definitions.clone();
    for (k, v) in definitions.entries() {
        let key = k.to_value().to_php_string();
        let value = match merged.get(&key) {
            Some(existing) => existing.merge(v),
            None => v.clone(),
        };
        merged.set(&key, value);
    }
    r.definitions = merged;
}

/// A module's `_config.php` that customises the registry
pub fn register_boot(f: fn()) {
    registration().write().unwrap().boot.push(f);
}

/// HTMLEditorConfig.default_element_rules (framework/_config/html.yml)
pub fn default_element_rules() -> &'static PhpValue {
    static RULES: OnceLock<PhpValue> = OnceLock::new();
    RULES.get_or_init(|| PhpValue::json_decode(include_str!("default_element_rules.json")).expect("default_element_rules.json"))
}

/// `$configClass::create()`
fn create(class: &str) -> Rc<dyn HTMLEditorConfig> {
    let factory = registration().read().unwrap().classes.iter().find(|(c, _)| *c == class).map(|(_, f)| *f);
    match factory {
        Some(f) => f(),
        // an unknown class: the injector's HTMLEditorConfig
        None => create_injected(),
    }
}

/// `HTMLEditorConfig::create()` (Injector)
fn create_injected() -> Rc<dyn HTMLEditorConfig> {
    let class = registration().read().unwrap().injector_class;
    let factory = registration().read().unwrap().classes.iter().find(|(c, _)| *c == class).map(|(_, f)| *f);
    factory.map(|f| f()).unwrap_or_else(|| Rc::new(TextAreaConfig::default()))
}

#[derive(Default)]
struct Registry {
    booted: bool,
    /// HTMLEditorConfig::$configs
    configs: Vec<(String, Rc<dyn HTMLEditorConfig>)>,
    /// HTMLEditorConfig::$current
    current: String,
    /// HTMLEditorConfig::$current_themes
    current_themes: Vec<String>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

/// the boot hooks of the modules, once per thread
fn ensure_booted() {
    let boot = REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        if r.booted {
            return None;
        }
        r.booted = true;
        Some(registration().read().unwrap().boot.clone())
    });
    for f in boot.into_iter().flatten() {
        f();
    }
}

/// Forget this thread's configs (PHP builds them anew in every request): called before each request, the
/// next use boots them again
pub fn reset() {
    REGISTRY.with(|r| *r.borrow_mut() = Registry::default());
}

fn find(identifier: &str) -> Option<Rc<dyn HTMLEditorConfig>> {
    REGISTRY.with(|r| r.borrow().configs.iter().find(|(id, _)| id == identifier).map(|(_, c)| c.clone()))
}

fn store(identifier: &str, config: Rc<dyn HTMLEditorConfig>) {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        match r.configs.iter_mut().find(|(id, _)| id == identifier) {
            Some(e) => e.1 = config,
            None => r.configs.push((identifier.to_string(), config)),
        }
    });
}

/// HTMLEditorConfig::get($identifier): the named config (created from its predefined definition), or the active
/// one for no identifier
pub fn get(identifier: Option<&str>) -> Rc<dyn HTMLEditorConfig> {
    ensure_booted();
    let Some(identifier) = identifier.filter(|i| !i.is_empty() && *i != "0") else {
        return get_active();
    };
    if let Some(c) = find(identifier) {
        return c;
    }
    let definition = registration().read().unwrap().definitions.get(identifier).cloned();
    let config = match definition {
        // Use predefined configuration if available
        Some(definition) => {
            let config_class = definition.get("configClass").map(|c| c.to_php_string()).unwrap_or_else(|| HTML_EDITOR_CONFIG.to_string());
            let config = create(&config_class);
            store(identifier, config.clone());
            // the element rules of the definition or the configured default for that class
            let mut rules = definition.get("elementRules").cloned().unwrap_or_else(|| default_element_rules().clone());
            if let Some(extra) = definition.get("extraElementRules") {
                rules = rules.merge(extra);
            }
            set_element_rules_from_array(config.as_ref(), &rules).expect("element rules");
            if let Some(options) = definition.get("options") {
                config.set_options(options);
            }
            config
        }
        // Fall back on just creating whatever injector wants us to create
        None => {
            let config = create_injected();
            store(identifier, config.clone());
            set_element_rules_from_array(config.as_ref(), default_element_rules()).expect("element rules");
            config
        }
    };
    config.set_option("editorIdentifier", PhpValue::str(identifier));
    config
}

/// HTMLEditorConfig::set_config()
pub fn set_config(identifier: &str, config: Option<Rc<dyn HTMLEditorConfig>>) -> Option<Rc<dyn HTMLEditorConfig>> {
    ensure_booted();
    match &config {
        Some(c) => {
            store(identifier, c.clone());
            c.set_option("editorIdentifier", PhpValue::str(identifier));
        }
        None => REGISTRY.with(|r| r.borrow_mut().configs.retain(|(id, _)| id != identifier)),
    }
    config
}

/// HTMLEditorConfig::getThemes(): the themes set by setThemes(), else `user_themes` (none configured)
pub fn get_themes() -> Vec<String> {
    REGISTRY.with(|r| r.borrow().current_themes.clone())
}

/// HTMLEditorConfig::setThemes()
pub fn set_themes(themes: Vec<String>) {
    REGISTRY.with(|r| r.borrow_mut().current_themes = themes);
}

/// HTMLEditorConfig::set_active_identifier()
pub fn set_active_identifier(identifier: &str) {
    REGISTRY.with(|r| r.borrow_mut().current = identifier.to_string());
}

/// HTMLEditorConfig::get_active_identifier(): `default_config` ('default') unless set
pub fn get_active_identifier() -> String {
    let current = REGISTRY.with(|r| r.borrow().current.clone());
    if current.is_empty() { "default".into() } else { current }
}

/// HTMLEditorConfig::get_active()
pub fn get_active() -> Rc<dyn HTMLEditorConfig> {
    get(Some(&get_active_identifier()))
}

/// HTMLEditorConfig::set_active()
pub fn set_active(config: Rc<dyn HTMLEditorConfig>) -> Option<Rc<dyn HTMLEditorConfig>> {
    set_config(&get_active_identifier(), Some(config))
}

/// HTMLEditorConfig::get_available_configs_map(): identifier => friendly_name of the configs created so far
pub fn get_available_configs_map() -> Vec<(String, PhpValue)> {
    ensure_booted();
    let configs = REGISTRY.with(|r| r.borrow().configs.clone());
    configs.into_iter().map(|(id, c)| (id, c.get_option("friendly_name"))).collect()
}

/// The identifier `config` is registered under (`HTMLEditorConfig::get($id) === $config`)
pub fn identifier_of(config: &Rc<dyn HTMLEditorConfig>) -> Option<String> {
    ensure_booted();
    let configs = REGISTRY.with(|r| r.borrow().configs.clone());
    configs.into_iter().find(|(_, c)| Rc::ptr_eq(c, config)).map(|(id, _)| id)
}

/// HTMLEditorConfig::setElementRulesFromArray()
pub fn set_element_rules_from_array<C: HTMLEditorConfig + ?Sized>(config: &C, rules_array: &PhpValue) -> Result<(), String> {
    if rules_array.entries().is_empty() {
        config.set_element_rule_set(HTMLEditorRuleSet::new());
        return Ok(());
    }
    if !is_associative(rules_array) {
        return Err("Element rules array must be associative.".into());
    }
    let mut ruleset = HTMLEditorRuleSet::new();
    let mut rules_array = rules_array.clone();
    // The global rule is a bit special
    if let Some(global) = rules_array.get(GLOBAL_NAME).cloned() {
        // Only the 'attributes' key is allowed for the global rule.
        if global.entries().iter().any(|(k, _)| k.to_value().to_php_string() != "attributes") {
            return Err(format!("{GLOBAL_NAME} element rule can only have attributes."));
        }
        add_attribute_rules_to_element_rule(global.get("attributes").unwrap_or(&PhpValue::arr()), ruleset.get_global_rule_mut())?;
        rules_array.remove(GLOBAL_NAME);
    }
    // Add conversion rules first.
    for (name, definition) in rules_array.entries() {
        if !matches!(definition, PhpValue::Array(_)) {
            continue;
        }
        let convert_to = definition.get("convertTo").map(|c| c.to_php_string()).unwrap_or_default();
        // Add the conversion rule if there is one, and if the element to convert to is allowed.
        if !convert_to.is_empty() && rules_array.get(&convert_to).is_some_and(|t| !t.is_null() && *t != PhpValue::Bool(false)) {
            ruleset.add_element_substitution_rule(&name.to_value().to_php_string(), &convert_to)?;
        }
    }
    // Add concrete element rules
    for (name, definition) in rules_array.entries() {
        let name = name.to_value().to_php_string();
        // Allow rules to be disabled through overridden configuration; skip elements slated for conversion
        if matches!(definition, PhpValue::Null | PhpValue::Bool(false)) || definition.get("convertTo").is_some_and(|c| !c.is_null()) {
            continue;
        }
        // Use default rule definition if none is supplied
        let definition = if *definition == PhpValue::Bool(true) { PhpValue::arr() } else { definition.clone() };
        let mut element_rule = HTMLEditorElementRule::from_array(&name, &definition)?;
        if let Some(attributes) = definition.get("attributes") {
            add_attribute_rules_to_element_rule(attributes, &mut element_rule)?;
        }
        ruleset.add_element_rule(element_rule);
    }
    config.set_element_rule_set(ruleset);
    Ok(())
}

/// HTMLEditorConfig::addAttributeRulesToElementRule()
fn add_attribute_rules_to_element_rule(definitions: &PhpValue, element_rule: &mut HTMLEditorElementRule) -> Result<(), String> {
    if definitions.entries().is_empty() {
        return Ok(());
    }
    if !is_associative(definitions) {
        return Err("Attribute rules array must be associative.".into());
    }
    for (name, definition) in definitions.entries() {
        // Allow rules to be disabled through overridden configuration
        if matches!(definition, PhpValue::Null | PhpValue::Bool(false)) {
            continue;
        }
        let definition = if *definition == PhpValue::Bool(true) { PhpValue::arr() } else { definition.clone() };
        element_rule.add_attribute_rule(HTMLEditorAttributeRule::from_array(&name.to_value().to_php_string(), &definition)?);
    }
    Ok(())
}
