//! `HTMLPurifier_ElementDef`: structure that stores an HTML element definition. Used by
//! HTMLPurifier_HTMLDefinition and HTMLPurifier_HTMLModule.
//!
//! This class is inspected by HTMLPurifier_Printer_HTMLDefinition. Please update that class if things
//! here change.

use crate::attr_def::AttrDefRef;
use crate::attr_transform::AttrTransformRef;
use crate::child_def::ChildDefRef;
use crate::php::{Key, PArray};

/// One value of an attribute array (`$attr`) as modules write it, before
/// `HTMLPurifier_AttrCollections::expandIdentifiers()` turns every entry into a definition object.
#[derive(Clone)]
pub enum AttrSpec {
    /// key 0: the names of the attribute collections to include
    Includes(Vec<String>),
    /// a string attribute type ('URI', 'Enum#a,b', ...)
    Type(String),
    /// a definition object
    Def(AttrDefRef),
    /// false: removes the attribute
    False,
}

impl AttrSpec {
    /// `'Type'`
    pub fn t(s: &str) -> AttrSpec {
        AttrSpec::Type(s.to_string())
    }
    /// the definition object, once identifiers are expanded
    pub fn def(&self) -> Option<&AttrDefRef> {
        match self {
            AttrSpec::Def(d) => Some(d),
            _ => None,
        }
    }
}

/// `$child`: null (not set), false (to be regenerated) or a child definition
#[derive(Clone, Default)]
pub enum ChildSlot {
    /// null
    #[default]
    Null,
    /// false
    False,
    /// an object
    Def(ChildDefRef),
}

impl ChildSlot {
    /// the child definition, if one is set
    pub fn def(&self) -> Option<&ChildDefRef> {
        match self {
            ChildSlot::Def(d) => Some(d),
            _ => None,
        }
    }
}

/// `HTMLPurifier_ElementDef`
#[derive(Clone)]
pub struct ElementDef {
    /// Does the definition work by itself, or is it created solely for the purpose of merging into
    /// another definition?
    pub standalone: bool,
    /// Associative array of attribute name to HTMLPurifier_AttrDef.
    ///
    /// Before expansion, key 0 holds the attribute collections to include and values may be type strings.
    pub attr: PArray<AttrSpec>,
    /// List of tags HTMLPurifier_AttrTransform to be done before validation.
    pub attr_transform_pre: PArray<AttrTransformRef>,
    /// List of tags HTMLPurifier_AttrTransform to be done after validation.
    pub attr_transform_post: PArray<AttrTransformRef>,
    /// HTMLPurifier_ChildDef of this tag.
    pub child: ChildSlot,
    /// Abstract string representation of internal ChildDef rules.
    pub content_model: Option<String>,
    /// Value of $child->type, used to determine which ChildDef to use, used in combination with
    /// $content_model.
    pub content_model_type: Option<String>,
    /// Does the element have a content model (#PCDATA | Inline)*? This is important for chameleon
    /// ins and del processing in HTMLPurifier_ChildDef_Chameleon. Dynamically set: modules don't have to
    /// worry about this one.
    pub descendants_are_inline: bool,
    /// List of the names of required attributes this element has. Dynamically populated by
    /// HTMLPurifier_HTMLDefinition::getElement()
    pub required_attr: Vec<String>,
    /// Lookup table of tags excluded from all descendants of this tag.
    pub excludes: PArray<bool>,
    /// This tag is explicitly auto-closed by the following tags.
    pub autoclose: PArray<bool>,
    /// If a foreign element is found in this element, test if it is allowed by this sub-element; if it
    /// is, instead of closing the current element, place it inside this element.
    pub wrap: Option<String>,
    /// Whether or not this is a formatting element affected by the "Active Formatting Elements"
    /// algorithm.
    pub formatting: Option<bool>,
}

impl Default for ElementDef {
    fn default() -> Self {
        ElementDef {
            standalone: true,
            attr: PArray::new(),
            attr_transform_pre: PArray::new(),
            attr_transform_post: PArray::new(),
            child: ChildSlot::Null,
            content_model: None,
            content_model_type: None,
            descendants_are_inline: false,
            required_attr: Vec::new(),
            excludes: PArray::new(),
            autoclose: PArray::new(),
            wrap: None,
            formatting: None,
        }
    }
}

/// `empty($string)` for a nullable string
fn empty(s: &Option<String>) -> bool {
    match s {
        None => true,
        Some(s) => s.is_empty() || s == "0",
    }
}

impl ElementDef {
    /// Low-level factory constructor for creating new standalone element defs
    pub fn create(content_model: Option<String>, content_model_type: Option<String>, attr: PArray<AttrSpec>) -> Self {
        ElementDef { content_model, content_model_type, attr, ..Default::default() }
    }

    /// the attribute definition objects (after expansion) as name => definition
    pub fn attr_defs(&self) -> impl Iterator<Item = (&Key, &AttrDefRef)> {
        self.attr.iter().filter_map(|(k, v)| v.def().map(|d| (k, d)))
    }

    /// Merges the values of another element definition into this one. Values from the new element def
    /// take precedence if a value is not mergeable.
    pub fn merge_in(&mut self, def: &ElementDef) {
        // later keys takes precedence
        for (k, v) in def.attr.iter() {
            if *k == Key::I(0) {
                if let AttrSpec::Includes(list) = v {
                    let mut current = match self.attr.get(&Key::I(0)) {
                        Some(AttrSpec::Includes(c)) => c.clone(),
                        _ => Vec::new(),
                    };
                    current.extend(list.iter().cloned());
                    self.attr.set(Key::I(0), AttrSpec::Includes(current));
                }
                continue;
            }
            if let AttrSpec::False = v {
                self.attr.remove(k);
                continue;
            }
            self.attr.set(k.clone(), v.clone());
        }
        Self::merge_assoc_array(&mut self.excludes, &def.excludes);
        self.attr_transform_pre = self.attr_transform_pre.merge(&def.attr_transform_pre);
        self.attr_transform_post = self.attr_transform_post.merge(&def.attr_transform_post);
        if !empty(&def.content_model) {
            let current = self.content_model.clone().unwrap_or_default();
            self.content_model = Some(def.content_model.as_ref().unwrap().replace("#SUPER", &current));
            self.child = ChildSlot::False;
        }
        if !empty(&def.content_model_type) {
            self.content_model_type = def.content_model_type.clone();
            self.child = ChildSlot::False;
        }
        if !matches!(def.child, ChildSlot::Null) {
            self.child = def.child.clone();
        }
        if def.formatting.is_some() {
            self.formatting = def.formatting;
        }
        if def.descendants_are_inline {
            self.descendants_are_inline = def.descendants_are_inline;
        }
    }

    /// Merges one array into another, removes values which equal false
    fn merge_assoc_array(a1: &mut PArray<bool>, a2: &PArray<bool>) {
        for (k, v) in a2.iter() {
            if !*v {
                a1.remove(k);
                continue;
            }
            a1.set(k.clone(), *v);
        }
    }
}
