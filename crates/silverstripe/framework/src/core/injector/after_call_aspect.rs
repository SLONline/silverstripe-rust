//! `SilverStripe\Core\Injector\AfterCallAspect` (interface) – called by AopProxyService after the
//! proxied method; a non-null return replaces the result.

use crate::core::custom_methods::MethodObject;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\Injector\AfterCallAspect`: an aspect run after a proxied method call.
pub trait AfterCallAspect: Send + Sync {
    /// afterCall($proxied, $method, $args, $result): null keeps the result
    fn after_call(&self, proxied: &dyn MethodObject, method: &str, args: &[PhpValue], result: &PhpValue) -> PhpValue;
}
