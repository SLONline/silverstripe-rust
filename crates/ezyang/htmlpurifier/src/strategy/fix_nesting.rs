//! `HTMLPurifier_Strategy_FixNesting`: takes a well formed list of tokens and fixes their nesting.
//!
//! HTML elements dictate which elements are allowed to be their children, for example, you can't have
//! a p tag in a span tag.  Other elements have much more rigorous definitions: tables, for instance,
//! require a specific order for their elements.  There are also constraints not expressible by
//! document type definitions, such as the chameleon nature of ins/del tags and global child exclusions.
//!
//! The first major objective of this strategy is to iterate through all the nodes and determine whether
//! or not their children conform to the element's definition. If they do not, the child definition may
//! optionally supply an amended list of elements that is valid or require that the entire node be
//! deleted (and the previous node rescanned).
//!
//! The second objective is to ensure that explicitly excluded elements of an element do not appear in
//! its children.  Code that accomplishes this task is pervasive through the strategy, though the two
//! are distinct.
//!
//! Note: Whether or not NodeText and NodeComment are treated as elements is a question of design and
//! the strategy considers them so. In other words, child definitions that disallow text are allowed to
//! "remove" them.

use std::rc::Rc;

use crate::arborize;
use crate::child_def::ChildResult;
use crate::config::Config;
use crate::context::Context;
use crate::node::{NodeKind, NodeRef};
use crate::php::{Level, PArray};
use crate::strategy::Strategy;
use crate::token::TokenRef;

/// `HTMLPurifier_Strategy_FixNesting`
#[derive(Default)]
pub struct FixNesting;

impl Strategy for FixNesting {
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        //####################################################################//
        // Pre-processing

        // O(n) pass to convert to a tree, so that we can efficiently
        // refer to substrings
        let top_node = arborize::arborize(&tokens, config, context);

        // get a copy of the HTML definition
        let definition = config.get_html_definition();
        let parent_def = definition.info_parent_def.as_ref().expect("info_parent_def");

        let excludes_enabled = !config.get_bool("Core.DisableExcludes");

        // setup the context variable 'IsInline', for chameleon processing
        // is 'false' when we are not inline, 'true' when it must always
        // be inline, and an integer when it is inline for a certain
        // branch of the document tree
        let is_inline = parent_def.descendants_are_inline;
        context.is_inline.register(is_inline);

        // setup error collector
        let e = context.errors();

        //####################################################################//
        // Loop initialization

        // stack that contains all elements that are excluded
        // it is organized by parent elements, similar to $stack,
        // but it is only populated when an element with exclusions is
        // processed, i.e. there won't be empty exclusions.

        // variable that contains the start token while we are processing
        // nodes. This enables error reporting to do its job
        let mut node = top_node.clone();
        // dummy token
        let (token, _d) = node.borrow().to_token_pair();
        context.current_node.register(node.clone());
        context.current_token.register(Some(token));

        //####################################################################//
        // Loop

        // We need to implement a post-order traversal iteratively, to
        // avoid running into stack space limits.  This is pretty tricky
        // to reason about, so we just manually stack-ify the recursive
        // variant:
        //
        //  function f($node) {
        //      foreach ($node->children as $child) {
        //          f($child);
        //      }
        //      validate($node);
        //  }
        //
        // Thus, we will represent a stack frame as array($node,
        // $is_inline, stack of children)
        // e.g. array_reverse($node->children) - already processed
        // children.

        let mut stack: Vec<(NodeRef, bool, PArray<bool>, usize)> =
            vec![(top_node.clone(), parent_def.descendants_are_inline, parent_def.excludes.clone(), 0)];

        let send = |level: Level, msg: &str| {
            if let Some(e) = &e {
                e.borrow_mut().send(context, level, msg, Vec::new());
            }
        };

        while let Some((n, is_inline, excludes, mut ix)) = stack.pop() {
            node = n;
            context.is_inline.set(is_inline);
            context.current_node.set(node.clone());
            // recursive call
            let mut go = false;
            let def = if stack.is_empty() {
                parent_def
            } else {
                let name = node.borrow().name.clone();
                definition.info.get_s(&name).expect("element definition")
            };
            loop {
                let child = {
                    let nb = node.borrow();
                    if ix >= nb.children.len() {
                        break;
                    }
                    nb.children[ix].clone()
                };
                ix += 1;
                if child.borrow().kind == NodeKind::Element {
                    go = true;
                    stack.push((node.clone(), is_inline, excludes.clone(), ix));
                    stack.push((
                        child,
                        // ToDo: I don't think it matters if it's def or
                        // child_def, but double check this...
                        is_inline || def.descendants_are_inline,
                        if def.excludes.is_empty() { excludes.clone() } else { excludes.merge(&def.excludes) },
                        0,
                    ));
                    break;
                }
            }
            if go {
                continue;
            }
            let (token, _d) = node.borrow().to_token_pair();
            context.current_token.set(Some(token));
            // validate node
            let name = node.borrow().name.clone();
            if excludes_enabled && excludes.has_s(&name) {
                node.borrow_mut().dead = true;
                send(Level::Error, "Strategy_FixNesting: Node excluded");
            } else {
                // XXX I suppose it would be slightly more efficient to
                // avoid the allocation here and have children
                // strategies handle it
                let children: Vec<NodeRef> = node.borrow().children.iter().filter(|c| !c.borrow().dead).cloned().collect();
                let child_def = def.child.def().expect("child definition").clone();
                let result = child_def.validate_children(&children, config, context);
                match result {
                    ChildResult::True => {
                        // nop
                        node.borrow_mut().children = children;
                    }
                    ChildResult::False => {
                        node.borrow_mut().dead = true;
                        send(Level::Error, "Strategy_FixNesting: Node removed");
                    }
                    ChildResult::Nodes(result) => {
                        let empty_result = result.is_empty();
                        let changed = result.len() != children.len()
                            || result.iter().zip(children.iter()).any(|(a, b)| !Rc::ptr_eq(a, b));
                        node.borrow_mut().children = result;
                        // XXX This will miss mutations of internal nodes. Perhaps defer to the child
                        // validators
                        if empty_result && !children.is_empty() {
                            send(Level::Error, "Strategy_FixNesting: Node contents removed");
                        } else if changed {
                            send(Level::Warning, "Strategy_FixNesting: Node reorganized");
                        }
                    }
                }
            }
        }

        //####################################################################//
        // Post-processing

        // remove context variables
        context.is_inline.destroy();
        context.current_node.destroy();
        context.current_token.destroy();

        //####################################################################//
        // Return

        arborize::flatten(&node, config, context)
    }
}
