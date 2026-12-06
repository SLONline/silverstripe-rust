//! `SilverStripe\Config\Middleware\MiddlewareAware` – a collection with a middleware chain

use super::middleware::{Middleware, Next};
use crate::collections::config_collection_interface::Exclude;
use crate::value::PhpArray;

/// One link of a chain: getClassConfig($class, $excludeMiddleware, $next)
pub type Link<'a> = &'a dyn Fn(&str, Exclude, Next) -> PhpArray;

/// `SilverStripe\Config\Middleware\MiddlewareAware`: holds a middleware chain and runs a class config through it.
pub trait MiddlewareAware {
    /// getMiddlewares()
    fn get_middlewares(&self) -> &[Box<dyn Middleware>];
    /// setMiddlewares($middlewares)
    fn set_middlewares(&mut self, middlewares: Vec<Box<dyn Middleware>>) -> Result<(), String>;
    /// addMiddleware($middleware)
    fn add_middleware(&mut self, middleware: Box<dyn Middleware>);

    /// callMiddleware($class, $excludeMiddleware, $last): each middleware wraps the next
    fn call_middleware(&self, class: &str, exclude: Exclude, last: Next) -> PhpArray {
        let links: Vec<Box<dyn Fn(&str, Exclude, Next) -> PhpArray + '_>> = self
            .get_middlewares()
            .iter()
            .map(|m| Box::new(move |c: &str, e: Exclude, n: Next| m.get_class_config(c, e, n)) as Box<dyn Fn(&str, Exclude, Next) -> PhpArray>)
            .collect();
        let refs: Vec<Link> = links.iter().map(|b| b.as_ref() as Link).collect();
        call_chain(&refs, class, exclude, last)
    }
}

/// Runs a chain of links, the last one calling `last`
pub fn call_chain(links: &[Link], class: &str, exclude: Exclude, last: Next) -> PhpArray {
    match links.split_first() {
        None => last(class, exclude),
        Some((link, rest)) => link(class, exclude, &|c, e| call_chain(rest, c, e, last)),
    }
}
