//! `HTMLPurifier_URIFilter_MakeAbsolute`
//!
//! does not support network paths

use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Level};
use crate::uri::URI;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_MakeAbsolute`
#[derive(Clone, Default)]
pub struct MakeAbsolute {
    base: Option<URI>,
    base_path_stack: Vec<String>,
}

impl MakeAbsolute {
    /// `new HTMLPurifier_URIFilter_MakeAbsolute()`
    pub fn new() -> Self {
        MakeAbsolute::default()
    }

    /// Resolve dots and double-dots in a path stack
    fn collapse_stack(stack: &[String]) -> Vec<String> {
        let mut result: Vec<String> = Vec::new();
        let mut is_folder = false;
        let mut i = 0;
        while i < stack.len() {
            is_folder = false;
            // absorb an internally duplicated slash
            if stack[i].is_empty() && i > 0 && i + 1 < stack.len() {
                i += 1;
                continue;
            }
            if stack[i] == ".." {
                if !result.is_empty() {
                    let segment = result.pop().unwrap();
                    if segment.is_empty() && result.is_empty() {
                        // error case: attempted to back out too far: restore the leading slash
                        result.push(String::new());
                    } else if segment == ".." {
                        result.push("..".into()); // cannot remove .. with ..
                    }
                } else {
                    // relative path, preserve the double-dots
                    result.push("..".into());
                }
                is_folder = true;
                i += 1;
                continue;
            }
            if stack[i] == "." {
                // silently absorb
                is_folder = true;
                i += 1;
                continue;
            }
            result.push(stack[i].clone());
            i += 1;
        }
        if is_folder {
            result.push(String::new());
        }
        result
    }
}

fn explode_slash(s: &str) -> Vec<String> {
    s.split('/').map(String::from).collect()
}

impl URIFilter for MakeAbsolute {
    fn name(&self) -> &str {
        "MakeAbsolute"
    }
    fn prepare(&mut self, config: &Config) -> bool {
        let def = config.get_uri_definition();
        self.base = def.base.clone();
        let base = match &mut self.base {
            None => {
                php::trigger_error(
                    "URI.MakeAbsolute is being ignored due to lack of value for URI.Base configuration",
                    Level::UserWarning,
                );
                return false;
            }
            Some(b) => b,
        };
        base.fragment = None; // fragment is invalid for base URI
        let mut stack = explode_slash(&base.path);
        stack.pop(); // discard last segment
        let stack = Self::collapse_stack(&stack); // do pre-parsing
        self.base_path_stack = stack;
        true
    }
    fn filter(&mut self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        // ensure that a valid URI.Base was found
        let base = match &self.base {
            None => return true,
            Some(b) => b,
        };
        // logic for null paths
        if uri.path.is_empty()
            && uri.scheme.is_none()
            && uri.host.is_none()
            && uri.query.is_none()
            && uri.fragment.is_none()
        {
            // reference to current document
            *uri = base.clone();
            return true;
        }
        if uri.scheme.is_some() {
            // absolute URI already: don't change
            if uri.host.is_some() {
                return true;
            }
            let scheme_obj = match uri.get_scheme_obj(config, context) {
                // scheme not recognized
                None => return false,
                Some(s) => s,
            };
            if !scheme_obj.props().hierarchical {
                // non-hierarchal URI with explicit scheme, don't change
                return true;
            }
            // special case: had a scheme but always is hierarchical and had no authority
        }
        if uri.host.is_some() {
            // network path, don't bother
            return true;
        }
        if uri.path.is_empty() {
            uri.path = base.path.clone();
        } else if uri.path.as_bytes()[0] != b'/' {
            // relative path, needs more complicated processing
            let stack = explode_slash(&uri.path);
            let mut new_stack: Vec<String> = self.base_path_stack.iter().cloned().chain(stack).collect();
            if !new_stack.is_empty() && !new_stack[0].is_empty() && base.host.is_some() {
                new_stack.insert(0, String::new());
            }
            let new_stack = Self::collapse_stack(&new_stack);
            uri.path = new_stack.join("/");
        } else {
            // absolute path, but still we should collapse
            uri.path = Self::collapse_stack(&explode_slash(&uri.path)).join("/");
        }
        // re-combine
        uri.scheme = base.scheme.clone();
        if uri.userinfo.is_none() {
            uri.userinfo = base.userinfo.clone();
        }
        if uri.host.is_none() {
            uri.host = base.host.clone();
        }
        if uri.port.is_none() {
            uri.port = base.port;
        }
        true
    }
}
