//! `HTMLPurifier_ChildDef_Custom`: custom validation class, accepts DTD child definitions
//!
//! Currently this class is an all or nothing proposition, that is, it will only give a bool return
//! value.

use regex::Regex;

use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::{self, PArray};

/// `HTMLPurifier_ChildDef_Custom`
pub struct Custom {
    /// Allowed elements expressed in DTD form.
    pub dtd_regex: String,
    /// PCRE regex derived from $dtd_regex.
    pcre_regex: String,
    elements: PArray<bool>,
}

impl Custom {
    /// `new HTMLPurifier_ChildDef_Custom($dtd_regex)`
    pub fn new(dtd_regex: &str) -> Self {
        let mut c = Custom { dtd_regex: dtd_regex.to_string(), pcre_regex: String::new(), elements: PArray::new() };
        c.compile_regex();
        c
    }

    /// Compiles the PCRE regex from a DTD regex ($dtd_regex to $_pcre_regex)
    fn compile_regex(&mut self) {
        let mut raw = self.dtd_regex.replace(' ', "");
        if !raw.starts_with('(') {
            raw = format!("({raw})");
        }
        let el = Regex::new(r"[#a-zA-Z0-9_.-]+").unwrap();
        let reg = raw;
        // COMPLICATED! AND MIGHT BE BUGGY! I HAVE NO CLUE WHAT I'M DOING! PLEASE HELP!!!!
        // collect all elements into the $elements array
        for m in el.find_iter(&reg) {
            self.elements.set(m.as_str(), true);
        }
        // setup all elements as parentheticals with leading commas
        let reg = el.replace_all(&reg, "(,$0)").into_owned();
        // remove commas when they were not solicited
        let reg = Regex::new(r"([^,(|]\(+),").unwrap().replace_all(&reg, "$1").into_owned();
        // remove all non-paranthetical commas: they are handled by first regex
        let reg = Regex::new(r",\(").unwrap().replace_all(&reg, "(").into_owned();
        self.pcre_regex = reg;
    }
}

impl ChildDef for Custom {
    fn type_(&self) -> &str {
        "custom"
    }
    fn allow_empty(&self) -> bool {
        false
    }
    fn elements(&self) -> PArray<bool> {
        self.elements.clone()
    }
    fn validate_children(&self, children: &[NodeRef], _config: &Config, _context: &Context) -> ChildResult {
        let mut list_of_children = String::new();
        for node in children {
            let n = node.borrow();
            if n.is_whitespace {
                continue;
            }
            list_of_children.push_str(&n.name);
            list_of_children.push(',');
        }
        // add leading comma to deal with stray comma declarations
        let list_of_children = format!(",{}", php::rtrim_chars(&list_of_children, ","));
        let okay = match Regex::new(&format!("^,?{}\\n?\\z", self.pcre_regex)) {
            Ok(r) => r.is_match(&list_of_children),
            Err(_) => false,
        };
        if okay { ChildResult::True } else { ChildResult::False }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
