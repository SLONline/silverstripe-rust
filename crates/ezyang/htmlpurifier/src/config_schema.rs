//! `HTMLPurifier_ConfigSchema`: configuration definition, defines directives and their defaults.

pub mod schema_ser;

use std::cell::RefCell;
use std::rc::Rc;

use crate::php::{PArray, Value};
use crate::property_list::PropertyList;
use crate::var_parser::VarParser;

/// One entry of `ConfigSchema::$info` after `postProcess()`: an int type (negative when null is allowed),
/// a full description, or an alias of another directive.
#[derive(Clone, Debug, PartialEq)]
pub enum Info {
    /// `$info[$key] = $type` (or `-$type` when null is allowed and nothing else is set)
    Type(i64),
    /// the stdClass with `type`, `allow_null`, `allowed` and `aliases`
    Full {
        /// the VarParser type
        type_: i64,
        /// `isset($def->allow_null)`
        allow_null: bool,
        /// `$def->allowed` lookup
        allowed: Option<PArray<bool>>,
        /// `$def->aliases` value aliases
        aliases: Option<PArray<String>>,
    },
    /// `$def->isAlias`: alias for the directive `$def->key`
    Alias(String),
}

/// Configuration definition, defines directives and their defaults.
#[derive(Debug)]
pub struct ConfigSchema {
    /// Defaults of the directives and namespaces.
    pub defaults: PArray<Value>,
    /// The default property list. Do not edit this property list.
    pub default_plist: Rc<PropertyList>,
    /// Definition of the directives.
    pub info: PArray<Info>,
}

thread_local! {
    static SINGLETON: RefCell<Option<Rc<ConfigSchema>>> = const { RefCell::new(None) };
}

impl Default for ConfigSchema {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigSchema {
    /// `new HTMLPurifier_ConfigSchema()`
    pub fn new() -> Self {
        ConfigSchema { defaults: PArray::new(), default_plist: Rc::new(PropertyList::new(None)), info: PArray::new() }
    }
    /// Unserializes the default ConfigSchema (schema.ser)
    pub fn make_from_serial() -> ConfigSchema {
        let mut s = ConfigSchema::new();
        schema_ser::load(&mut s);
        s
    }
    /// Retrieves an instance of the application-wide configuration definition; `prototype` replaces it
    pub fn instance(prototype: Option<Rc<ConfigSchema>>) -> Rc<ConfigSchema> {
        SINGLETON.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(p) = prototype {
                *s = Some(p);
            } else if s.is_none() {
                *s = Some(Rc::new(ConfigSchema::make_from_serial()));
            }
            s.clone().unwrap()
        })
    }
    /// used by the generated schema: `$this->defaults[$key] = $default; $this->defaultPlist->set(...)`
    pub(crate) fn set_default(&mut self, key: &str, default: Value) {
        self.defaults.set(key, default.clone());
        self.default_plist.set(key, default);
    }
    /// Defines a directive for configuration
    pub fn add(&mut self, key: &str, default: Value, type_: &str, allow_null: bool) {
        let t = VarParser::type_id(type_).unwrap_or(0);
        self.info.set(key, Info::Full { type_: t, allow_null, allowed: None, aliases: None });
        self.set_default(key, default);
    }
    /// Defines a directive value alias
    pub fn add_value_aliases(&mut self, key: &str, aliases: &[(&str, &str)]) {
        if let Some(Info::Full { aliases: a, .. }) = self.info.get_mut(&key.into()) {
            let a = a.get_or_insert_with(PArray::new);
            for (alias, real) in aliases {
                a.set(*alias, real.to_string());
            }
        }
    }
    /// Defines a set of allowed values for a directive
    pub fn add_allowed_values(&mut self, key: &str, allowed: PArray<bool>) {
        if let Some(Info::Full { allowed: a, .. }) = self.info.get_mut(&key.into()) {
            *a = Some(allowed);
        }
    }
    /// Defines a directive alias for backwards compatibility
    pub fn add_alias(&mut self, key: &str, new_key: &str) {
        self.info.set(key, Info::Alias(new_key.to_string()));
    }
    /// Replaces any stdClass that only has the type property with type integer.
    pub fn post_process(&mut self) {
        for (_, v) in self.info.iter_mut() {
            if let Info::Full { type_, allow_null, allowed: None, aliases: None } = v {
                *v = if *allow_null { Info::Type(-*type_) } else { Info::Type(*type_) };
            }
        }
    }
}
