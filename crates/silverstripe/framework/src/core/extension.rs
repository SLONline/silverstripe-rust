//! `SilverStripe\Core\Extension` – the abstract base of an extension: the owner it is currently
//! applied to (a stack, so nested calls restore the previous owner) and invokeExtension(), which
//! prefers an `extend{Method}` method over `{method}`.
//!
//! A concrete extension embeds an [`Extension`] and implements [`ExtensionInstance`]: PHP finds
//! methods by reflection, Rust asks the extension (`has_method()` / `call_method()`).

use std::any::Any;
use std::sync::{Arc, Mutex};

use crate::php_serialize::PhpValue;

/// Extension::class
pub const CLASS: &str = "SilverStripe\\Core\\Extension";

/// The object an extension is applied to (`$this->owner`)
pub type Owner = Arc<dyn Any + Send + Sync>;

/// abstract class Extension
#[derive(Default)]
pub struct Extension {
    /// protected $owner
    owner: Mutex<Option<Owner>>,
    /// private $ownerStack
    owner_stack: Mutex<Vec<Option<Owner>>>,
}

impl Extension {
    /// private static $allowed_actions = []
    pub const ALLOWED_ACTIONS: &'static [&'static str] = &[];

    /// A new extension with no owner.
    pub fn new() -> Extension {
        Extension::default()
    }

    /// add_to_class($class, $extensionClass, $args = null): NOP, a hook for subclasses
    pub fn add_to_class(_class: &str, _extension_class: &str, _args: &[serde_json::Value]) {}

    /// setOwner($owner): push the current owner and set the new one
    pub fn set_owner(&self, owner: Option<Owner>) {
        let mut current = self.owner.lock().unwrap();
        self.owner_stack.lock().unwrap().push(current.take());
        *current = owner;
    }

    /// withOwner($owner, $callback, $args): call with the owner set, restoring it afterwards
    pub fn with_owner<R>(&self, owner: Option<Owner>, callback: impl FnOnce() -> R) -> R {
        struct Clear<'a>(&'a Extension);
        impl Drop for Clear<'_> {
            fn drop(&mut self) {
                let _ = self.0.clear_owner();
            }
        }
        self.set_owner(owner);
        let _finally = Clear(self);
        callback()
    }

    /// clearOwner(): restore the previous owner (BadMethodCallException when unbalanced)
    pub fn clear_owner(&self) -> Result<(), String> {
        let mut stack = self.owner_stack.lock().unwrap();
        let Some(previous) = stack.pop() else {
            return Err("clearOwner() called more than setOwner()".to_string());
        };
        *self.owner.lock().unwrap() = previous;
        Ok(())
    }

    /// getOwner()
    pub fn get_owner(&self) -> Option<Owner> {
        self.owner.lock().unwrap().clone()
    }

    /// get_classname_without_arguments($extensionStr): `strtok(strtok($str, '('), '.')`, so both
    /// the arguments and the service name are cut off (PHP returns false for "", Rust "")
    pub fn get_classname_without_arguments(extension_str: &str) -> String {
        let strtok = |s: &str, d: char| s.split(d).find(|p| !p.is_empty()).unwrap_or("").to_string();
        strtok(&strtok(extension_str, '('), '.')
    }
}

/// A concrete extension class: its own methods, found by PHP through reflection
pub trait ExtensionInstance: Send + Sync {
    /// the embedded Extension (owner handling)
    fn extension(&self) -> &Extension;
    /// static::class
    fn class(&self) -> &str;
    /// method_exists($this, $method) (case-insensitive, like PHP)
    fn has_method(&self, method: &str) -> bool;
    /// $this->$method(...$arguments); None when there is no such method, PhpValue::Null for `null`
    fn call_method(&self, method: &str, arguments: &mut [PhpValue]) -> Option<PhpValue>;
    /// the public methods (ReflectionClass::getMethods(IS_PUBLIC)), as declared
    fn public_methods(&self) -> Vec<String> {
        vec![]
    }

    /// invokeExtension($owner, $method, &...$arguments): `extend{Method}` first, else `{method}`,
    /// called with the owner set; null when the extension has neither
    fn invoke_extension(&self, owner: Option<Owner>, method: &str, arguments: &mut [PhpValue]) -> PhpValue {
        let prefixed = format!("extend{method}");
        let instance_method = if self.has_method(&prefixed) {
            prefixed
        } else if self.has_method(method) {
            method.to_string()
        } else {
            return PhpValue::Null;
        };
        self.extension().with_owner(owner, || self.call_method(&instance_method, arguments).unwrap_or(PhpValue::Null))
    }
}

/// An extension as an Injector service (`Injector::inst()->get($extension)`): the service is
/// `Arc<dyn Any>`, so extension constructors return this wrapper
#[derive(Clone)]
pub struct ExtensionService(pub Arc<dyn ExtensionInstance>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classname_without_arguments_like_php() {
        assert_eq!(Extension::get_classname_without_arguments("A\\B.svc(\"x\")"), "A\\B");
        assert_eq!(Extension::get_classname_without_arguments("(A"), "A");
        assert_eq!(Extension::get_classname_without_arguments(""), "");
    }

    #[test]
    fn owner_stack_like_php() {
        let e = Extension::new();
        assert_eq!(e.clear_owner().unwrap_err(), "clearOwner() called more than setOwner()");
        let o = |s: &str| -> Option<Owner> { Some(Arc::new(s.to_string())) };
        let name = |e: &Extension| e.get_owner().map(|o| o.downcast_ref::<String>().unwrap().clone());
        e.set_owner(o("o1"));
        e.set_owner(o("o2"));
        assert_eq!(name(&e).as_deref(), Some("o2"));
        e.clear_owner().unwrap();
        assert_eq!(name(&e).as_deref(), Some("o1"));
        e.clear_owner().unwrap();
        assert_eq!(name(&e), None);
        let r = e.with_owner(o("w"), || name(&e));
        assert_eq!(r.as_deref(), Some("w"));
        assert_eq!(name(&e), None);
    }
}
