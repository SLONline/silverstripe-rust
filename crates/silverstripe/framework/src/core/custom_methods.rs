//! `SilverStripe\Core\CustomMethods` – methods added to a class at runtime (`__call()`): from the
//! objects in a property (addMethodsFrom()), wrappers around another method (addWrapperMethod())
//! and callbacks (addCallbackMethod()). The table is static, per lower-cased class, and defined
//! lazily on the first lookup (defineMethods()).
//!
//! PHP mixes the trait into the class; Rust keeps its instance state in a [`CustomMethods`] the
//! object embeds and reaches the object through [`MethodObject`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use super::extension::{ExtensionInstance, Owner};
use crate::php_serialize::PhpValue;

/// `function ($inst, $args)` of a callback method
pub type MethodCallback = Arc<dyn Fn(&dyn MethodObject, &mut Vec<PhpValue>) -> Result<PhpValue, String> + Send + Sync>;

/// A registered defineMethods() callback (`registerExtraMethodCallback()`)
pub type MethodRegister = Arc<dyn Fn(&dyn MethodObject) + Send + Sync>;

/// One `$extra_methods` entry
#[derive(Clone)]
pub enum ExtraMethod {
    /// `['callback' => $callback]`
    Callback(MethodCallback),
    /// `['property' => $property, 'index' => $index]`
    Property {
        /// The property holding the object (or array of objects).
        property: String,
        /// The array index of the object in the property, if any.
        index: Option<String>,
    },
    /// `['wrap' => $wrap, 'method' => $method]`
    Wrap {
        /// The method called, with the added method's name prepended to the arguments.
        wrap: String,
        /// The added method's name.
        method: String,
    },
    /// `['function' => $function]`
    Function(MethodCallback),
}

/// The object in a property that methods are taken from
#[derive(Clone)]
pub enum PropertyObject {
    /// An extension instance.
    Extension(Arc<dyn ExtensionInstance>),
    /// Any other object with custom methods.
    Object(Arc<dyn MethodObject>),
}

/// An object using CustomMethods: what PHP gets from `$this` and reflection
pub trait MethodObject: Send + Sync {
    /// static::class
    fn class(&self) -> String;
    /// the trait's instance state
    fn custom_methods(&self) -> &CustomMethods;
    /// `$this` as an extension owner
    fn as_owner(&self) -> Option<Owner> {
        None
    }
    /// the public methods of the class (ReflectionClass::getMethods(IS_PUBLIC)), as declared
    fn public_methods(&self) -> Vec<String> {
        vec![]
    }
    /// $this->$method(...$arguments) of a declared method; None when there is none
    fn call_builtin(&self, _method: &str, _arguments: &mut Vec<PhpValue>) -> Option<Result<PhpValue, String>> {
        None
    }
    /// `$this->{$property}[$index]` / `$this->{$property}`
    fn property_object(&self, _property: &str, _index: Option<&str>) -> Option<PropertyObject> {
        None
    }
    /// defineMethods(): overridden by Extensible to add the extension methods
    fn define_methods(&self) {
        CustomMethods::define_methods(self.as_method_object());
    }
    /// `$this` as a trait object
    fn as_method_object(&self) -> &dyn MethodObject;
}

/// protected static $extra_methods: lower class => [lower method => config], in insertion order
fn extra_methods() -> &'static RwLock<HashMap<String, Vec<(String, ExtraMethod)>>> {
    static R: OnceLock<RwLock<HashMap<String, Vec<(String, ExtraMethod)>>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// protected static $built_in_methods: lower class => [lower method => method]
fn built_in_methods() -> &'static RwLock<HashMap<String, Vec<(String, String)>>> {
    static R: OnceLock<RwLock<HashMap<String, Vec<(String, String)>>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// `$a = array_merge($a, $b)` for string keys
fn merge_into(list: &mut Vec<(String, ExtraMethod)>, new: Vec<(String, ExtraMethod)>) {
    for (k, v) in new {
        match list.iter_mut().find(|(e, _)| *e == k) {
            Some(slot) => slot.1 = v,
            None => list.push((k, v)),
        }
    }
}

/// The trait's per-instance state
#[derive(Default)]
pub struct CustomMethods {
    /// protected $extra_method_registers: name => callback
    extra_method_registers: Mutex<Vec<(String, MethodRegister)>>,
}

impl CustomMethods {
    /// An empty state (no extra method registers).
    pub fn new() -> CustomMethods {
        CustomMethods::default()
    }

    /// __call($method, $arguments)
    pub fn call(this: &dyn MethodObject, method: &str, arguments: Vec<PhpValue>) -> Result<PhpValue, String> {
        let class = this.class();
        let Some(config) = Self::get_extra_method_config(this, method) else {
            return Err(format!("Object->__call(): the method '{method}' does not exist on '{class}'"));
        };
        let mut arguments = arguments;
        match config {
            ExtraMethod::Callback(callback) => callback(this, &mut arguments),
            ExtraMethod::Property { property, index } => {
                let Some(obj) = this.property_object(&property, index.as_deref()) else {
                    return Err(format!(
                        "Object->__call(): {class} cannot pass control to {property}({}). Perhaps this object was mistakenly destroyed?",
                        index.unwrap_or_default()
                    ));
                };
                match obj {
                    PropertyObject::Extension(ext) => {
                        let owner = this.as_owner();
                        ext.extension()
                            .with_owner(owner, || ext.call_method(method, &mut arguments))
                            .ok_or_else(|| format!("Call to undefined method {}::{method}()", ext.class()))
                    }
                    PropertyObject::Object(o) => Self::call_method(o.as_method_object(), method, arguments),
                }
            }
            ExtraMethod::Wrap { wrap, method } => {
                arguments.insert(0, PhpValue::Str(method));
                Self::call_method(this, &wrap, arguments)
            }
            ExtraMethod::Function(function) => function(this, &mut arguments),
        }
    }

    /// `$obj->$method(...$arguments)`: a declared method, else __call()
    pub fn call_method(this: &dyn MethodObject, method: &str, mut arguments: Vec<PhpValue>) -> Result<PhpValue, String> {
        match this.call_builtin(method, &mut arguments) {
            Some(result) => result,
            None => Self::call(this, method, arguments),
        }
    }

    /// defineMethods(): run every registered callback
    pub fn define_methods(this: &dyn MethodObject) {
        let registers: Vec<MethodRegister> = this.custom_methods().extra_method_registers.lock().unwrap().iter().map(|(_, c)| c.clone()).collect();
        for callback in registers {
            callback(this);
        }
    }

    /// registerExtraMethodCallback($name, $callback): the first callback of a name wins
    pub fn register_extra_method_callback(&self, name: &str, callback: MethodRegister) {
        let mut registers = self.extra_method_registers.lock().unwrap();
        if !registers.iter().any(|(n, _)| n == name) {
            registers.push((name.to_string(), callback));
        }
    }

    /// hasMethod($method)
    pub fn has_method(this: &dyn MethodObject, method: &str) -> bool {
        this.public_methods().iter().any(|m| m.eq_ignore_ascii_case(method)) || Self::has_custom_method(this, method)
    }

    /// hasCustomMethod($method)
    pub fn has_custom_method(this: &dyn MethodObject, method: &str) -> bool {
        Self::get_extra_method_config(this, method).is_some()
    }

    /// getExtraMethodConfig($method): the methods are defined lazily, once per class
    pub fn get_extra_method_config(this: &dyn MethodObject, method: &str) -> Option<ExtraMethod> {
        if method.is_empty() {
            return None;
        }
        let lower_class = this.class().to_lowercase();
        let defined = extra_methods().read().unwrap().contains_key(&lower_class);
        if !defined {
            this.define_methods();
        }
        let lower = method.to_lowercase();
        extra_methods().read().unwrap().get(&lower_class)?.iter().find(|(m, _)| *m == lower).map(|(_, c)| c.clone())
    }

    /// allMethodNames($custom = false): lower => method; with $custom the extra methods first
    /// (PHP gives their config arrays as values, Rust the lower-cased name)
    pub fn all_method_names(this: &dyn MethodObject, custom: bool) -> Vec<(String, String)> {
        let methods = Self::find_built_in_methods(&this.class(), || this.public_methods());
        if !custom {
            return methods;
        }
        let lower_class = this.class().to_lowercase();
        let mut out: Vec<(String, String)> = extra_methods()
            .read()
            .unwrap()
            .get(&lower_class)
            .map(|list| list.iter().map(|(k, _)| (k.clone(), k.clone())).collect())
            .unwrap_or_default();
        for (k, v) in methods {
            match out.iter_mut().find(|(e, _)| *e == k) {
                Some(slot) => slot.1 = v,
                None => out.push((k, v)),
            }
        }
        out
    }

    /// findBuiltInMethods($class): the public methods of a class, cached per class
    pub fn find_built_in_methods(class: &str, public_methods: impl FnOnce() -> Vec<String>) -> Vec<(String, String)> {
        let lower_class = class.to_lowercase();
        if let Some(m) = built_in_methods().read().unwrap().get(&lower_class) {
            return m.clone();
        }
        let mut list: Vec<(String, String)> = vec![];
        for name in public_methods() {
            let lower = name.to_lowercase();
            match list.iter_mut().find(|(k, _)| *k == lower) {
                Some(slot) => slot.1 = name,
                None => list.push((lower, name)),
            }
        }
        built_in_methods().write().unwrap().insert(lower_class, list.clone());
        list
    }

    /// findMethodsFrom($object): allMethodNames(true) of a CustomMethods object (an extension
    /// with the owner set), else its public methods
    pub fn find_methods_from(_this: &dyn MethodObject, object: &PropertyObject) -> Vec<(String, String)> {
        match object {
            PropertyObject::Object(o) => Self::all_method_names(o.as_method_object(), true),
            PropertyObject::Extension(ext) => Self::find_built_in_methods(ext.class(), || ext.public_methods()),
        }
    }

    /// addMethodsFrom($property, $index = null)
    pub fn add_methods_from(this: &dyn MethodObject, property: &str, index: Option<&str>) -> Result<(), String> {
        let class = this.class();
        let Some(object) = this.property_object(property, index) else {
            return Err(format!("Object->addMethodsFrom(): could not add methods from {class}->{property}[{}]", index.unwrap_or_default()));
        };
        let methods = Self::find_methods_from(this, &object);
        if methods.is_empty() {
            return Ok(());
        }
        let info = ExtraMethod::Property { property: property.to_string(), index: index.map(str::to_string) };
        let new_methods: Vec<(String, ExtraMethod)> = methods.into_iter().map(|(k, _)| (k, info.clone())).collect();
        let mut all = extra_methods().write().unwrap();
        merge_into(all.entry(class.to_lowercase()).or_default(), new_methods);
        Ok(())
    }

    /// removeMethodsFrom($property, $index = null)
    pub fn remove_methods_from(this: &dyn MethodObject, property: &str, index: Option<&str>) -> Result<(), String> {
        let class = this.class();
        let Some(extension) = this.property_object(property, index) else {
            return Err(format!("Object->removeMethodsFrom(): could not remove methods from {class}->{property}[{}]", index.unwrap_or_default()));
        };
        let lower_class = class.to_lowercase();
        if !extra_methods().read().unwrap().contains_key(&lower_class) {
            return Ok(());
        }
        let methods = Self::find_methods_from(this, &extension);
        let mut all = extra_methods().write().unwrap();
        if let Some(list) = all.get_mut(&lower_class) {
            list.retain(|(k, _)| !methods.iter().any(|(m, _)| m == k));
            if list.is_empty() {
                all.remove(&lower_class);
            }
        }
        Ok(())
    }

    /// addWrapperMethod($method, $wrap)
    pub fn add_wrapper_method(this: &dyn MethodObject, method: &str, wrap: &str) {
        let entry = ExtraMethod::Wrap { wrap: wrap.to_string(), method: method.to_string() };
        merge_into(extra_methods().write().unwrap().entry(this.class().to_lowercase()).or_default(), vec![(method.to_lowercase(), entry)]);
    }

    /// addCallbackMethod($method, $callback)
    pub fn add_callback_method(this: &dyn MethodObject, method: &str, callback: MethodCallback) {
        merge_into(
            extra_methods().write().unwrap().entry(this.class().to_lowercase()).or_default(),
            vec![(method.to_lowercase(), ExtraMethod::Callback(callback))],
        );
    }

    /// `unset(self::$extra_methods[strtolower($class)])` (Extensible::add_extension() and
    /// remove_extension())
    pub fn unset_extra_methods(class: &str) {
        extra_methods().write().unwrap().remove(&class.to_lowercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Obj {
        cm: CustomMethods,
    }

    impl MethodObject for Obj {
        fn class(&self) -> String {
            "Test\\CustomMethodsObj".into()
        }
        fn custom_methods(&self) -> &CustomMethods {
            &self.cm
        }
        fn public_methods(&self) -> Vec<String> {
            vec!["realMethod".into()]
        }
        fn call_builtin(&self, method: &str, arguments: &mut Vec<PhpValue>) -> Option<Result<PhpValue, String>> {
            method.eq_ignore_ascii_case("realMethod").then(|| Ok(PhpValue::Str(format!("real:{}", arguments.len()))))
        }
        fn as_method_object(&self) -> &dyn MethodObject {
            self
        }
    }

    #[test]
    fn call_like_php() {
        let o = Obj { cm: CustomMethods::new() };
        o.cm.register_extra_method_callback(
            "test",
            Arc::new(|this: &dyn MethodObject| {
                CustomMethods::add_callback_method(
                    this,
                    "Greet",
                    Arc::new(|_: &dyn MethodObject, args: &mut Vec<PhpValue>| Ok(PhpValue::Str(format!("hi {}", args.len())))),
                );
                CustomMethods::add_wrapper_method(this, "wrapped", "realMethod");
            }),
        );
        assert!(CustomMethods::has_method(&o, "REALMETHOD"));
        assert!(CustomMethods::has_method(&o, "greet"));
        assert!(!CustomMethods::has_method(&o, "nope"));
        assert_eq!(CustomMethods::call(&o, "greet", vec![PhpValue::Int(1)]).unwrap(), PhpValue::str("hi 1"));
        // the wrapper prepends the method name
        assert_eq!(CustomMethods::call(&o, "wrapped", vec![PhpValue::Int(1)]).unwrap(), PhpValue::str("real:2"));
        assert_eq!(
            CustomMethods::call(&o, "nope", vec![]).unwrap_err(),
            "Object->__call(): the method 'nope' does not exist on 'Test\\CustomMethodsObj'"
        );
        let names: Vec<String> = CustomMethods::all_method_names(&o, true).into_iter().map(|(k, _)| k).collect();
        assert_eq!(names, vec!["greet", "wrapped", "realmethod"]);
        assert!(CustomMethods::add_methods_from(&o, "missing", Some("0")).unwrap_err().contains("could not add methods from Test\\CustomMethodsObj->missing[0]"));
        CustomMethods::unset_extra_methods("Test\\CustomMethodsObj");
    }
}
