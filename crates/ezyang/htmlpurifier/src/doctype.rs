//! `HTMLPurifier_Doctype`: represents a document type, contains information on which modules need to
//! be loaded.
//!
//! Note: This class is inspected by Printer_HTMLDefinition->renderDoctype. If structure changes, please
//! update that function.

/// `HTMLPurifier_Doctype`
#[derive(Clone, Debug, Default)]
pub struct Doctype {
    /// Full name of doctype
    pub name: String,
    /// List of standard modules (string identifiers or literal objects) that this doctype uses
    pub modules: Vec<String>,
    /// List of modules to use for tidying up code
    pub tidy_modules: Vec<String>,
    /// Is the language derived from XML (i.e. XHTML)?
    pub xml: bool,
    /// List of aliases for this doctype
    pub aliases: Vec<String>,
    /// Public DTD identifier
    pub dtd_public: Option<String>,
    /// System DTD identifier
    pub dtd_system: Option<String>,
}

impl Doctype {
    /// `new HTMLPurifier_Doctype(...)`
    pub fn new(
        name: &str,
        xml: bool,
        modules: Vec<String>,
        tidy_modules: Vec<String>,
        aliases: Vec<String>,
        dtd_public: Option<&str>,
        dtd_system: Option<&str>,
    ) -> Self {
        Doctype {
            name: name.to_string(),
            xml,
            modules,
            tidy_modules,
            aliases,
            dtd_public: dtd_public.map(String::from),
            dtd_system: dtd_system.map(String::from),
        }
    }
}
