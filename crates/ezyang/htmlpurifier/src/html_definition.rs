//! `HTMLPurifier_HTMLDefinition`: definition of the purified HTML that describes allowed children,
//! attributes, and many other things.
//!
//! Conventions:
//!
//! All member variables that are prefixed with info (including the main $info array) are used by HTML
//! Purifier internals and should not be directly edited when customizing the HTMLDefinition. They can
//! usually be set via configuration directives or custom modules.
//!
//! On the other hand, member variables without the info prefix are used internally by the
//! HTMLDefinition and MUST NOT be used by other HTML Purifier internals. Many of them, however, are
//! public, and may be edited by userspace code to tweak the behavior of HTMLDefinition.
//!
//! Note: This class is inspected by Printer_HTMLDefinition; please update that class if things here
//! change.
//!
//! Note: Some members of this class are explicitly public because they are needed by the
//! HTMLPurifier_Printer_HTMLDefinition class.

use std::cell::RefCell;
use std::rc::Rc;

use regex::Regex;

use crate::attr_def::AttrDefRef;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::definition::{Definition, DefinitionBase};
use crate::doctype::Doctype;
use crate::element_def::{AttrSpec, ElementDef};
use crate::html_module::{Contents, HTMLModuleBase, HTMLModuleRef, InjectorSpec};
use crate::html_module_manager::{HTMLModuleManager, ModuleArg};
use crate::injector::InjectorRef;
use crate::php::{self, Key, Level, PArray, Value};
use crate::tag_transform::TagTransformRef;

/// `HTMLPurifier_HTMLDefinition`
#[derive(Clone)]
pub struct HTMLDefinition {
    base: DefinitionBase,

    // FULLY-PUBLIC VARIABLES ---------------------------------------------
    /// Associative array of element names to HTMLPurifier_ElementDef.
    pub info: PArray<ElementDef>,
    /// Associative array of global attribute name to attribute definition.
    pub info_global_attr: PArray<AttrDefRef>,
    /// String name of parent element HTML will be going into.
    pub info_parent: String,
    /// Definition for parent element, allows parent element to be a tag that's not allowed inside the
    /// HTML fragment.
    pub info_parent_def: Option<ElementDef>,
    /// String name of element used to wrap inline elements in block context.
    ///
    /// Note: This is rarely used except for BLOCKQUOTEs in strict mode
    pub info_block_wrapper: String,
    /// Associative array of deprecated tag name to HTMLPurifier_TagTransform.
    pub info_tag_transform: PArray<TagTransformRef>,
    /// Indexed list of HTMLPurifier_AttrTransform to be performed before validation.
    pub info_attr_transform_pre: PArray<AttrTransformRef>,
    /// Indexed list of HTMLPurifier_AttrTransform to be performed after validation.
    pub info_attr_transform_post: PArray<AttrTransformRef>,
    /// Nested lookup array of content set name (Block, Inline) to element name to whether or not it
    /// belongs in that content set.
    pub info_content_sets: PArray<PArray<bool>>,
    /// Indexed list of HTMLPurifier_Injector to be used.
    pub info_injector: PArray<InjectorRef>,
    /// Doctype object
    pub doctype: Doctype,

    // RAW CUSTOMIZATION STUFF --------------------------------------------
    anon_module: Option<HTMLModuleBase>,

    // PUBLIC BUT INTERNAL VARIABLES --------------------------------------
    /// HTMLPurifier_HTMLModuleManager (unset after setup)
    pub manager: Option<Box<HTMLModuleManager>>,
}

impl HTMLDefinition {
    /// Adds a custom attribute to a pre-existing element
    ///
    /// Note: This is strictly convenience, and does not have a corresponding method in
    /// HTMLPurifier_HTMLModule
    pub fn add_attribute(&mut self, element_name: &str, attr_name: &str, def: AttrSpec) {
        let module = self.get_anonymous_module();
        if !module.info.has_s(element_name) {
            module.add_blank_element(element_name);
        }
        let element = module.info.get_mut(&element_name.into()).unwrap();
        element.attr.set(attr_name, def);
    }

    /// Adds a custom element to your HTML definition
    ///
    /// See HTMLPurifier_HTMLModule::addElement() for detailed parameter and return value descriptions.
    pub fn add_element(
        &mut self,
        element_name: &str,
        type_: Option<&str>,
        contents: Contents,
        attr_collections: &[&str],
        attributes: PArray<AttrSpec>,
    ) -> &mut ElementDef {
        let module = self.get_anonymous_module();
        // assume that if the user is calling this, the element is safe. This may not be a good idea
        module.add_element(element_name, type_, contents, attr_collections, attributes)
    }

    /// Adds a blank element to your HTML definition, for overriding existing behavior
    ///
    /// See HTMLPurifier_HTMLModule::addBlankElement() for detailed parameter and return value
    /// descriptions.
    pub fn add_blank_element(&mut self, element_name: &str) -> &mut ElementDef {
        let module = self.get_anonymous_module();
        module.add_blank_element(element_name)
    }

    /// Retrieves a reference to the anonymous module, so you can bust out advanced features without
    /// having to make your own module.
    pub fn get_anonymous_module(&mut self) -> &mut HTMLModuleBase {
        if self.anon_module.is_none() {
            let mut m = HTMLModuleBase::new();
            m.name = "Anonymous".into();
            self.anon_module = Some(m);
        }
        self.anon_module.as_mut().unwrap()
    }

    /// Extract out the information from the manager
    fn process_modules(&mut self, config: &Config) {
        let manager = self.manager.as_mut().expect("manager");
        if let Some(anon) = self.anon_module.take() {
            // for user specific changes
            // this is late-loaded so we don't have to deal with PHP4 reference wonky-ness
            let m: HTMLModuleRef = Rc::new(RefCell::new(anon));
            manager.add_module(ModuleArg::Obj(m));
        }

        manager.setup(config);
        self.doctype = manager.doctype.clone();

        for (_, module) in manager.modules.iter() {
            let m = module.borrow();
            let b = m.base();
            for (k, v) in b.info_tag_transform.iter() {
                self.info_tag_transform.set(k.clone(), v.clone());
            }
            for (k, v) in b.info_attr_transform_pre.iter() {
                self.info_attr_transform_pre.set(k.clone(), v.clone());
            }
            for (k, v) in b.info_attr_transform_post.iter() {
                self.info_attr_transform_post.set(k.clone(), v.clone());
            }
            for (k, v) in b.info_injector.iter() {
                if let InjectorSpec::Obj(i) = v {
                    self.info_injector.set(k.clone(), i.clone());
                }
            }
        }
        self.info = manager.get_elements();
        self.info_content_sets = manager.content_sets.lookup.clone();
    }

    /// Sets up stuff based on config. We need a better way of doing this.
    fn setup_config_stuff(&mut self, config: &Config) {
        let block_wrapper = config.get_str("HTML.BlockWrapper");
        if self.info_content_sets.get_s("Block").is_some_and(|b| b.has_s(&block_wrapper)) {
            self.info_block_wrapper = block_wrapper;
        } else {
            php::throw("Exception", "Cannot use non-block element as block wrapper");
        }

        let parent = config.get_str("HTML.Parent");
        let def = self.manager.as_ref().unwrap().get_element(&parent, Some(true));
        if let Some(def) = def {
            self.info_parent = parent;
            self.info_parent_def = Some(def);
        } else {
            php::throw("Exception", "Cannot use unrecognized element as parent");
        }

        // support template text
        let support = "(for information on implementing this, see the support forums) ";

        // setup allowed elements -----------------------------------------

        let mut allowed_elements = config.get("HTML.AllowedElements");
        let mut allowed_attributes = config.get("HTML.AllowedAttributes"); // retrieve early

        if !matches!(allowed_elements, Value::Arr(_)) && !matches!(allowed_attributes, Value::Arr(_)) {
            if let Value::Str(allowed) = config.get("HTML.Allowed") {
                let (e, a) = self.parse_tiny_mce_allowed_list(&allowed);
                allowed_elements = Value::Arr(e.iter().map(|(k, v)| (k.clone(), Value::Bool(*v))).fold(PArray::new(), |mut a, (k, v)| {
                    a.set(k, v);
                    a
                }));
                allowed_attributes = Value::Arr(a.iter().map(|(k, v)| (k.clone(), Value::Bool(*v))).fold(PArray::new(), |mut a, (k, v)| {
                    a.set(k, v);
                    a
                }));
            }
        }

        if let Value::Arr(ae) = &allowed_elements {
            let mut ae = ae.clone();
            let names: Vec<Key> = self.info.keys().cloned().collect();
            for name in names {
                if !ae.has(&name) {
                    self.info.remove(&name);
                }
                ae.remove(&name);
            }
            // emit errors
            for (element, _) in ae.iter() {
                let element = php::htmlspecialchars(&element.as_string(), php::Quotes::Both); // PHP doesn't escape errors, be careful!
                php::trigger_error(format!("Element '{element}' is not supported {support}"), Level::UserWarning);
            }
        }

        // setup allowed attributes ---------------------------------------

        if let Value::Arr(allowed_attributes) = &allowed_attributes {
            let mut allowed_attributes_mutable = allowed_attributes.clone(); // by copy!
            // This actually doesn't do anything, since we went away from global attributes. It's
            // possible that userland code uses it, but HTMLModuleManager doesn't!
            let globals: Vec<Key> = self.info_global_attr.keys().cloned().collect();
            for attr in globals {
                let a = attr.as_string();
                let keys = [a.clone(), format!("*@{a}"), format!("*.{a}")];
                let mut delete = true;
                for key in &keys {
                    if delete && allowed_attributes.has_s(key) {
                        delete = false;
                    }
                    if allowed_attributes_mutable.has_s(key) {
                        allowed_attributes_mutable.remove_s(key);
                    }
                }
                if delete {
                    self.info_global_attr.remove(&attr);
                }
            }

            let tags: Vec<Key> = self.info.keys().cloned().collect();
            for tag in tags {
                let t = tag.as_string();
                let attrs: Vec<Key> = self.info.get(&tag).unwrap().attr.keys().cloned().collect();
                for attr in attrs {
                    let a = attr.as_string();
                    let keys = [format!("{t}@{a}"), a.clone(), format!("*@{a}"), format!("{t}.{a}"), format!("*.{a}")];
                    let mut delete = true;
                    for key in &keys {
                        if delete && allowed_attributes.has_s(key) {
                            delete = false;
                        }
                        if allowed_attributes_mutable.has_s(key) {
                            allowed_attributes_mutable.remove_s(key);
                        }
                    }
                    if delete {
                        let info = self.info.get_mut(&tag).unwrap();
                        if info.attr.get(&attr).and_then(|d| d.def()).is_some_and(|d| d.base().required.get()) {
                            php::trigger_error(
                                format!("Required attribute '{a}' in element '{t}' was not allowed, which means '{t}' will not be allowed either"),
                                Level::UserWarning,
                            );
                        }
                        info.attr.remove(&attr);
                    }
                }
            }
            // emit errors
            let re = Regex::new(r"[.@]").unwrap();
            for (elattr, _) in allowed_attributes_mutable.iter() {
                let elattr = elattr.as_string();
                let bits: Vec<&str> = re.splitn(&elattr, 2).collect();
                let c = bits.len();
                let mut global = c == 1;
                if c == 2 {
                    if bits[0] != "*" {
                        let element = php::htmlspecialchars(bits[0], php::Quotes::Both);
                        let attribute = php::htmlspecialchars(bits[1], php::Quotes::Both);
                        if !self.info.has_s(&element) {
                            php::trigger_error(
                                format!("Cannot allow attribute '{attribute}' if element '{element}' is not allowed/supported {support}"),
                                Level::UserNotice,
                            );
                        } else {
                            php::trigger_error(
                                format!("Attribute '{attribute}' in element '{element}' not supported {support}"),
                                Level::UserWarning,
                            );
                        }
                    } else {
                        // otherwise fall through
                        global = true;
                    }
                }
                if global {
                    let attribute = php::htmlspecialchars(bits[0], php::Quotes::Both);
                    php::trigger_error(format!("Global attribute '{attribute}' is not supported in any elements {support}"), Level::UserWarning);
                }
            }
        }

        // setup forbidden elements ---------------------------------------

        let forbidden_elements = config.get_lookup("HTML.ForbiddenElements");
        let forbidden_attributes = config.get_lookup("HTML.ForbiddenAttributes");

        let tags: Vec<Key> = self.info.keys().cloned().collect();
        for tag in tags {
            if forbidden_elements.has(&tag) {
                self.info.remove(&tag);
                continue;
            }
            let t = tag.as_string();
            let attrs: Vec<Key> = self.info.get(&tag).unwrap().attr.keys().cloned().collect();
            for attr in attrs {
                let a = attr.as_string();
                if forbidden_attributes.has_s(&format!("{t}@{a}"))
                    || forbidden_attributes.has_s(&format!("*@{a}"))
                    || forbidden_attributes.has_s(&a)
                {
                    self.info.get_mut(&tag).unwrap().attr.remove(&attr);
                    continue;
                } else if forbidden_attributes.has_s(&format!("{t}.{a}")) {
                    // this segment might get removed eventually
                    // $tag.$attr are not user supplied, so no worries!
                    php::trigger_error(
                        format!("Error with {t}.{a}: tag.attr syntax not supported for HTML.ForbiddenAttributes; use tag@attr instead"),
                        Level::UserWarning,
                    );
                }
            }
        }
        for (key, _) in forbidden_attributes.iter() {
            let key = key.as_string();
            let b = key.as_bytes();
            if b.len() < 2 {
                continue;
            }
            if b[0] != b'*' {
                continue;
            }
            if b[1] == b'.' {
                php::trigger_error(
                    format!("Error with {key}: *.attr syntax not supported for HTML.ForbiddenAttributes; use attr instead"),
                    Level::UserWarning,
                );
            }
        }

        // setup injectors -----------------------------------------------------
        let injectors: Vec<(Key, InjectorRef)> = self.info_injector.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (i, injector) in injectors {
            // the definition being set up is the one getHTMLDefinition() returns at this point
            if injector.borrow().check_needed_def(self).is_some() {
                // remove injector that does not have it's required elements/attributes present, and is
                // thus not needed.
                self.info_injector.remove(&i);
            }
        }
    }

    /// Parses a TinyMCE-flavored Allowed Elements and Attributes list into separate lists for
    /// HTML.AllowedElements and HTML.AllowedAttributes
    ///
    /// Note: Does not support code like 'p[class]', 'p[class|style]', 'a[href]' with '*' wildcards in
    /// element names.
    pub fn parse_tiny_mce_allowed_list(&self, list: &str) -> (PArray<bool>, PArray<bool>) {
        let list = list.replace([' ', '\t'], "");

        let mut elements = PArray::new();
        let mut attributes = PArray::new();

        let re = Regex::new(r"(,|[\n\r]+)").unwrap();
        for chunk in re.split(&list) {
            if chunk.is_empty() || chunk == "0" {
                continue;
            }
            // remove TinyMCE element control characters
            let (element, attr) = match chunk.find('[') {
                None | Some(0) => (chunk.to_string(), None),
                Some(_) => {
                    let mut parts = chunk.split('[');
                    (parts.next().unwrap_or("").to_string(), Some(parts.next().unwrap_or("").to_string()))
                }
            };
            if element != "*" {
                elements.set(element.as_str(), true);
            }
            let Some(attr) = attr else { continue };
            if attr.is_empty() || attr == "0" {
                continue;
            }
            let attr = php::substr(&attr, 0, Some(attr.len() as i64 - 1)); // remove trailing ]
            for key in attr.split('|') {
                attributes.set(format!("{element}.{key}"), true);
            }
        }
        (elements, attributes)
    }
}

impl Definition for HTMLDefinition {
    /// Performs low-cost, preliminary initialization.
    fn create() -> Self {
        HTMLDefinition {
            base: DefinitionBase { type_: "HTML", ..Default::default() },
            info: PArray::new(),
            info_global_attr: PArray::new(),
            info_parent: "div".into(),
            info_parent_def: None,
            info_block_wrapper: "p".into(),
            info_tag_transform: PArray::new(),
            info_attr_transform_pre: PArray::new(),
            info_attr_transform_post: PArray::new(),
            info_content_sets: PArray::new(),
            info_injector: PArray::new(),
            doctype: Doctype::default(),
            anon_module: None,
            manager: Some(Box::new(HTMLModuleManager::new())),
        }
    }
    fn base(&self) -> &DefinitionBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DefinitionBase {
        &mut self.base
    }

    fn do_setup(&mut self, config: &Config) {
        self.process_modules(config);
        self.setup_config_stuff(config);
        self.manager = None;

        // cleanup some of the element definitions
        for (_, v) in self.info.iter_mut() {
            v.content_model = None;
            v.content_model_type = None;
        }
    }
}
