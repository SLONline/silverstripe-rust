//! `SilverStripe\Core\Config\Middleware\InheritanceMiddleware` – merges the parent class's config
//! under the class's own

use ::config::collections::config_collection_interface::Exclude;
use ::config::merge_strategy::priority::Priority;
use ::config::middleware::middleware::{Middleware, Next};
use ::config::middleware::middleware_common::MiddlewareCommon;
use ::config::value::PhpArray;

use crate::core::config::config::Config;
use crate::manifest::class_manifest::ClassManifest;

/// `InheritanceMiddleware`: merges the parent class's config under the class's own.
#[derive(Clone, Debug, Default)]
pub struct InheritanceMiddleware {
    /// The disable flag and the shared middleware state.
    pub common: MiddlewareCommon,
}

impl InheritanceMiddleware {
    /// `__construct($disableFlag)`
    pub fn new(disable_flag: i64) -> InheritanceMiddleware {
        InheritanceMiddleware { common: MiddlewareCommon::new(disable_flag) }
    }
}

impl Middleware for InheritanceMiddleware {
    fn get_class_config(&self, class: &str, exclude: Exclude, next: Next) -> PhpArray {
        let config = next(class, exclude);
        if !self.common.enabled(exclude) {
            return config;
        }
        let m = ClassManifest::inst();
        let parent = if m.has_class(class) { m.get_parent_class(class) } else { None };
        let Some(parent) = parent else { return config };
        let parent_config = Config::class_config(parent, exclude);
        Priority::merge_array(config, parent_config)
    }

    fn clone_box(&self) -> Box<dyn Middleware> {
        Box::new(self.clone())
    }
}
