//! `HTMLPurifier_DoctypeRegistry`

use crate::config::Config;
use crate::doctype::Doctype;
use crate::php::{self, PArray};

/// `HTMLPurifier_DoctypeRegistry`
#[derive(Clone, Default)]
pub struct DoctypeRegistry {
    /// Hash of doctype names to doctype objects.
    doctypes: PArray<Doctype>,
    /// Lookup table of aliases to real doctype names.
    aliases: PArray<String>,
}

impl DoctypeRegistry {
    /// `new HTMLPurifier_DoctypeRegistry()`
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a doctype to the registry
    ///
    /// Note: Accepts a fully-formed doctype object, or the parameters for constructing a doctype object
    pub fn register(&mut self, doctype: Doctype) -> &Doctype {
        let name = doctype.name.clone();
        let aliases = doctype.aliases.clone();
        self.doctypes.set(name.as_str(), doctype);
        // hookup aliases
        for alias in aliases {
            if self.doctypes.has_s(&alias) {
                continue;
            }
            self.aliases.set(alias.as_str(), name.clone());
        }
        // remove old aliases
        if self.aliases.has_s(&name) {
            self.aliases.remove_s(&name);
        }
        self.doctypes.get_s(&name).unwrap()
    }

    /// `register()` with the doctype's parameters
    #[allow(clippy::too_many_arguments)]
    pub fn register_new(
        &mut self,
        doctype: &str,
        xml: bool,
        modules: &[&str],
        tidy_modules: &[&str],
        aliases: &[&str],
        dtd_public: Option<&str>,
        dtd_system: Option<&str>,
    ) -> &Doctype {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        self.register(Doctype::new(doctype, xml, v(modules), v(tidy_modules), v(aliases), dtd_public, dtd_system))
    }

    /// Retrieves reference to a doctype of a certain name
    ///
    /// Note: This function resolves aliases. Note: When possible, use the more fully-featured make()
    pub fn get(&self, doctype: &str) -> &Doctype {
        let doctype = self.aliases.get_s(doctype).map(String::as_str).unwrap_or(doctype);
        match self.doctypes.get_s(doctype) {
            Some(d) => d,
            None => php::throw("Exception", format!("Doctype {} does not exist", php::htmlspecialchars(doctype, php::Quotes::Both))),
        }
    }

    /// Creates a doctype based on a configuration object, will perform initialization on the doctype
    ///
    /// Note: Use this function to get a copy of doctype that config can hold on to (this is necessary in
    /// order to tell Generator whether or not the current document is XML based or not).
    pub fn make(&self, config: &Config) -> Doctype {
        self.get(&self.get_doctype_from_config(config)).clone()
    }

    /// Retrieves the doctype from the configuration object
    pub fn get_doctype_from_config(&self, config: &Config) -> String {
        // recommended test
        let doctype = config.get("HTML.Doctype");
        if doctype.truthy() {
            return doctype.to_php_string();
        }
        let doctype = config.get("HTML.CustomDoctype");
        if doctype.truthy() {
            return doctype.to_php_string();
        }
        // backwards-compatibility
        let mut doctype = if config.get_bool("HTML.XHTML") { "XHTML 1.0".to_string() } else { "HTML 4.01".to_string() };
        if config.get_bool("HTML.Strict") {
            doctype.push_str(" Strict");
        } else {
            doctype.push_str(" Transitional");
        }
        doctype
    }
}
