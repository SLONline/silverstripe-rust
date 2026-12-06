//! `HTMLPurifier_HTMLModule_Tidy`: abstract class for a set of proprietary modules that clean up (tidy)
//! poorly written HTML.
//!
//! Todo: figure out how to protect some of these methods/properties
//!
//! The subclasses embed [`Tidy`] and give their fixes (`makeFixes()`) to [`Tidy::setup_fixes`].

pub mod name;
pub mod proprietary;
pub mod strict;
pub mod transitional;
pub mod xhtml;
pub mod xhtml_and_html4;

use crate::attr_transform::AttrTransformRef;
use crate::child_def::ChildDefRef;
use crate::config::Config;
use crate::element_def::{ChildSlot, ElementDef};
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::{self, Level, PArray};
use crate::tag_transform::TagTransformRef;

/// One fix: an attribute transformation, a tag transformation, a child definition or a property value
#[derive(Clone)]
pub enum Fix {
    /// HTMLPurifier_AttrTransform
    Attr(AttrTransformRef),
    /// HTMLPurifier_TagTransform
    Tag(TagTransformRef),
    /// HTMLPurifier_ChildDef (for `element#child`)
    Child(ChildDefRef),
    /// a string (for `element#content_model_type`)
    Str(String),
}

/// `HTMLPurifier_HTMLModule_Tidy`
#[derive(Clone)]
pub struct Tidy {
    /// the module's properties
    pub base: HTMLModuleBase,
    /// List of supported levels.
    ///
    /// Index zero is a special case "no fixes" level.
    pub levels: [&'static str; 4],
    /// Default level to place all fixes in.
    ///
    /// Disabled by default.
    pub default_level: Option<String>,
    /// Lists of fixes used by getFixesForLevel().
    ///
    /// Format is: HTMLModule_Tidy->fixesForLevel[$level] = array('fix-1', 'fix-2');
    pub fixes_for_level: PArray<Vec<String>>,
}

impl Default for Tidy {
    fn default() -> Self {
        Self::new()
    }
}

impl Tidy {
    /// `new HTMLPurifier_HTMLModule_Tidy()`
    pub fn new() -> Self {
        let mut fixes_for_level = PArray::new();
        fixes_for_level.set("light", Vec::new());
        fixes_for_level.set("medium", Vec::new());
        fixes_for_level.set("heavy", Vec::new());
        Tidy { base: HTMLModuleBase::new(), levels: ["none", "light", "medium", "heavy"], default_level: None, fixes_for_level }
    }

    /// a subclass's defaults (`$name`, `$defaultLevel`)
    pub fn with(name: &str, default_level: &str) -> Self {
        let mut t = Tidy::new();
        t.base.name = name.to_string();
        t.default_level = Some(default_level.to_string());
        t
    }

    /// Lazy load constructs the module by determining the necessary fixes to create and then delegating
    /// to the populate() function. `fixes` is what `makeFixes()` returns.
    ///
    /// Todo: Wildcard matching and error reporting when an added or subtracted fix has no effect.
    pub fn setup_fixes(&mut self, config: &Config, fixes: PArray<Fix>) {
        let mut fixes = fixes;
        // create fixes, initialize fixesForLevel
        self.make_fixes_for_level(&fixes);
        // figure out which fixes to use
        let level = config.get("HTML.TidyLevel");
        let fixes_lookup = self.get_fixes_for_level(&level.to_php_string());
        // get custom fix declarations: these need namespace processing
        let add_fixes = config.get_lookup("HTML.TidyAdd");
        let remove_fixes = config.get_lookup("HTML.TidyRemove");
        fixes.retain(|name, _| {
            // needs to be refactored a little to implement globbing
            !(remove_fixes.has(name) || (!add_fixes.has(name) && !fixes_lookup.has(name)))
        });
        // populate this module with necessary fixes
        self.populate(fixes);
    }

    /// Retrieves all fixes per a level, returning fixes for that specific level as well as all levels
    /// below it.
    pub fn get_fixes_for_level(&self, level: &str) -> PArray<bool> {
        if level == self.levels[0] {
            return PArray::new();
        }
        let mut activated_levels = Vec::new();
        let c = self.levels.len();
        let mut i = 1;
        while i < c {
            activated_levels.push(self.levels[i]);
            if self.levels[i] == level {
                break;
            }
            i += 1;
        }
        if i == c {
            php::trigger_error(
                format!("Tidy level {} not recognized", php::htmlspecialchars(level, php::Quotes::Both)),
                Level::UserWarning,
            );
            return PArray::new();
        }
        let mut ret = PArray::new();
        for level in activated_levels {
            for fix in self.fixes_for_level.get_s(level).into_iter().flatten() {
                ret.set(fix.as_str(), true);
            }
        }
        ret
    }

    /// Dynamically populates the $fixesForLevel member variable using the fixes array. It may be custom
    /// overloaded, used in conjunction with $defaultLevel, or not used at all.
    pub fn make_fixes_for_level(&mut self, fixes: &PArray<Fix>) {
        let Some(default_level) = self.default_level.clone() else {
            return;
        };
        if !self.fixes_for_level.has_s(&default_level) {
            php::throw("Exception", format!("Default level {default_level} does not exist"));
        }
        self.fixes_for_level.set(default_level.as_str(), fixes.keys().map(|k| k.as_string()).collect());
    }

    fn element_for(&mut self, element: &str) -> &mut ElementDef {
        if !self.base.info.has_s(element) {
            return self.base.add_blank_element(element);
        }
        self.base.info.get_mut(&element.into()).unwrap()
    }

    /// Populates the module with transforms and other special-case code based on a list of fixes passed
    /// to it
    pub fn populate(&mut self, fixes: PArray<Fix>) {
        for (name, fix) in fixes.into_pairs() {
            // determine what the fix is for
            let (type_, params) = self.get_fix_type(&name.as_string());
            match type_.as_str() {
                "attr_transform_pre" | "attr_transform_post" => {
                    let attr = params.get_s("attr").cloned().unwrap_or_default();
                    let Fix::Attr(t) = fix else { continue };
                    let pre = type_ == "attr_transform_pre";
                    if let Some(element) = params.get_s("element").cloned() {
                        let e = self.element_for(&element);
                        if pre {
                            e.attr_transform_pre.set(attr.as_str(), t);
                        } else {
                            e.attr_transform_post.set(attr.as_str(), t);
                        }
                    } else if pre {
                        self.base.info_attr_transform_pre.set(attr.as_str(), t);
                    } else {
                        self.base.info_attr_transform_post.set(attr.as_str(), t);
                    }
                }
                "tag_transform" => {
                    if let Fix::Tag(t) = fix {
                        let element = params.get_s("element").cloned().unwrap_or_default();
                        self.base.info_tag_transform.set(element.as_str(), t);
                    }
                }
                "child" | "content_model_type" => {
                    let element = params.get_s("element").cloned().unwrap_or_default();
                    let e = self.element_for(&element);
                    match (type_.as_str(), fix) {
                        ("child", Fix::Child(c)) => e.child = ChildSlot::Def(c),
                        ("content_model_type", Fix::Str(s)) => e.content_model_type = Some(s),
                        _ => {}
                    }
                }
                _ => php::throw("Exception", format!("Fix type {type_} not supported")),
            }
        }
    }

    /// Parses a fix name and determines what kind of fix it is, as well as other information defined by
    /// the fix.
    pub fn get_fix_type(&self, name: &str) -> (String, PArray<String>) {
        // parse it
        let mut name = name.to_string();
        let mut property: Option<String> = None;
        let mut attr: Option<String> = None;
        if name.contains('#') {
            let mut parts = name.split('#');
            let n = parts.next().unwrap_or("").to_string();
            property = Some(parts.next().unwrap_or("").to_string());
            name = n;
        }
        if name.contains('@') {
            let mut parts = name.split('@');
            let n = parts.next().unwrap_or("").to_string();
            attr = Some(parts.next().unwrap_or("").to_string());
            name = n;
        }
        // figure out the parameters
        let mut params = PArray::new();
        if !name.is_empty() {
            params.set("element", name);
        }
        if let Some(a) = &attr {
            params.set("attr", a.clone());
        }
        // special case: attribute transform
        if attr.is_some() {
            let property = property.unwrap_or_else(|| "pre".into());
            return (format!("attr_transform_{property}"), params);
        }
        // special case: tag transform
        match property {
            None => ("tag_transform".into(), params),
            Some(p) => (p, params),
        }
    }

    /// Defines all fixes the module will perform in a compact associative array of fix name to fix
    /// implementation.
    pub fn make_fixes(&self) -> PArray<Fix> {
        PArray::new()
    }
}

impl HTMLModule for Tidy {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        let fixes = self.make_fixes();
        self.setup_fixes(config, fixes);
    }
}
