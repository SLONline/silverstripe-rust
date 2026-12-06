//! `HTMLPurifier_URISchemeRegistry`: registry for retrieving specific URI scheme validator objects.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::uri_scheme::{data, file, ftp, http, https, mailto, news, nntp, tel, URIScheme};

/// `HTMLPurifier_URISchemeRegistry`
#[derive(Default)]
pub struct URISchemeRegistry {
    /// Cache of retrieved schemes.
    schemes: RefCell<HashMap<String, Rc<dyn URIScheme>>>,
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<URISchemeRegistry>>> = const { RefCell::new(None) };
}

/// `new HTMLPurifier_URIScheme_$scheme()` when that class exists (class names are case-insensitive)
fn create_scheme(scheme: &str) -> Option<Rc<dyn URIScheme>> {
    Some(match scheme.to_ascii_lowercase().as_str() {
        "data" => Rc::new(data::Data::new()),
        "file" => Rc::new(file::File::new()),
        "ftp" => Rc::new(ftp::Ftp::new()),
        "http" => Rc::new(http::Http::new()),
        "https" => Rc::new(https::Https::new()),
        "mailto" => Rc::new(mailto::Mailto::new()),
        "news" => Rc::new(news::News::new()),
        "nntp" => Rc::new(nntp::Nntp::new()),
        "tel" => Rc::new(tel::Tel::new()),
        _ => return None,
    })
}

impl URISchemeRegistry {
    /// Retrieve sole instance of the registry.
    pub fn instance() -> Rc<URISchemeRegistry> {
        INSTANCE.with(|i| i.borrow_mut().get_or_insert_with(|| Rc::new(URISchemeRegistry::default())).clone())
    }
    /// `instance($prototype)`: overloads the sole instance (a fresh registry when given None)
    pub fn set_instance(prototype: Option<Rc<URISchemeRegistry>>) -> Rc<URISchemeRegistry> {
        let r = prototype.unwrap_or_default();
        INSTANCE.with(|i| *i.borrow_mut() = Some(r.clone()));
        r
    }

    /// Retrieves a scheme validator object
    pub fn get_scheme(&self, scheme: Option<&str>, config: &Config, _context: &Context) -> Option<Rc<dyn URIScheme>> {
        let scheme = scheme?;
        let allowed_schemes = config.get_lookup("URI.AllowedSchemes");
        if !config.get_bool("URI.OverrideAllowedSchemes") && !allowed_schemes.isset(scheme) {
            return None;
        }
        if let Some(s) = self.schemes.borrow().get(scheme) {
            return Some(s.clone());
        }
        if !allowed_schemes.isset(scheme) {
            return None;
        }
        let obj = create_scheme(scheme)?;
        self.schemes.borrow_mut().insert(scheme.to_string(), obj.clone());
        Some(obj)
    }

    /// Registers a custom scheme to the cache, bypassing reflection.
    pub fn register(&self, scheme: &str, scheme_obj: Rc<dyn URIScheme>) {
        self.schemes.borrow_mut().insert(scheme.to_string(), scheme_obj);
    }
}
