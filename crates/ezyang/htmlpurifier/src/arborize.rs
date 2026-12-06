//! `HTMLPurifier_Arborize`: converts a stream of HTMLPurifier_Token into an HTMLPurifier_Node, and back
//! again. Fixes nesting errors would be a separate step; this assumes well-formed tokens.

use std::collections::HashMap;

use crate::config::Config;
use crate::context::Context;
use crate::node::NodeRef;
use crate::php::PArray;
use crate::queue::Queue;
use crate::token::{self, TokenRef};

/// `HTMLPurifier_Arborize::arborize($tokens, $config, $context)`
pub fn arborize(tokens: &[TokenRef], config: &Config, _context: &Context) -> NodeRef {
    let definition = config.get_html_definition();
    let parent = token::start::new(&definition.info_parent, PArray::new(), None, None, PArray::new());
    let mut stack: Vec<NodeRef> = vec![parent.to_node()];
    for token in tokens {
        let mut t = token.borrow_mut();
        t.skip = PArray::new();
        t.carryover = None;
        if t.is_end() {
            t.start = None;
            if let Some(r) = stack.pop() {
                let mut r = r.borrow_mut();
                r.end_col = t.col;
                r.end_line = t.line;
                r.end_armor = t.armor.clone();
            }
            continue;
        }
        let node = t.to_node();
        if let Some(last) = stack.last() {
            last.borrow_mut().children.push(node.clone());
        }
        if t.is_start() {
            stack.push(node);
        }
    }
    stack.swap_remove(0)
}

/// `HTMLPurifier_Arborize::flatten($node, $config, $context)`
pub fn flatten(node: &NodeRef, _config: &Config, _context: &Context) -> Vec<TokenRef> {
    let mut level: usize = 0;
    let mut nodes: HashMap<usize, Queue<NodeRef>> = HashMap::new();
    nodes.insert(0, Queue::new(vec![node.clone()]));
    let mut closing: HashMap<usize, Vec<TokenRef>> = HashMap::new();
    let mut tokens = Vec::new();
    loop {
        while !nodes.get(&level).is_none_or(|q| q.is_empty()) {
            let n = nodes.get_mut(&level).and_then(|q| q.shift()).unwrap();
            let (start, end) = n.borrow().to_token_pair();
            if level > 0 {
                tokens.push(start);
            }
            if let Some(end) = end {
                closing.entry(level).or_default().push(end);
            }
            if n.borrow().is_element() {
                level += 1;
                let mut q = Queue::new(Vec::new());
                for child in n.borrow().children.iter() {
                    q.push(child.clone());
                }
                nodes.insert(level, q);
            }
        }
        if level == 0 {
            // `$level--` below 0: the do..while ends
            break;
        }
        level -= 1;
        if level > 0 {
            if let Some(c) = closing.get_mut(&level) {
                while let Some(t) = c.pop() {
                    tokens.push(t);
                }
            }
        }
        if level == 0 {
            break;
        }
    }
    tokens
}
