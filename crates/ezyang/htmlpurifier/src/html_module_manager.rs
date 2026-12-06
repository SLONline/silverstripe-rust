//! `HTMLPurifier_HTMLModuleManager`

use crate::attr_collections::AttrCollections;
use crate::attr_types::AttrTypes;
use crate::config::Config;
use crate::content_sets::ContentSets;
use crate::doctype::Doctype;
use crate::doctype_registry::DoctypeRegistry;
use crate::element_def::AttrSpec;
use crate::element_def::ElementDef;
use crate::html_module::{self, HTMLModule, HTMLModuleRef, InjectorSpec};
use crate::php::{self, Level, PArray};

/// What `registerModule()` and `addModule()` accept: a module name or a module object
#[derive(Clone)]
pub enum ModuleArg {
    /// a module name ('Text', or a full class name)
    Name(String),
    /// a module object
    Obj(HTMLModuleRef),
}

/// `HTMLPurifier_HTMLModuleManager`
#[derive(Clone)]
pub struct HTMLModuleManager {
    /// HTMLPurifier_DoctypeRegistry
    pub doctypes: DoctypeRegistry,
    /// Instance of current doctype.
    pub doctype: Doctype,
    /// HTMLPurifier_AttrTypes
    pub attr_types: AttrTypes,
    /// Active instances of modules for the specified doctype are indexed, by name, in this array.
    pub modules: PArray<HTMLModuleRef>,
    /// Array of recognized HTMLPurifier_HTMLModule instances, indexed by module's class name. This array
    /// is usually lazy loaded, but a user can overload a module by pre-emptively registering it.
    pub registered_modules: PArray<HTMLModuleRef>,
    /// List of extra modules that were added by the user using addModule(). These get unconditionally
    /// merged into the current doctype, whatever it may be.
    pub user_modules: Vec<String>,
    /// Associative array of element name to list of modules that have definitions for the element; this
    /// array is dynamically filled.
    pub element_lookup: PArray<Vec<String>>,
    /// List of prefixes we should use for registering small names.
    pub prefixes: Vec<String>,
    /// HTMLPurifier_ContentSets
    pub content_sets: ContentSets,
    /// HTMLPurifier_AttrCollections
    pub attr_collections: AttrCollections,
    /// If set to true, unsafe elements and attributes will be allowed.
    pub trusted: bool,
}

impl Default for HTMLModuleManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModuleManager {
    /// `new HTMLPurifier_HTMLModuleManager()`
    pub fn new() -> Self {
        // editable internal objects
        let attr_types = AttrTypes::new();
        let mut doctypes = DoctypeRegistry::new();

        // setup basic modules
        let common = [
            "CommonAttributes",
            "Text",
            "Hypertext",
            "List",
            "Presentation",
            "Edit",
            "Bdo",
            "Tables",
            "Image",
            "StyleAttribute",
            // Unsafe:
            "Scripting",
            "Object",
            "Forms",
            // Sorta legacy, but present in strict:
            "Name",
        ];
        let transitional = ["Legacy", "Target", "Iframe"];
        let xml = ["XMLCommonAttributes"];
        let non_xml = ["NonXMLCommonAttributes"];
        fn cat<'a>(parts: &[&[&'a str]]) -> Vec<&'a str> {
            parts.concat()
        }

        // setup basic doctypes
        doctypes.register_new(
            "HTML 4.01 Transitional",
            false,
            &cat(&[&common, &transitional, &non_xml]),
            &["Tidy_Transitional", "Tidy_Proprietary"],
            &[],
            Some("-//W3C//DTD HTML 4.01 Transitional//EN"),
            Some("http://www.w3.org/TR/html4/loose.dtd"),
        );
        doctypes.register_new(
            "HTML 4.01 Strict",
            false,
            &cat(&[&common, &non_xml]),
            &["Tidy_Strict", "Tidy_Proprietary", "Tidy_Name"],
            &[],
            Some("-//W3C//DTD HTML 4.01//EN"),
            Some("http://www.w3.org/TR/html4/strict.dtd"),
        );
        doctypes.register_new(
            "XHTML 1.0 Transitional",
            true,
            &cat(&[&common, &transitional, &xml, &non_xml]),
            &["Tidy_Transitional", "Tidy_XHTML", "Tidy_Proprietary", "Tidy_Name"],
            &[],
            Some("-//W3C//DTD XHTML 1.0 Transitional//EN"),
            Some("http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd"),
        );
        doctypes.register_new(
            "XHTML 1.0 Strict",
            true,
            &cat(&[&common, &xml, &non_xml]),
            &["Tidy_Strict", "Tidy_XHTML", "Tidy_Strict", "Tidy_Proprietary", "Tidy_Name"],
            &[],
            Some("-//W3C//DTD XHTML 1.0 Strict//EN"),
            Some("http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd"),
        );
        doctypes.register_new(
            "XHTML 1.1",
            true,
            // Iframe is a real XHTML 1.1 module, despite being "transitional"!
            &cat(&[&common, &xml, &["Ruby", "Iframe"]]),
            &["Tidy_Strict", "Tidy_XHTML", "Tidy_Proprietary", "Tidy_Strict", "Tidy_Name"], // Tidy_XHTML1_1
            &[],
            Some("-//W3C//DTD XHTML 1.1//EN"),
            Some("http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd"),
        );

        HTMLModuleManager {
            doctypes,
            doctype: Doctype::default(),
            attr_types,
            modules: PArray::new(),
            registered_modules: PArray::new(),
            user_modules: Vec::new(),
            element_lookup: PArray::new(),
            prefixes: vec!["HTMLPurifier_HTMLModule_".into()],
            content_sets: ContentSets::default(),
            attr_collections: AttrCollections::default(),
            trusted: false,
        }
    }

    /// Registers a module to the recognized module list, useful for overloading pre-existing modules.
    ///
    /// A module name is looked up with each prefix (the library's modules are the classes that exist);
    /// `overload` says whether or not to overload previous modules. If this is not set, and you do
    /// overload a module, HTML Purifier will complain with a warning.
    ///
    /// Note: This function will not call autoload, you must instantiate (and thus invoke) autoload
    /// outside the method.
    ///
    /// Note: If a string is passed as a module name, different variants will be tested in this order:
    ///   - Check for HTMLPurifier_HTMLModule_$name
    ///   - Check all prefixes with $name in order they were added
    ///   - Check for literal object name
    ///   - Throw fatal error
    ///
    /// If your object name collides with an internal class, specify your module manually. All modules
    /// must have been included externally: registerModule will not perform inclusions for you!
    pub fn register_module(&mut self, module: ModuleArg, overload: bool) {
        let module = match module {
            ModuleArg::Obj(m) => m,
            ModuleArg::Name(original_module) => {
                // attempt to load the module
                let mut found = None;
                for prefix in &self.prefixes {
                    let class = format!("{prefix}{original_module}");
                    if let Some(short) = class.strip_prefix("HTMLPurifier_HTMLModule_") {
                        found = html_module::create(short);
                        if found.is_some() {
                            break;
                        }
                    }
                }
                if found.is_none() {
                    found = original_module.strip_prefix("HTMLPurifier_HTMLModule_").and_then(html_module::create);
                }
                match found {
                    Some(m) => m,
                    None => php::throw("Exception", format!("{original_module} module does not exist")),
                }
            }
        };
        let name = module.borrow().base().name.clone();
        if name.is_empty() || name == "0" {
            php::trigger_error("Module instance of HTMLPurifier_HTMLModule must have name", Level::UserNotice);
            return;
        }
        if !overload && self.registered_modules.has_s(&name) {
            php::trigger_error(format!("Overloading {name} without explicit overload parameter"), Level::UserWarning);
        }
        self.registered_modules.set(name.as_str(), module);
    }

    /// Adds a module to the current doctype by first registering it, and then tacking it on to the
    /// active doctype
    pub fn add_module(&mut self, module: ModuleArg) {
        self.register_module(module.clone(), false);
        let name = match module {
            ModuleArg::Obj(m) => m.borrow().base().name.clone(),
            ModuleArg::Name(n) => n,
        };
        self.user_modules.push(name);
    }

    /// Adds a class prefix that registerModule() will use to resolve a string name to a concrete class
    pub fn add_prefix(&mut self, prefix: &str) {
        self.prefixes.push(prefix.to_string());
    }

    /// Performs processing on modules, after being called you may use getElement() and getElements()
    pub fn setup(&mut self, config: &Config) {
        self.trusted = config.get_bool("HTML.Trusted");

        // generate
        self.doctype = self.doctypes.make(config);
        let mut modules = self.doctype.modules.clone();

        // take out the default modules that aren't allowed
        let lookup = config.get("HTML.AllowedModules");
        let special_cases = config.get_lookup("HTML.CoreModules");

        if let Some(lookup) = lookup.as_arr() {
            let lookup = crate::php::Value::Arr(lookup.clone()).lookup();
            modules.retain(|m| special_cases.has_s(m) || lookup.has_s(m));
        }

        // custom modules
        if config.get_bool("HTML.Proprietary") {
            modules.push("Proprietary".into());
        }
        if config.get_bool("HTML.SafeObject") {
            modules.push("SafeObject".into());
        }
        if config.get_bool("HTML.SafeEmbed") {
            modules.push("SafeEmbed".into());
        }
        if !matches!(config.get("HTML.SafeScripting"), crate::php::Value::Arr(ref a) if a.is_empty()) {
            modules.push("SafeScripting".into());
        }
        if config.get_bool("HTML.Nofollow") {
            modules.push("Nofollow".into());
        }
        if config.get_bool("HTML.TargetBlank") {
            modules.push("TargetBlank".into());
        }
        // NB: HTML.TargetNoreferrer and HTML.TargetNoopener must be AFTER HTML.TargetBlank so that its
        // new rel attribute is caught
        if config.get_bool("HTML.TargetNoreferrer") {
            modules.push("TargetNoreferrer".into());
        }
        if config.get_bool("HTML.TargetNoopener") {
            modules.push("TargetNoopener".into());
        }

        // merge in custom modules
        modules.extend(self.user_modules.iter().cloned());

        for module in &modules {
            self.process_module(module);
            let m = self.modules.get_s(module).unwrap().clone();
            m.borrow_mut().setup(config);
        }

        let tidy_modules = self.doctype.tidy_modules.clone();
        for module in &tidy_modules {
            self.process_module(module);
            let m = self.modules.get_s(module).unwrap().clone();
            m.borrow_mut().setup(config);
        }

        // prepare any injectors
        for (_, module) in self.modules.iter() {
            let mut m = module.borrow_mut();
            let mut n: PArray<InjectorSpec> = PArray::new();
            let specs: Vec<InjectorSpec> = m.base().info_injector.values().cloned().collect();
            for injector in specs {
                let injector = match injector {
                    InjectorSpec::Name(name) => match crate::injector::create(&name) {
                        Some(i) => i,
                        None => php::throw("Error", format!("Class \"HTMLPurifier_Injector_{name}\" not found")),
                    },
                    InjectorSpec::Obj(i) => i,
                };
                let name = injector.borrow().base().name.clone();
                n.set(name.as_str(), InjectorSpec::Obj(injector));
            }
            m.base_mut().info_injector = n;
        }

        // setup lookup table based on all valid modules
        for (_, module) in self.modules.iter() {
            let m = module.borrow();
            for (name, _) in m.base().info.iter() {
                let mut list = self.element_lookup.get(name).cloned().unwrap_or_default();
                list.push(m.base().name.clone());
                self.element_lookup.set(name.clone(), list);
            }
        }

        // note the different choice
        let borrowed: Vec<std::cell::Ref<'_, dyn HTMLModule>> = self.modules.values().map(|m| m.borrow()).collect();
        let refs: Vec<&dyn HTMLModule> = borrowed.iter().map(|r| &**r).collect();
        let content_sets = ContentSets::new(&refs);
        // content set assembly deals with all possible modules, not just ones deemed to be "safe"
        let attr_collections = AttrCollections::new(&self.attr_types, &refs);
        // there is no way to directly disable a global attribute, but using AllowedAttributes or
        // simply not including the module in your custom doctype should be sufficient
        drop(refs);
        drop(borrowed);
        self.content_sets = content_sets;
        self.attr_collections = attr_collections;
    }

    /// Takes a module and adds it to the active module collection, registering it if necessary.
    pub fn process_module(&mut self, module: &str) {
        if !self.registered_modules.has_s(module) {
            self.register_module(ModuleArg::Name(module.to_string()), false);
        }
        let m = self.registered_modules.get_s(module).unwrap().clone();
        self.modules.set(module, m);
    }

    /// Retrieves merged element definitions.
    pub fn get_elements(&self) -> PArray<ElementDef> {
        let mut elements: PArray<Option<ElementDef>> = PArray::new();
        for (_, module) in self.modules.iter() {
            let (safe, names) = {
                let m = module.borrow();
                (m.base().safe, m.base().info.keys().cloned().collect::<Vec<_>>())
            };
            if !self.trusted && !safe {
                continue;
            }
            for name in names {
                if elements.has(&name) {
                    continue;
                }
                elements.set(name.clone(), self.get_element(&name.as_string(), None));
            }
        }
        // remove dud elements, this happens when an element that appeared to be safe actually wasn't
        let mut out = PArray::new();
        for (n, v) in elements.into_pairs() {
            if let Some(v) = v {
                out.set(n, v);
            }
        }
        out
    }

    /// Retrieves a single merged element definition
    ///
    /// `trusted`: whether or not to use trusted elements; None means the manager's setting.
    ///
    /// Note: You may notice that modules are getting iterated over twice (once in getElements() and once
    /// here). This is because
    pub fn get_element(&self, name: &str, trusted: Option<bool>) -> Option<ElementDef> {
        let lookup = self.element_lookup.get_s(name)?;
        // setup global state variables
        let mut def: Option<ElementDef> = None;
        let trusted = trusted.unwrap_or(self.trusted);
        // iterate through each module that has registered itself to this element
        for module_name in lookup {
            let module = self.modules.get_s(module_name).unwrap().clone();
            let module = module.borrow();
            // refuse to create/merge from a module that is deemed unsafe-- pretend the module doesn't
            // exist. When an element is not trusted, this is especially important
            if !trusted && !module.base().safe {
                continue;
            }
            // clone is used because, ideally speaking, the original definition should not be modified.
            // Usually, this will make no difference, but for consistency's sake
            let new_def = module.base().info.get_s(name).unwrap().clone();
            match def.as_mut() {
                None if new_def.standalone => def = Some(new_def),
                Some(d) => {
                    // This will occur even if $new_def is standalone
                    d.merge_in(&new_def);
                }
                None => {
                    // :TODO: Here, we need to check if an ancestor is defined, and then use it. This
                    // would facilitate merging of child definitions. If no ancestors are found,
                    // standalone must be set to true.
                    continue;
                }
            }
            let d = def.as_mut().unwrap();
            // attribute value expansions
            self.attr_collections.perform_inclusions(&mut d.attr);
            self.attr_collections.expand_identifiers(&mut d.attr, &self.attr_types);

            // descendants_are_inline, for ChildDef_Chameleon
            if let Some(cm) = &d.content_model {
                if cm.contains("Inline") && name != "del" && name != "ins" {
                    // this is for you, ins/del
                    d.descendants_are_inline = true;
                }
            }

            self.content_sets.generate_child_def(d, &*module);
        }

        // This can occur if there is a blank definition, but no base to mix it in with
        let mut def = def?;

        // add information on required attributes
        let mut required = Vec::new();
        for (attr_name, attr_def) in def.attr.iter() {
            if let AttrSpec::Def(d) = attr_def {
                if d.base().required.get() {
                    required.push(attr_name.as_string());
                }
            }
        }
        def.required_attr.extend(required);
        Some(def)
    }
}
