//! `HTMLPurifier_ChildDef_Table`: definition for tables. The general idea is to extract out all of the
//! essential bits, and then reconstruct it later.
//!
//! This is a bit confusing, because the DTDs and the W3C validators seem to disagree on the appropriate
//! definition. The DTD claims:
//!
//! ```text
//! table -> (caption?, (col*|colgroup*), thead?, tfoot?, tbody+)
//! ```
//!
//! But actually, the HTML4 spec then has this to say:
//!
//! ```text
//! The TBODY start tag is always required except when the table contains only one table body and no
//! table head or foot sections. The TBODY end tag may always be safely omitted.
//! ```
//!
//! So the DTD is kind of wrong. The validator is, unfortunately, kind of on crack.
//!
//! The definition actually allows multiple ways of specifying a tbody. In the effort to be as faithful
//! as possible, both a strict and a lenient output are possible. In the lenient case, the tbody is
//! constructed on demand.

use crate::child_def::{ChildDef, ChildResult};
use crate::config::Config;
use crate::context::Context;
use crate::node::{element, NodeRef};
use crate::php::PArray;

/// `HTMLPurifier_ChildDef_Table`
#[derive(Default)]
pub struct Table;

impl Table {
    /// `new HTMLPurifier_ChildDef_Table()`
    pub fn new() -> Self {
        Table
    }
}

/// the list `$ws_accum` refers to
#[derive(Clone, Copy, PartialEq)]
enum Accum {
    Initial,
    AfterCaption,
    AfterThead,
    AfterTfoot,
    Cols,
    Content,
}

impl ChildDef for Table {
    fn type_(&self) -> &str {
        "table"
    }
    fn allow_empty(&self) -> bool {
        false
    }
    fn elements(&self) -> PArray<bool> {
        PArray::lookup(["tr", "tbody", "thead", "tfoot", "caption", "colgroup", "col"])
    }
    fn validate_children(&self, children: &[NodeRef], _config: &Config, _context: &Context) -> ChildResult {
        if children.is_empty() {
            return ChildResult::False;
        }
        // only one of these elements is allowed in a table
        let mut caption: Option<NodeRef> = None;
        let mut thead: Option<NodeRef> = None;
        let mut tfoot: Option<NodeRef> = None;
        // whitespace
        let mut initial_ws: Vec<NodeRef> = Vec::new();
        let mut after_caption_ws: Vec<NodeRef> = Vec::new();
        let mut after_thead_ws: Vec<NodeRef> = Vec::new();
        let mut after_tfoot_ws: Vec<NodeRef> = Vec::new();
        // as many of these as you want
        let mut cols: Vec<NodeRef> = Vec::new();
        let mut content: Vec<NodeRef> = Vec::new();
        let mut tbody_mode = false; // if true, then we need to wrap any stray <tr>s with a <tbody>.
        let mut ws_accum = Accum::Initial;
        macro_rules! accum {
            () => {
                match ws_accum {
                    Accum::Initial => &mut initial_ws,
                    Accum::AfterCaption => &mut after_caption_ws,
                    Accum::AfterThead => &mut after_thead_ws,
                    Accum::AfterTfoot => &mut after_tfoot_ws,
                    Accum::Cols => &mut cols,
                    Accum::Content => &mut content,
                }
            };
        }
        for node in children {
            if node.borrow().is_comment() {
                accum!().push(node.clone());
                continue;
            }
            let name = node.borrow().name.clone();
            match name.as_str() {
                "tbody" | "tr" => {
                    if name == "tbody" {
                        tbody_mode = true;
                    }
                    content.push(node.clone());
                    ws_accum = Accum::Content;
                }
                "caption" => {
                    // there can only be one caption!
                    if caption.is_some() {
                        continue;
                    }
                    caption = Some(node.clone());
                    ws_accum = Accum::AfterCaption;
                }
                "thead" => {
                    tbody_mode = true;
                    // XXX This breaks rendering properties with Firefox, which never floats a <thead> to
                    // the top. Ever. (Our scheme will float the first <thead> to the top.) So maybe we should
                    // just leave it alone.
                    if thead.is_none() {
                        thead = Some(node.clone());
                        ws_accum = Accum::AfterThead;
                    } else {
                        // Oops, there's a second one! What should we do? Current behavior is to transmutate
                        // the first and last entries into tbody tags, and then put into content.
                        node.borrow_mut().name = "tbody".into();
                        content.push(node.clone());
                        ws_accum = Accum::Content;
                    }
                }
                "tfoot" => {
                    // see above for some aveats
                    tbody_mode = true;
                    if tfoot.is_none() {
                        tfoot = Some(node.clone());
                        ws_accum = Accum::AfterTfoot;
                    } else {
                        node.borrow_mut().name = "tbody".into();
                        content.push(node.clone());
                        ws_accum = Accum::Content;
                    }
                }
                "colgroup" | "col" => {
                    cols.push(node.clone());
                    ws_accum = Accum::Cols;
                }
                "#PCDATA" => {
                    // How is whitespace handled? We treat is as sticky to the *end* of the previous element.
                    // So all of the nonsense we have worked on is to keep things together.
                    if node.borrow().is_whitespace {
                        accum!().push(node.clone());
                    }
                }
                _ => {}
            }
        }
        if content.is_empty() && thead.is_none() && tfoot.is_none() {
            // we remove all the content, it's not of interest
            return ChildResult::False;
        }
        let mut ret: Vec<NodeRef> = initial_ws;
        if let Some(c) = caption {
            ret.push(c);
            ret.extend(after_caption_ws);
        }
        ret.extend(cols);
        if let Some(t) = thead {
            ret.push(t);
            ret.extend(after_thead_ws);
        }
        if let Some(t) = tfoot {
            ret.push(t);
            ret.extend(after_tfoot_ws);
        }
        if tbody_mode {
            // we have to shuffle tr into tbody
            let mut current_tr_tbody: Option<NodeRef> = None;
            for node in content {
                if node.borrow().is_comment() {
                    continue;
                }
                let name = node.borrow().name.clone();
                match name.as_str() {
                    "tbody" => {
                        current_tr_tbody = None;
                        ret.push(node);
                    }
                    "tr" => {
                        let t = match &current_tr_tbody {
                            Some(t) => t.clone(),
                            None => {
                                let t = element::new("tbody", PArray::new(), None, None, PArray::new());
                                ret.push(t.clone());
                                current_tr_tbody = Some(t.clone());
                                t
                            }
                        };
                        t.borrow_mut().children.push(node);
                    }
                    "#PCDATA" => {
                        // we never get here with non-whitespace #PCDATA
                        match &current_tr_tbody {
                            None => ret.push(node),
                            Some(t) => t.borrow_mut().children.push(node),
                        }
                    }
                    _ => {}
                }
            }
        } else {
            ret.extend(content);
        }
        ChildResult::Nodes(ret)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
