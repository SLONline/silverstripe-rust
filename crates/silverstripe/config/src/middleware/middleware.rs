//! `SilverStripe\Config\Middleware\Middleware`

use crate::collections::config_collection_interface::Exclude;
use crate::value::PhpArray;

/// The next middleware in the chain (the last one returns the raw class config)
pub type Next<'a> = &'a dyn Fn(&str, Exclude) -> PhpArray;

/// `SilverStripe\Config\Middleware\Middleware`: a step that transforms the class config on get().
pub trait Middleware: Send + Sync {
    /// getClassConfig($class, $excludeMiddleware, $next)
    fn get_class_config(&self, class: &str, exclude: Exclude, next: Next) -> PhpArray;

    /// `clone $middleware` (a nested collection clones its middlewares)
    fn clone_box(&self) -> Box<dyn Middleware>;
}
