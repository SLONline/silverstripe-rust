//! `SilverStripe\Core\Injector\Injectable` – create() and singleton() through the injector

use std::sync::Arc;

use super::factory::InjectorValue;
use super::injector::Injector;

/// `SilverStripe\Core\Injector\Injectable`: `create()` and `singleton()` through the injector.
pub trait Injectable: Send + Sync + 'static {
    /// the PHP class name (get_called_class())
    const CLASS_NAME: &'static str;

    /// create(...$args): a new object of the class's service
    fn create(args: Vec<InjectorValue>) -> Result<Arc<Self>, String>
    where
        Self: Sized,
    {
        let s = Injector::inst().create_with_args(Self::CLASS_NAME, args)?;
        s.downcast::<Self>().map_err(|_| format!("The '{}' service is not a {}", Self::CLASS_NAME, std::any::type_name::<Self>()))
    }

    /// singleton($class = null): the class's shared service
    fn singleton() -> Result<Arc<Self>, String>
    where
        Self: Sized,
    {
        let s = Injector::inst().get(Self::CLASS_NAME, true, vec![])?;
        s.downcast::<Self>().map_err(|_| format!("The '{}' service is not a {}", Self::CLASS_NAME, std::any::type_name::<Self>()))
    }
}
