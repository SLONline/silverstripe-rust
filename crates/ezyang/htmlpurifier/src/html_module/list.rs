//! `HTMLPurifier_HTMLModule_List`: XHTML 1.1 List Module, defines list-oriented elements. Core Module.

use std::rc::Rc;

use crate::child_def::list::List as ListDef;
use crate::config::Config;
use crate::html_module::{Contents, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_List`
pub struct List {
    base: HTMLModuleBase,
}

impl List {
    /// `new HTMLPurifier_HTMLModule_List()`
    pub fn new() -> Self {
        let mut base = HTMLModuleBase::named("List");
        // According to the abstract schema, the List content set is a fully formed one or more expr,
        // but it invariably occurs in an optional declaration so we're not going to do that subtlety. It
        // might cause trouble if a user defines "List" and expects that multiple lists are allowed to be
        // specified, but then again, that's not very intuitive. Furthermore, the actual XML Schema may
        // disagree. Regardless, we don't have support for such nested expressions without using the
        // incredibly inefficient and draconic Custom ChildDef.
        base.content_sets.set("Flow", "List".to_string());
        List { base }
    }
}

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for List {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let ol = self.base.add_element("ol", Some("List"), Contents::Def(Rc::new(ListDef::new())), &["Common"], PArray::new());
        ol.wrap = Some("li".into());
        let ul = self.base.add_element("ul", Some("List"), Contents::Def(Rc::new(ListDef::new())), &["Common"], PArray::new());
        ul.wrap = Some("li".into());
        // XXX The wrap attribute is handled by MakeWellFormed. This is all quite unsatisfactory, because
        // we generated this *specifically* for lists, and now a big chunk of the handling is done
        // properly by the List ChildDef. So actually, we only use this for a little bit of the
        // heuristic: we want to fix a list on the fly only when it has no other options.
        self.base.add_element("dl", Some("List"), "Required: dt | dd".into(), &["Common"], PArray::new());
        self.base.add_element("li", None, "Flow".into(), &["Common"], PArray::new());
        self.base.add_element("dd", None, "Flow".into(), &["Common"], PArray::new());
        self.base.add_element("dt", None, "Inline".into(), &["Common"], PArray::new());
    }
}
