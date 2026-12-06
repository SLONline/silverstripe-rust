//! `SilverStripe\Core\Injector\Factory` – creates the object of a service

use std::any::Any;
use std::sync::Arc;

use ::config::value::ConfigValue;

/// An object held by the injector
pub type Service = Arc<dyn Any + Send + Sync>;

/// A constructor argument or property value: a config value, or a service (`%$Name`)
#[derive(Clone)]
pub enum InjectorValue {
    /// A plain config value.
    Value(ConfigValue),
    /// A service object (`%$Name` resolved).
    Service(Service),
    /// An array whose values are resolved recursively.
    List(Vec<(::config::value::Key, InjectorValue)>),
}

impl std::fmt::Debug for InjectorValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InjectorValue::Value(v) => write!(f, "{}", v.to_json()),
            InjectorValue::Service(_) => f.write_str("<service>"),
            InjectorValue::List(l) => f.debug_list().entries(l.iter().map(|(_, v)| v)).finish(),
        }
    }
}

/// `SilverStripe\Core\Injector\Factory`: creates the object of a service.
pub trait Factory: Send + Sync {
    /// create($class, $params): a new object of the class
    fn create(&self, class: &str, params: &[InjectorValue]) -> Result<Service, String>;
}

/// A service that is a factory (`factory: '%$MyFactory'`): register it as `FactoryService`
pub struct FactoryService(pub Arc<dyn Factory>);
