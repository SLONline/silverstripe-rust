//! `SilverStripe\Core\Injector\Injector` – the service container: service specs from config
//! (`SilverStripe\Core\Injector\Injector:` in YAML), lazily loaded, resolved through aliases and
//! dotted names, `%$Service` references and `` `ENV_VAR` `` values, singletons cached.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, Key, PhpArray};
use regex::Regex;

use super::factory::{FactoryService, InjectorValue, Service};
use super::injection_creator::{InjectionCreator, Instantiation};
use super::injector_loader::InjectorLoader;
use super::injector_not_found_exception::InjectorNotFoundException;
use super::service_configuration_locator::ServiceConfigurationLocator;
use super::silver_stripe_service_configuration_locator::SilverStripeServiceConfigurationLocator;
use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::core::environment::Environment;
use crate::php_serialize::PhpValue;

/// Injector::SINGLETON
pub const SINGLETON: &str = "singleton";
/// Injector::PROTOTYPE
pub const PROTOTYPE: &str = "prototype";

const INJECTOR_CLASS: &str = "SilverStripe\\Core\\Injector\\Injector";

/// A static factory method (`factory` + `factory_method`): `Class::method(...$params)`
pub type FactoryMethod = fn(&[InjectorValue]) -> Result<Option<Service>, String>;

fn factory_methods() -> &'static std::sync::RwLock<HashMap<String, FactoryMethod>> {
    static R: std::sync::OnceLock<std::sync::RwLock<HashMap<String, FactoryMethod>>> = std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

/// `SilverStripe\Core\Injector\Injector`: the dependency injection container (service specs, singletons, factories).
pub struct Injector {
    /// id => spec
    specs: Mutex<HashMap<String, PhpArray>>,
    /// id => singleton instance
    service_cache: Mutex<HashMap<String, Service>>,
    /// properties set on every object that lacks them (addAutoProperty())
    auto_properties: Mutex<Vec<(String, ConfigValue)>>,
    object_creator: Arc<InjectionCreator>,
    config_locator: Box<dyn ServiceConfigurationLocator>,
    /// the ids being instantiated (PHP caches before injecting, so a cycle needs no guard there)
    in_progress: Mutex<Vec<String>>,
}

impl Clone for Injector {
    /// `clone $injector`: the specs and singletons are shared copies
    fn clone(&self) -> Injector {
        Injector {
            specs: Mutex::new(self.specs.lock().unwrap().clone()),
            service_cache: Mutex::new(self.service_cache.lock().unwrap().clone()),
            auto_properties: Mutex::new(self.auto_properties.lock().unwrap().clone()),
            object_creator: self.object_creator.clone(),
            config_locator: self.config_locator.clone_box(),
            in_progress: Mutex::new(vec![]),
        }
    }
}

impl Default for Injector {
    fn default() -> Self {
        Injector::new()
    }
}

fn arr(pairs: Vec<(&str, ConfigValue)>) -> PhpArray {
    pairs.into_iter().map(|(k, v)| (Key::from_str_key(k), v)).collect()
}

impl Injector {
    /// __construct(): the injector itself is the `Injector` service
    pub fn new() -> Injector {
        let mut specs = HashMap::new();
        specs.insert("Injector".to_string(), arr(vec![("class", ConfigValue::Str(INJECTOR_CLASS.into()))]));
        Injector {
            specs: Mutex::new(specs),
            service_cache: Mutex::new(HashMap::new()),
            auto_properties: Mutex::new(vec![]),
            object_creator: Arc::new(InjectionCreator),
            config_locator: Box::new(SilverStripeServiceConfigurationLocator::new()),
            in_progress: Mutex::new(vec![]),
        }
    }

    /// inst()
    pub fn inst() -> Arc<Injector> {
        InjectorLoader::inst().get_manifest()
    }

    /// nest(): pushes a copy of the active injector
    pub fn nest() -> Arc<Injector> {
        let new = (*Injector::inst()).clone();
        InjectorLoader::inst().push_manifest(new);
        Injector::inst()
    }

    /// unnest()
    pub fn unnest() -> Arc<Injector> {
        let loader = InjectorLoader::inst();
        if loader.count_manifests() <= 1 {
            eprintln!("Unable to unnest root Injector, please make sure you don't have mis-matched nest/unnest");
        } else {
            loader.pop_manifest();
        }
        Injector::inst()
    }

    /// Registers `Class::method` as a static factory method
    pub fn register_factory_method(class: &str, method: &str, f: FactoryMethod) {
        factory_methods().write().unwrap().insert(format!("{}::{}", class.to_lowercase(), method.to_lowercase()), f);
    }

    /// setConfigLocator()
    pub fn set_config_locator(&mut self, locator: Box<dyn ServiceConfigurationLocator>) {
        self.config_locator = locator;
    }

    /// getConfigLocator()
    pub fn get_config_locator(&self) -> &dyn ServiceConfigurationLocator {
        self.config_locator.as_ref()
    }

    /// addAutoProperty($property, $object)
    pub fn add_auto_property(&self, property: &str, value: ConfigValue) -> &Self {
        let mut p = self.auto_properties.lock().unwrap();
        p.retain(|(k, _)| k != property);
        p.push((property.to_string(), value));
        self
    }

    /// load($config): service specs by id (a string spec is the class)
    pub fn load(&self, config: Vec<(Key, ConfigValue)>) -> Result<&Self, String> {
        for (spec_id, spec) in config {
            let mut spec = match spec {
                ConfigValue::Str(s) => arr(vec![("class", ConfigValue::Str(s))]),
                ConfigValue::Array(a) => a,
                _ => PhpArray::new(),
            };
            // class is whatever's explicitly set, or the spec id
            let mut class = spec.get_str("class").filter(|c| !c.is_empty()).cloned();
            if class.is_none() {
                if let Key::Str(s) = &spec_id {
                    class = Some(ConfigValue::Str(s.clone()));
                }
            }
            let Some(class) = class.filter(|c| !c.is_empty()) else { return Err("Missing spec class".into()) };
            spec.insert(Key::from_str_key("class"), class.clone());
            let id = match &spec_id {
                Key::Str(s) => s.clone(),
                Key::Int(_) => spec.get_str("id").map(|v| v.to_php_string()).unwrap_or_else(|| class.to_php_string()),
            };
            let priority = spec.get_str("priority").cloned().unwrap_or(ConfigValue::Int(1));
            // an existing spec of a higher priority wins (and ends the loading, as in PHP)
            if let Some(existing) = self.specs.lock().unwrap().get(&id) {
                if let Some(p) = existing.get_str("priority").filter(|p| !p.is_null()) {
                    if php_gt(p, &priority) {
                        return Ok(self);
                    }
                }
            }
            spec.insert(Key::from_str_key("id"), ConfigValue::Str(id.clone()));
            self.specs.lock().unwrap().insert(id.clone(), spec.clone());
            // an existing instance at this id is replaced at once
            let cached = self.service_cache.lock().unwrap().contains_key(&id);
            if cached {
                let mut spec = spec;
                if let Some(f) = spec.get_str("factory").cloned() {
                    spec.insert(Key::from_str_key("factory"), backtick_value(&f));
                }
                self.instantiate(&spec, Some(&id), None)?;
            }
        }
        Ok(self)
    }

    /// updateSpec($id, $property, $value, $append = true)
    pub fn update_spec(&self, id: &str, property: &str, value: ConfigValue, append: bool) -> Result<(), String> {
        let reload = {
            let mut specs = self.specs.lock().unwrap();
            let Some(spec) = specs.get_mut(id) else { return Ok(()) };
            let Some(ConfigValue::Array(props)) = spec.get_str("properties").cloned() else { return Ok(()) };
            let Some(current) = props.get_str(property).cloned() else { return Ok(()) };
            let mut props = props;
            match current {
                ConfigValue::Array(mut a) if append => {
                    a.push(value);
                    props.insert(Key::from_str_key(property), ConfigValue::Array(a));
                }
                _ => props.insert(Key::from_str_key(property), value),
            }
            spec.insert(Key::from_str_key("properties"), ConfigValue::Array(props));
            self.service_cache.lock().unwrap().contains_key(id)
        };
        if reload {
            self.instantiate(&arr(vec![("class", ConfigValue::Str(id.into()))]), Some(id), None)?;
        }
        Ok(())
    }

    /// convertServiceProperty($value): `%$Service` references resolved, backtick values read
    pub fn convert_service_property(&self, value: &ConfigValue) -> Result<InjectorValue, String> {
        match value {
            ConfigValue::Array(a) => {
                let mut out = vec![];
                for (k, v) in a.iter() {
                    out.push((k.clone(), self.convert_service_property(v)?));
                }
                Ok(InjectorValue::List(out))
            }
            ConfigValue::Str(s) if s.starts_with("%$") => Ok(InjectorValue::Service(self.get(&s[2..], true, vec![])?)),
            ConfigValue::Str(s) => Ok(InjectorValue::Value(parse_backtick_config(s).map(ConfigValue::Str).unwrap_or(ConfigValue::Null))),
            v => Ok(InjectorValue::Value(v.clone())),
        }
    }

    /// instantiate($spec, $id, $type)
    fn instantiate(&self, spec: &PhpArray, id: Option<&str>, type_: Option<&str>) -> Result<Service, String> {
        let class = spec.get_str("class").map(|c| c.to_php_string()).unwrap_or_default();
        let mut params: Vec<InjectorValue> = match spec.get_str("constructor") {
            Some(ConfigValue::Array(a)) => {
                let mut v = vec![];
                for (_, x) in a.iter() {
                    v.push(self.convert_service_property(x)?);
                }
                v
            }
            _ => vec![],
        };
        // a DataObject singleton without constructor params gets the singleton flag
        if type_ != Some(PROTOTYPE) && params.is_empty() && is_subclass_of(&class, "SilverStripe\\ORM\\DataObject") {
            params = vec![InjectorValue::Value(ConfigValue::Null), InjectorValue::Value(ConfigValue::Str("singleton".into()))];
        }
        let id = id.map(str::to_string).or_else(|| spec.get_str("id").map(|v| v.to_php_string()));
        let type_ = type_.map(str::to_string).or_else(|| spec.get_str("type").map(|v| v.to_php_string()));
        let objtype = id.clone().unwrap_or_else(|| class.clone());
        if let Some(i) = &id {
            let mut p = self.in_progress.lock().unwrap();
            if p.contains(i) {
                return Err(format!("Circular reference to the '{i}' service"));
            }
            p.push(i.clone());
        }
        let result = (|| {
            let factory = spec.get_str("factory").map(|f| f.to_php_string()).filter(|f| !f.is_empty());
            let factory_method = spec.get_str("factory_method").map(|f| f.to_php_string()).filter(|f| !f.is_empty());
            let object = match (factory, factory_method) {
                (Some(f), Some(m)) => {
                    // a static factory method is called statically, else on the factory service
                    let key = format!("{}::{}", f.to_lowercase(), m.to_lowercase());
                    let Some(fm) = factory_methods().read().unwrap().get(&key).copied() else {
                        return Err(format!("Factory method \"{f}::{m}\" does not exist."));
                    };
                    fm(&params)?
                }
                (Some(f), None) => {
                    let factory = self.get(&f, true, vec![])?;
                    let Some(fs) = factory.downcast_ref::<FactoryService>() else {
                        return Err(format!("Factory class \"{f}\" does not implement \"SilverStripe\\Core\\Injector\\Factory\" interface."));
                    };
                    Some(fs.0.create(&class, &params)?)
                }
                _ => {
                    let (properties, calls) = self.injections(&objtype, &class)?;
                    Some(self.object_creator.create_with(&Instantiation { class: &class, params: &params, properties: &properties, calls: &calls })?)
                }
            };
            let Some(object) = object else { return Err(InjectorNotFoundException("Factory does not return an object".into()).to_string()) };
            Ok(object)
        })();
        if let Some(i) = &id {
            self.in_progress.lock().unwrap().retain(|x| x != i);
        }
        let object = result?;
        // singletons are cached (not prototypes)
        if let Some(i) = id {
            if type_.as_deref() != Some(PROTOTYPE) {
                self.service_cache.lock().unwrap().insert(i, object.clone());
            }
        }
        Ok(object)
    }

    /// inject(): the spec's properties and calls, the class's `dependencies` config and the auto
    /// properties, converted (given to the constructor of the Rust object)
    #[allow(clippy::type_complexity)]
    fn injections(&self, objtype: &str, class: &str) -> Result<(Vec<(String, InjectorValue)>, Vec<(String, Vec<InjectorValue>)>), String> {
        let spec = self.specs.lock().unwrap().get(objtype).cloned().unwrap_or_default();
        let mut properties: Vec<(String, InjectorValue)> = vec![];
        if let Some(ConfigValue::Array(props)) = spec.get_str("properties").filter(|p| !p.is_empty()) {
            for (k, v) in props.iter() {
                properties.push((k.as_string(), self.convert_service_property(v)?));
            }
        }
        let mut calls = vec![];
        if let Some(ConfigValue::Array(cs)) = spec.get_str("calls").filter(|c| !c.is_empty()) {
            for (_, method) in cs.iter() {
                if method.is_empty() {
                    continue;
                }
                let ConfigValue::Array(m) = method else {
                    return Err("'calls' entries in service definition should be 1 or 2 element arrays.".into());
                };
                if m.get(&Key::Int(0)).is_none() || m.get(&Key::Int(2)).is_some() {
                    return Err("'calls' entries in service definition should be 1 or 2 element arrays.".into());
                }
                let Some(ConfigValue::Str(name)) = m.get(&Key::Int(0)) else {
                    return Err("1st element of a 'calls' entry should be a string".into());
                };
                let args = match m.get(&Key::Int(1)) {
                    None | Some(ConfigValue::Null) => vec![],
                    Some(ConfigValue::Array(a)) => {
                        let mut v = vec![];
                        for (_, x) in a.iter() {
                            v.push(self.convert_service_property(x)?);
                        }
                        v
                    }
                    Some(_) => return Err("2nd element of a 'calls' entry should an arguments array".into()),
                };
                calls.push((name.clone(), args));
            }
        }
        // the class's `dependencies` (where no property of that name is set)
        if let Some(ConfigValue::Array(deps)) = Config::inst().get(class, Some("dependencies"), Exclude::NONE) {
            for (k, v) in deps.iter() {
                let name = k.as_string();
                if !properties.iter().any(|(p, _)| *p == name) {
                    properties.push((name, self.convert_service_property(v)?));
                }
            }
        }
        let autos = self.auto_properties.lock().unwrap().clone();
        for (name, v) in autos {
            if !properties.iter().any(|(p, _)| *p == name) {
                properties.push((name, self.convert_service_property(&v)?));
            }
        }
        Ok((properties, calls))
    }

    /// has($name)
    pub fn has(&self, name: &str) -> bool {
        self.get_service_name(name).is_some()
    }

    /// getServiceName($name): the exact service name, or that of a dotted parent
    pub fn get_service_name(&self, name: &str) -> Option<String> {
        if self.get_service_spec(name, false).is_some() {
            return Some(name.to_string());
        }
        // a compound name (a dot not at the start)
        match name.rfind('.') {
            Some(p) if name.find('.').is_some_and(|f| f > 0) => self.get_service_name(&name[..p]),
            _ => None,
        }
    }

    /// registerService($service, $replace): `register_at` is the service name (get_class() in PHP)
    pub fn register_service(&self, service: Service, class: &str, replace: Option<&str>) -> &Self {
        let register_at = replace.unwrap_or(class).to_string();
        self.specs.lock().unwrap().insert(register_at.clone(), arr(vec![("class", ConfigValue::Str(class.into()))]));
        self.service_cache.lock().unwrap().insert(register_at, service);
        self
    }

    /// unregisterNamedObject($name)
    pub fn unregister_named_object(&self, name: &str) -> &Self {
        self.service_cache.lock().unwrap().remove(name);
        self.specs.lock().unwrap().remove(name);
        self
    }

    /// unregisterObjects($types): the cached services whose spec class is (a subclass of) a type
    pub fn unregister_objects(&self, types: &[&str]) -> Result<&Self, String> {
        let ids: Vec<String> = self.service_cache.lock().unwrap().keys().cloned().collect();
        for id in ids {
            let class = self.specs.lock().unwrap().get(&id).and_then(|s| s.get_str("class").map(|c| c.to_php_string())).unwrap_or_else(|| id.clone());
            for t in types {
                if t.eq_ignore_ascii_case("object") {
                    return Err("Global unregistration is not allowed".into());
                }
                if class.eq_ignore_ascii_case(t) || is_subclass_of(&class, t) {
                    self.unregister_named_object(&id);
                    break;
                }
            }
        }
        Ok(self)
    }

    /// get($name, $asSingleton = true, $constructorArgs = [])
    pub fn get(&self, name: &str, as_singleton: bool, constructor_args: Vec<InjectorValue>) -> Result<Service, String> {
        self.get_named_service(name, as_singleton, constructor_args)
            .map_err(|e| if e.is_empty() { InjectorNotFoundException(format!("The '{name}' service could not be found")).to_string() } else { e })
    }

    /// getNamedService()
    fn get_named_service(&self, name: &str, as_singleton: bool, constructor_args: Vec<InjectorValue>) -> Result<Service, String> {
        let (name, args) = normalise_arguments(name, constructor_args);
        let (name, mut spec) = self.get_service_named_spec(&name, &args);
        let type_ = if as_singleton { spec.get_str("type").map(|t| t.to_php_string()).unwrap_or_else(|| SINGLETON.into()) } else { PROTOTYPE.into() };
        if type_ == SINGLETON {
            if let Some(s) = self.service_cache.lock().unwrap().get(&name) {
                return Ok(s.clone());
            }
        }
        let mut prototype_args = None;
        if type_ == PROTOTYPE && !args.is_empty() {
            // passed in args are already normalised (no service references)
            prototype_args = Some(args);
        }
        if let Some(f) = spec.get_str("factory").cloned() {
            spec.insert(Key::from_str_key("factory"), backtick_value(&f));
        }
        match prototype_args {
            Some(args) => self.instantiate_with_args(&spec, &name, &type_, args),
            None => self.instantiate(&spec, Some(&name), Some(&type_)),
        }
    }

    /// instantiate() with constructor args given by the caller
    fn instantiate_with_args(&self, spec: &PhpArray, name: &str, type_: &str, args: Vec<InjectorValue>) -> Result<Service, String> {
        let class = spec.get_str("class").map(|c| c.to_php_string()).unwrap_or_default();
        if let (Some(f), Some(m)) = (spec.get_str("factory"), spec.get_str("factory_method")) {
            let key = format!("{}::{}", f.to_php_string().to_lowercase(), m.to_php_string().to_lowercase());
            let Some(fm) = factory_methods().read().unwrap().get(&key).copied() else {
                return Err(format!("Factory method \"{}::{}\" does not exist.", f.to_php_string(), m.to_php_string()));
            };
            return fm(&args)?.ok_or_else(|| "Factory does not return an object".to_string());
        }
        if let Some(f) = spec.get_str("factory").map(|f| f.to_php_string()).filter(|f| !f.is_empty()) {
            let factory = self.get(&f, true, vec![])?;
            let Some(fs) = factory.downcast_ref::<FactoryService>() else {
                return Err(format!("Factory class \"{f}\" does not implement \"SilverStripe\\Core\\Injector\\Factory\" interface."));
            };
            return fs.0.create(&class, &args);
        }
        let _ = type_;
        let (properties, calls) = self.injections(name, &class)?;
        self.object_creator.create_with(&Instantiation { class: &class, params: &args, properties: &properties, calls: &calls })
    }

    /// getServiceNamedSpec($name, $constructorArgs): the spec, or one made up for the class
    fn get_service_named_spec(&self, name: &str, constructor_args: &[InjectorValue]) -> (String, PhpArray) {
        match self.get_service_spec(name, true) {
            Some(spec) => (self.get_service_name(name).unwrap_or_else(|| name.to_string()), spec),
            None => {
                let _ = constructor_args;
                (name.to_string(), arr(vec![("class", ConfigValue::Str(name.to_string())), ("constructor", ConfigValue::Array(PhpArray::new()))]))
            }
        }
    }

    /// getServiceSpec($name, $inherit = true): the loaded spec, loaded from config on demand,
    /// else (inheriting) the spec of the dotted parent name
    pub fn get_service_spec(&self, name: &str, inherit: bool) -> Option<PhpArray> {
        if let Some(s) = self.specs.lock().unwrap().get(name) {
            return Some(s.clone());
        }
        if let Some(config) = self.config_locator.locate_config_for(name) {
            let _ = self.load(vec![(Key::Str(name.to_string()), config)]);
            if let Some(s) = self.specs.lock().unwrap().get(name) {
                return Some(s.clone());
            }
        }
        if !inherit || !name.find('.').is_some_and(|p| p > 0) {
            return None;
        }
        let p = name.rfind('.').unwrap();
        self.get_service_spec(&name[..p], true)
    }

    /// The value Injector::get() sets on the service's property (its spec's `properties`), with
    /// backtick values read from the environment; services the Rust code builds itself take their
    /// configured properties from here
    pub fn get_service_property(&self, name: &str, property: &str) -> Option<ConfigValue> {
        fn resolve(v: &ConfigValue) -> ConfigValue {
            match v {
                ConfigValue::Array(a) => ConfigValue::Array(a.iter().map(|(k, v)| (k.clone(), resolve(v))).collect()),
                ConfigValue::Str(s) if !s.starts_with("%$") => parse_backtick_config(s).map(ConfigValue::Str).unwrap_or(ConfigValue::Null),
                v => v.clone(),
            }
        }
        let spec = self.get_service_spec(name, true)?;
        let ConfigValue::Array(props) = spec.get_str("properties")? else { return None };
        props.get_str(property).map(resolve)
    }

    /// create($name, ...$args)
    pub fn create(&self, name: &str, args: Vec<InjectorValue>) -> Result<Service, String> {
        self.create_with_args(name, args)
    }

    /// createWithArgs($name, $constructorArgs)
    pub fn create_with_args(&self, name: &str, args: Vec<InjectorValue>) -> Result<Service, String> {
        self.get(name, false, args)
    }

    /// The loaded specs (for inspection)
    pub fn get_specs(&self) -> Vec<(String, PhpArray)> {
        self.specs.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}

/// normaliseArguments($name, $args): `%$Name`, and `Name(args)` specs
pub fn normalise_arguments(name: &str, args: Vec<InjectorValue>) -> (String, Vec<InjectorValue>) {
    let mut name = name.strip_prefix("%$").unwrap_or(name).to_string();
    let mut args = args;
    if name.contains('(') {
        let (n, extra) = ClassInfo::parse_class_spec(&name);
        let extra: Vec<InjectorValue> = extra.iter().map(|v| InjectorValue::Value(json_to_config(v))).collect();
        if args.is_empty() {
            args = extra;
        } else {
            args.extend(extra);
        }
        name = n;
    }
    (name.trim().to_string(), args)
}

fn json_to_config(v: &serde_json::Value) -> ConfigValue {
    match v {
        serde_json::Value::Null => ConfigValue::Null,
        serde_json::Value::Bool(b) => ConfigValue::Bool(*b),
        serde_json::Value::Number(n) => n.as_i64().map(ConfigValue::Int).unwrap_or_else(|| ConfigValue::Float(n.as_f64().unwrap_or(0.0))),
        serde_json::Value::String(s) => ConfigValue::Str(s.clone()),
        serde_json::Value::Array(a) => ConfigValue::Array(a.iter().enumerate().map(|(i, v)| (Key::Int(i as i64), json_to_config(v))).collect()),
        serde_json::Value::Object(o) => ConfigValue::Array(o.iter().map(|(k, v)| (Key::from_str_key(k), json_to_config(v))).collect()),
    }
}

/// parseBacktickConfig() of a config value (strings only; null when all variables are missing)
fn backtick_value(v: &ConfigValue) -> ConfigValue {
    match v {
        ConfigValue::Str(s) => parse_backtick_config(s).map(ConfigValue::Str).unwrap_or(ConfigValue::Null),
        o => o.clone(),
    }
}

/// parseBacktickConfig($value): `` `VAR` `` replaced by the environment variable (or constant);
/// null when the whole value was backticked variables that are all missing
pub fn parse_backtick_config(value: &str) -> Option<String> {
    static WHOLE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static NAME: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let whole = WHOLE.get_or_init(|| Regex::new(r"(?s)^`.+`$").unwrap());
    let name_re = NAME.get_or_init(|| Regex::new(r"`([^`]+)`").unwrap());
    let mut value = value.to_string();
    let mut has_backticks = false;
    let mut all_missing = true;
    if whole.is_match(&value) {
        has_backticks = true;
        let names: Vec<String> = name_re.captures_iter(&value).map(|c| c[1].to_string()).collect();
        for name in names {
            let val = match Environment::get_env(&name) {
                Some(v) => php_value_string(&v),
                None => String::new(),
            };
            value = value.replace(&format!("`{name}`"), &val);
            if !val.is_empty() && val != "0" {
                all_missing = false;
            }
        }
    }
    if has_backticks && all_missing && value.is_empty() {
        return None;
    }
    Some(value)
}

fn php_value_string(v: &PhpValue) -> String {
    match v {
        PhpValue::Str(s) => s.clone(),
        PhpValue::Int(i) => i.to_string(),
        PhpValue::Bool(true) => "1".into(),
        PhpValue::Bool(false) | PhpValue::Null => String::new(),
        PhpValue::Float(f) => f.to_string(),
        _ => String::new(),
    }
}

/// `$a > $b` of two config values (numbers, else strings)
fn php_gt(a: &ConfigValue, b: &ConfigValue) -> bool {
    let num = |v: &ConfigValue| match v {
        ConfigValue::Int(i) => Some(*i as f64),
        ConfigValue::Float(f) => Some(*f),
        ConfigValue::Bool(b) => Some(*b as i64 as f64),
        ConfigValue::Null => Some(0.0),
        ConfigValue::Str(s) => s.trim().parse().ok(),
        _ => None,
    };
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x > y,
        _ => a.to_php_string() > b.to_php_string(),
    }
}

/// is_subclass_of($class, $parent) over the manifest
fn is_subclass_of(class: &str, parent: &str) -> bool {
    let a = ClassInfo::ancestry(class);
    a.len() > 1 && a[..a.len() - 1].iter().any(|(l, _)| *l == parent.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backticks() {
        Environment::set_env("SS_INJ_TEST_A", PhpValue::Str("x".into()));
        assert_eq!(parse_backtick_config("`SS_INJ_TEST_A`").as_deref(), Some("x"));
        assert_eq!(parse_backtick_config("`SS_INJ_TEST_MISSING`"), None);
        assert_eq!(parse_backtick_config("`SS_INJ_TEST_A`:`SS_INJ_TEST_MISSING`").as_deref(), Some("x:"));
        assert_eq!(parse_backtick_config("plain").as_deref(), Some("plain"));
    }

    struct Thing {
        name: String,
        has_dep: bool,
        args: usize,
    }

    fn make_thing(i: &Instantiation) -> Result<Service, String> {
        let name = i.properties.iter().find(|(k, _)| k == "Name").and_then(|(_, v)| match v {
            InjectorValue::Value(ConfigValue::Str(s)) => Some(s.clone()),
            _ => None,
        });
        let has_dep = i.properties.iter().any(|(k, v)| k == "Dep" && matches!(v, InjectorValue::Service(_)));
        Ok(Arc::new(Thing { name: name.unwrap_or_default(), has_dep, args: i.params.len() }))
    }

    #[test]
    fn instantiates_specs() {
        InjectionCreator::register("Test\\Thing", make_thing);
        InjectionCreator::register("Test\\Other", make_thing);
        Environment::set_env("SS_INJ_TEST_NAME", PhpValue::Str("from-env".into()));
        let inj = Injector::new();
        let spec = |pairs: Vec<(&str, ConfigValue)>| ConfigValue::Array(arr(pairs));
        inj.load(vec![
            (Key::Str("Thing".into()), spec(vec![
                ("class", ConfigValue::Str("Test\\Thing".into())),
                ("properties", spec(vec![("Name", ConfigValue::Str("`SS_INJ_TEST_NAME`".into())), ("Dep", ConfigValue::Str("%$Other".into()))])),
            ])),
            (Key::Str("Other".into()), ConfigValue::Str("Test\\Other".into())),
        ])
        .unwrap();
        let a = inj.get("Thing", true, vec![]).unwrap();
        let b = inj.get("Thing", true, vec![]).unwrap();
        assert!(Arc::ptr_eq(&a, &b), "a singleton is cached");
        let t = a.downcast::<Thing>().unwrap();
        assert_eq!(t.name, "from-env");
        assert!(t.has_dep);
        let p = inj.create("Thing", vec![InjectorValue::Value(ConfigValue::Int(1))]).unwrap();
        assert!(!Arc::ptr_eq(&b, &p), "a prototype is new");
        assert_eq!(p.downcast::<Thing>().unwrap().args, 1);
        assert_eq!(inj.get_service_name("Thing.sub").as_deref(), Some("Thing"));
        assert!(inj.get("Test\\Missing", true, vec![]).unwrap_err().contains("does not exist"));
    }

    /// Writes the specs of the services named in $SS_INJECTOR_NAMES (one per line) as JSON
    #[test]
    #[ignore]
    fn dump_service_specs() {
        let (Ok(names), Ok(out)) = (std::env::var("SS_INJECTOR_NAMES"), std::env::var("SS_INJECTOR_DUMP")) else { return };
        let inj = Injector::new();
        let mut rows = vec![];
        for name in std::fs::read_to_string(names).unwrap().lines() {
            let spec = inj.get_service_spec(name, true).map(|s| ConfigValue::Array(s).to_json()).unwrap_or_else(|| "null".into());
            let sname = inj.get_service_name(name).map(|s| format!("{s:?}")).unwrap_or_else(|| "null".into());
            rows.push(format!("{name:?}:[{sname},{spec},{}]", inj.has(name)));
        }
        std::fs::write(out, format!("{{{}}}", rows.join(","))).unwrap();
    }
}
