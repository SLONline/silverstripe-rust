//! `HTMLPurifier_HTMLModule`: represents an XHTML 1.1 module, with information on elements, tags and
//! attributes.
//!
//! Even though this is technically XHTML 1.1, it is also used for regular HTML parsing. We just have
//! special treatment for XHTML. The [`HTMLModuleBase`] struct holds the properties every module has and
//! is also the plain `HTMLPurifier_HTMLModule` class (the anonymous module of a customized definition);
//! the concrete modules embed it and implement [`HTMLModule`].

pub mod bdo;
pub mod common_attributes;
pub mod edit;
pub mod forms;
pub mod hypertext;
pub mod iframe;
pub mod image;
pub mod legacy;
pub mod list;
pub mod name;
pub mod nofollow;
pub mod non_xml_common_attributes;
pub mod object;
pub mod presentation;
pub mod proprietary;
pub mod ruby;
pub mod safe_embed;
pub mod safe_object;
pub mod safe_scripting;
pub mod scripting;
pub mod style_attribute;
pub mod tables;
pub mod target;
pub mod target_blank;
pub mod target_noopener;
pub mod target_noreferrer;
pub mod text;
pub mod tidy;
pub mod xml_common_attributes;

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::attr_transform::AttrTransformRef;
use crate::child_def::ChildDefRef;
use crate::config::Config;
use crate::element_def::{AttrSpec, ElementDef};
use crate::injector::InjectorRef;
use crate::php::{self, Level, PArray};
use crate::tag_transform::TagTransformRef;

/// A shared module (the module manager, the content sets and the attribute collections refer to the same
/// object)
pub type HTMLModuleRef = Rc<RefCell<dyn HTMLModule>>;

/// An entry of `$info_injector`: an injector name (instantiated by the module manager) or an object
#[derive(Clone)]
pub enum InjectorSpec {
    /// the name of a built-in injector (`HTMLPurifier_Injector_$name`)
    Name(String),
    /// an injector object
    Obj(InjectorRef),
}

/// The contents argument of `addElement()`: a content model string or a child definition object
#[derive(Clone)]
pub enum Contents {
    /// 'Inline', 'Required: a | b', ...
    Str(String),
    /// a literal child definition
    Def(ChildDefRef),
}

impl From<&str> for Contents {
    fn from(s: &str) -> Contents {
        Contents::Str(s.to_string())
    }
}

/// The properties of `HTMLPurifier_HTMLModule`
#[derive(Clone, Default)]
pub struct HTMLModuleBase {
    // -- Overloadable ----------------------------------------------------
    /// Short unique string identifier of the module.
    pub name: String,
    /// Informally, a list of elements this module changes.
    pub elements: Vec<String>,
    /// Associative array of element names to element definitions. Some definitions may be incomplete,
    /// to be merged in later with the full definition.
    pub info: PArray<ElementDef>,
    /// Associative array of content set names to content set additions. This is commonly used to, say,
    /// add an A element to the Inline content set. This corresponds to an internal variable $content_sets
    /// and NOT info_content_sets member variable of HTMLDefinition.
    pub content_sets: PArray<String>,
    /// Associative array of attribute collection names to attribute collection additions. More rarely
    /// used for adding attributes to the global collections. Example is the StyleAttribute module adding
    /// the style attribute to the Core. Corresponds to HTMLDefinition's attr_collections->info, since the
    /// object's data is only info, with extra behavior associated with it.
    pub attr_collections: PArray<PArray<AttrSpec>>,
    /// Associative array of deprecated tag name to HTMLPurifier_TagTransform.
    pub info_tag_transform: PArray<TagTransformRef>,
    /// List of HTMLPurifier_AttrTransform to be performed before validation.
    pub info_attr_transform_pre: PArray<AttrTransformRef>,
    /// List of HTMLPurifier_AttrTransform to be performed after validation.
    pub info_attr_transform_post: PArray<AttrTransformRef>,
    /// List of HTMLPurifier_Injector to be performed during well-formedness fixing. An injector will
    /// only be invoked if all of it's pre-requisites are met.
    pub info_injector: PArray<InjectorSpec>,
    /// Boolean flag that indicates whether or not getChildDef is implemented. For optimization reasons:
    /// may save a call to a function. Be sure to set it if you do implement getChildDef(), otherwise it
    /// will have no effect!
    pub defines_child_def: bool,
    /// Boolean flag whether or not this module is safe. If it is not safe, all of its members are unsafe.
    /// Modules are safe by default (this might be slightly dangerous, but it doesn't make much sense to
    /// force HTML Purifier, which is based off of safe HTML, to explicitly say, "This is safe," even
    /// though there are modules which are "unsafe")
    ///
    /// Note: this is not actually used by HTMLPurifier_HTMLModuleManager.
    pub safe: bool,
}

/// `HTMLPurifier_HTMLModule`
pub trait HTMLModule: Any {
    /// the module's properties
    fn base(&self) -> &HTMLModuleBase;
    /// the module's properties, mutable
    fn base_mut(&mut self) -> &mut HTMLModuleBase;
    /// Retrieves a proper HTMLPurifier_ChildDef subclass based on content_model and content_model_type
    /// member variables of the HTMLPurifier_ElementDef class. There is a similar function in
    /// HTMLPurifier_HTMLDefinition.
    fn get_child_def(&self, _def: &ElementDef) -> Option<ChildDefRef> {
        None
    }
    /// Lazy load construction of the module after determining whether or not it's needed, and also
    /// when a finalized configuration object is available.
    fn setup(&mut self, _config: &Config) {}
    /// for downcasting
    fn as_any(&self) -> &dyn Any;
}

impl HTMLModuleBase {
    /// a module's properties with the class defaults (`$safe = true`)
    pub fn named(name: &str) -> Self {
        HTMLModuleBase { name: name.to_string(), safe: true, ..Default::default() }
    }

    /// `new HTMLPurifier_HTMLModule()`
    pub fn new() -> Self {
        HTMLModuleBase { safe: true, ..Default::default() }
    }

    /// Convenience function that sets up a new element
    ///
    /// `type_` is the content set the element is added to (None for false or null), `contents` the
    /// allowed children in form of the "$content_model_type: $content_model" or a child definition object,
    /// `attr_includes` the attribute collections to include and `attr` the attributes.
    pub fn add_element(
        &mut self,
        element: &str,
        type_: Option<&str>,
        contents: Contents,
        attr_includes: &[&str],
        attr: PArray<AttrSpec>,
    ) -> &mut ElementDef {
        let mut attr = attr;
        self.elements.push(element.to_string());
        // parse content_model
        let (content_model_type, content_model) = self.parse_contents(&contents);
        // merge in attribute inclusions
        Self::merge_in_attr_includes(&mut attr, attr_includes);
        // add element to content sets
        if let Some(t) = type_ {
            if !t.is_empty() && t != "0" {
                self.add_element_to_content_set(element, t);
            }
        }
        // create element
        let mut def = ElementDef::create(content_model, content_model_type, attr);
        // literal object $contents means direct child manipulation
        if let Contents::Def(d) = contents {
            def.child = crate::element_def::ChildSlot::Def(d);
        }
        self.info.set(element, def);
        self.info.get_mut(&element.into()).unwrap()
    }

    /// Convenience function that creates a totally blank, non-standalone element.
    pub fn add_blank_element(&mut self, element: &str) -> &mut ElementDef {
        if !self.info.has_s(element) {
            self.elements.push(element.to_string());
            let def = ElementDef { standalone: false, ..Default::default() };
            self.info.set(element, def);
        } else {
            php::trigger_error(format!("Definition for {element} already exists in module, cannot redefine"), Level::UserNotice);
        }
        self.info.get_mut(&element.into()).unwrap()
    }

    /// Convenience function that registers an element to a content set
    pub fn add_element_to_content_set(&mut self, element: &str, type_: &str) {
        let mut v = match self.content_sets.get_s(type_) {
            None => String::new(),
            Some(s) => format!("{s} | "),
        };
        v.push_str(element);
        self.content_sets.set(type_, v);
    }

    /// Convenience function that transforms single-string contents into separate content model and
    /// content model type
    pub fn parse_contents(&self, contents: &Contents) -> (Option<String>, Option<String>) {
        let Contents::Str(contents) = contents else {
            return (None, None);
        }; // defer
        match contents.as_str() {
            // check for shorthand content model forms
            "Empty" => return (Some("empty".into()), Some(String::new())),
            "Inline" => return (Some("optional".into()), Some("Inline | #PCDATA".into())),
            "Flow" => return (Some("optional".into()), Some("Flow | #PCDATA".into())),
            _ => {}
        }
        let mut parts = contents.split(':');
        let content_model_type = parts.next().unwrap_or("");
        // list() takes the second element only; a missing one is null (a warning in PHP)
        let content_model = parts.next().unwrap_or("");
        let content_model_type = php::strtolower(php::trim(content_model_type));
        let content_model = php::trim(content_model).to_string();
        (Some(content_model_type), Some(content_model))
    }

    /// Convenience function that merges a list of attribute includes into an attribute array.
    pub fn merge_in_attr_includes(attr: &mut PArray<AttrSpec>, attr_includes: &[&str]) {
        attr.set(0i64, AttrSpec::Includes(attr_includes.iter().map(|s| s.to_string()).collect()));
    }

    /// Convenience function that generates a lookup table with boolean true as value.
    pub fn make_lookup(list: &[&str]) -> PArray<bool> {
        PArray::lookup(list.iter().copied())
    }
}

impl HTMLModule for HTMLModuleBase {
    fn base(&self) -> &HTMLModuleBase {
        self
    }
    fn base_mut(&mut self) -> &mut HTMLModuleBase {
        self
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `array('name' => 'Type', ...)`: an attribute array of type strings
pub fn attrs(pairs: &[(&str, &str)]) -> PArray<AttrSpec> {
    let mut a = PArray::new();
    for (k, v) in pairs {
        a.set(*k, AttrSpec::t(v));
    }
    a
}

/// implements the boilerplate methods of [`HTMLModule`] for a struct with a `base` field
#[macro_export]
#[doc(hidden)]
macro_rules! html_module_common {
    () => {
        fn base(&self) -> &$crate::html_module::HTMLModuleBase {
            &self.base
        }
        fn base_mut(&mut self) -> &mut $crate::html_module::HTMLModuleBase {
            &mut self.base
        }
        fn as_any(&self) -> &dyn ::std::any::Any {
            self
        }
    };
}

/// `new HTMLPurifier_HTMLModule_$name()` for the modules of the library (None for an unknown name)
pub fn create(name: &str) -> Option<HTMLModuleRef> {
    fn r<M: HTMLModule>(m: M) -> Option<HTMLModuleRef> {
        Some(Rc::new(RefCell::new(m)))
    }
    match name {
        "Bdo" => r(bdo::Bdo::new()),
        "CommonAttributes" => r(common_attributes::CommonAttributes::new()),
        "Edit" => r(edit::Edit::new()),
        "Forms" => r(forms::Forms::new()),
        "Hypertext" => r(hypertext::Hypertext::new()),
        "Iframe" => r(iframe::Iframe::new()),
        "Image" => r(image::Image::new()),
        "Legacy" => r(legacy::Legacy::new()),
        "List" => r(list::List::new()),
        "Name" => r(name::Name::new()),
        "Nofollow" => r(nofollow::Nofollow::new()),
        "NonXMLCommonAttributes" => r(non_xml_common_attributes::NonXMLCommonAttributes::new()),
        "Object" => r(object::Object::new()),
        "Presentation" => r(presentation::Presentation::new()),
        "Proprietary" => r(proprietary::Proprietary::new()),
        "Ruby" => r(ruby::Ruby::new()),
        "SafeEmbed" => r(safe_embed::SafeEmbed::new()),
        "SafeObject" => r(safe_object::SafeObject::new()),
        "SafeScripting" => r(safe_scripting::SafeScripting::new()),
        "Scripting" => r(scripting::Scripting::new()),
        "StyleAttribute" => r(style_attribute::StyleAttribute::new()),
        "Tables" => r(tables::Tables::new()),
        "Target" => r(target::Target::new()),
        "TargetBlank" => r(target_blank::TargetBlank::new()),
        "TargetNoopener" => r(target_noopener::TargetNoopener::new()),
        "TargetNoreferrer" => r(target_noreferrer::TargetNoreferrer::new()),
        "Text" => r(text::Text::new()),
        "Tidy" => r(tidy::Tidy::new()),
        "Tidy_Name" => r(tidy::name::Name::new()),
        "Tidy_Proprietary" => r(tidy::proprietary::Proprietary::new()),
        "Tidy_Strict" => r(tidy::strict::Strict::new()),
        "Tidy_Transitional" => r(tidy::transitional::Transitional::new()),
        "Tidy_XHTML" => r(tidy::xhtml::XHTML::new()),
        "Tidy_XHTMLAndHTML4" => r(tidy::xhtml_and_html4::XHTMLAndHTML4::new()),
        "XMLCommonAttributes" => r(xml_common_attributes::XMLCommonAttributes::new()),
        _ => None,
    }
}
