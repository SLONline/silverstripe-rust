//! `HTMLPurifier_URIDefinition`

use std::cell::RefCell;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::definition::{Definition, DefinitionBase};
use crate::php::PArray;
use crate::uri::URI;
use crate::uri_filter::{
    disable_external::DisableExternal, disable_external_resources::DisableExternalResources,
    disable_resources::DisableResources, host_blacklist::HostBlacklist, make_absolute::MakeAbsolute, munge::Munge,
    safe_iframe::SafeIframe, URIFilterRef,
};
use crate::uri_parser::URIParser;
use crate::uri_scheme::URIScheme;
use crate::uri_scheme_registry::URISchemeRegistry;

/// `HTMLPurifier_URIDefinition`
#[derive(Clone)]
pub struct URIDefinition {
    base_: DefinitionBase,
    filters: PArray<URIFilterRef>,
    post_filters: PArray<URIFilterRef>,
    registered_filters: Option<PArray<URIFilterRef>>,
    /// HTMLPurifier_URI object of the base specified at %URI.Base
    pub base: Option<URI>,
    /// String host to consider "home" base, derived off of base
    pub host: Option<String>,
    /// Name of default scheme based on %URI.DefaultScheme and %URI.Base
    pub default_scheme: Option<String>,
}

impl URIDefinition {
    /// `registerFilter($filter)`
    pub fn register_filter(&mut self, filter: URIFilterRef) {
        let name = filter.borrow().name().to_string();
        if let Some(r) = &mut self.registered_filters {
            r.set(name.as_str(), filter);
        }
    }

    /// `addFilter($filter, $config)`
    pub fn add_filter(&mut self, filter: URIFilterRef, config: &Config) {
        let r = filter.borrow_mut().prepare(config);
        if !r {
            return; // null is ok, for backwards compat
        }
        let (name, post) = {
            let f = filter.borrow();
            (f.name().to_string(), f.post())
        };
        if post {
            self.post_filters.set(name.as_str(), filter);
        } else {
            self.filters.set(name.as_str(), filter);
        }
    }

    fn setup_filters(&mut self, config: &Config) {
        let registered = self.registered_filters.take().unwrap_or_default();
        for (name, filter) in registered.iter() {
            let always = filter.borrow().always_load();
            if always {
                self.add_filter(filter.clone(), config);
            } else {
                let conf = config.get(&format!("URI.{name}"));
                if !matches!(conf, crate::php::Value::Bool(false) | crate::php::Value::Null) {
                    self.add_filter(filter.clone(), config);
                }
            }
        }
        // `unset($this->registeredFilters)`
    }

    fn setup_member_variables(&mut self, config: &Config) {
        self.host = config.get_opt_str("URI.Host");
        if let Some(base_uri) = config.get_opt_str("URI.Base") {
            let parser = URIParser::new();
            self.base = parser.parse(&base_uri);
            if let Some(b) = &self.base {
                self.default_scheme = b.scheme.clone();
                if self.host.is_none() {
                    self.host = b.host.clone();
                }
            }
        }
        if self.default_scheme.is_none() {
            self.default_scheme = config.get_opt_str("URI.DefaultScheme");
        }
    }

    /// `getDefaultScheme($config, $context)`
    pub fn get_default_scheme(&self, config: &Config, context: &Context) -> Option<Rc<dyn URIScheme>> {
        URISchemeRegistry::instance().get_scheme(self.default_scheme.as_deref(), config, context)
    }

    /// `filter(&$uri, $config, $context)`
    pub fn filter(&self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        for f in self.filters.values() {
            let result = f.borrow_mut().filter(uri, config, context);
            if !result {
                return false;
            }
        }
        true
    }

    /// `postFilter(&$uri, $config, $context)`
    pub fn post_filter(&self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        for f in self.post_filters.values() {
            let result = f.borrow_mut().filter(uri, config, context);
            if !result {
                return false;
            }
        }
        true
    }
}

impl Definition for URIDefinition {
    fn create() -> Self {
        let mut d = URIDefinition {
            base_: DefinitionBase { type_: "URI", ..Default::default() },
            filters: PArray::new(),
            post_filters: PArray::new(),
            registered_filters: Some(PArray::new()),
            base: None,
            host: None,
            default_scheme: None,
        };
        d.register_filter(Rc::new(RefCell::new(DisableExternal::new())));
        d.register_filter(Rc::new(RefCell::new(DisableExternalResources::new())));
        d.register_filter(Rc::new(RefCell::new(DisableResources::new())));
        d.register_filter(Rc::new(RefCell::new(HostBlacklist::new())));
        d.register_filter(Rc::new(RefCell::new(SafeIframe::new())));
        d.register_filter(Rc::new(RefCell::new(MakeAbsolute::new())));
        d.register_filter(Rc::new(RefCell::new(Munge::new())));
        d
    }
    fn base(&self) -> &DefinitionBase {
        &self.base_
    }
    fn base_mut(&mut self) -> &mut DefinitionBase {
        &mut self.base_
    }
    fn do_setup(&mut self, config: &Config) {
        self.setup_member_variables(config);
        let mut partial = self.clone();
        partial.base_.setup = true;
        partial.registered_filters = None;
        config.publish_partial_uri_definition(partial);
        self.setup_filters(config);
    }
}
