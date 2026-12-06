//! `SilverStripe\Core\Injector\BeforeCallAspect` (interface) – called by AopProxyService before
//! the proxied method; returning false stops the call (with `$alternateReturn` as the result).

use crate::core::custom_methods::MethodObject;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\Injector\BeforeCallAspect`: an aspect run before a proxied method call.
pub trait BeforeCallAspect: Send + Sync {
    /// beforeCall($proxied, $method, $args, &$alternateReturn): false to not call the method
    fn before_call(&self, proxied: &dyn MethodObject, method: &str, args: &[PhpValue], alternate_return: &mut PhpValue) -> bool;
}
