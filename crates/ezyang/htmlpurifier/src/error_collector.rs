//! `HTMLPurifier_ErrorCollector`: error collection class that enables HTML Purifier to report HTML
//! problems back to the user

use std::collections::BTreeMap;
use std::rc::Rc;
use std::cell::RefCell;

use crate::config::Config;
use crate::context::Context;
use crate::error_struct::{self, ErrorStruct, ErrorStructRef, StructValue};
use crate::generator::Generator;
use crate::language::{Language, MessageArg};
use crate::php::{self, Key, PArray, Quotes};

/// One raw error: `array(LINENO => ..., SEVERITY => ..., MESSAGE => ..., CHILDREN => array())`
#[derive(Clone, Debug, PartialEq)]
pub struct RawError {
    /// `ErrorCollector::LINENO`
    pub line: Option<i64>,
    /// `ErrorCollector::SEVERITY`
    pub severity: i64,
    /// `ErrorCollector::MESSAGE`
    pub message: String,
}

/// `HTMLPurifier_ErrorCollector`
pub struct ErrorCollector {
    errors: Vec<RawError>,
    locale: Rc<Language>,
    lines: BTreeMap<i64, BTreeMap<i64, ErrorStructRef>>,
}

impl ErrorCollector {
    /// `new HTMLPurifier_ErrorCollector($context)`
    pub fn new(context: &Context) -> Self {
        ErrorCollector { errors: Vec::new(), locale: context.locale.get(), lines: BTreeMap::new() }
    }

    /// Sends an error message to the collector for later use
    pub fn send(&mut self, context: &Context, severity: php::Level, msg: &str, extra: Vec<MessageArg>) {
        let severity = severity as i64;
        let mut args: PArray<MessageArg> = PArray::new();
        for (n, a) in extra.into_iter().enumerate() {
            args.set(Key::I(n as i64 + 1), a);
        }

        // registered and false: Some(None); not registered: None
        let token_var = context.current_token.try_get();
        let token = token_var.clone().flatten();
        let (line, col) = match &token {
            Some(t) => (t.borrow().line, t.borrow().col),
            None => (context.current_line.try_get().flatten(), context.current_col.try_get().flatten()),
        };
        let attr = context.current_attr.try_get();

        // perform special substitutions, also add custom parameters
        let mut subst: Vec<(String, String)> = Vec::new();
        let mut token_false = false;
        match &token_var {
            Some(Some(t)) => args.set("CurrentToken", MessageArg::Token(t.clone())),
            Some(None) => {
                args.set("CurrentToken", MessageArg::Str(String::new()));
                token_false = true;
            }
            None => {}
        }
        let _ = token_false;
        if let Some(a) = &attr {
            let name = a.clone().unwrap_or_default();
            subst.push(("$CurrentAttr.Name".into(), name.clone()));
            if let (Some(t), Some(_)) = (&token, a) {
                if let Some(v) = t.borrow().attr.get_s(&name) {
                    if crate::attr_transform::isset(&t.borrow().attr, &name) {
                        subst.push(("$CurrentAttr.Value".into(), crate::attr_transform::value_str(v).to_string()));
                    }
                }
            }
        }

        let mut msg = if args.is_empty() { self.locale.get_message(msg) } else { self.locale.format_message(msg, &args, context) };

        if !subst.is_empty() {
            let pairs: Vec<(&str, &str)> = subst.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            msg = php::strtr(&msg, &pairs);
        }

        // (numerically indexed)
        self.errors.push(RawError { line, severity, message: msg.clone() });

        // populate the lines structure
        let mut new_struct = ErrorStruct { type_: Some(error_struct::TOKEN), ..Default::default() };
        if let Some(t) = &token {
            new_struct.value = StructValue::Token(Box::new(t.borrow().clone()));
        }
        let new_struct = Rc::new(RefCell::new(new_struct));
        let mut struct_ = match (line, col) {
            (Some(line), Some(col)) => self.lines.entry(line).or_default().entry(col).or_insert(new_struct).clone(),
            _ => self.lines.entry(-1).or_default().entry(0).or_insert(new_struct).clone(),
        };

        if let Some(Some(a)) = &attr {
            if !a.is_empty() && a != "0" {
                let child = struct_.borrow_mut().get_child(error_struct::ATTR, a);
                if matches!(child.borrow().value, StructValue::None) {
                    child.borrow_mut().value = StructValue::Pair(a.clone(), "PUT VALUE HERE".into());
                }
                struct_ = child;
            }
        }
        struct_.borrow_mut().add_error(severity, &msg);
    }

    /// Retrieves raw error data for custom formatter to use
    pub fn get_raw(&self) -> &[RawError] {
        &self.errors
    }

    /// Default HTML formatting implementation for error messages
    pub fn get_html_formatted(&self, config: &Config, context: &Context, errors: Option<&[RawError]>) -> String {
        let mut ret = Vec::new();
        let generator = Generator::new(config, context);
        let errors = errors.unwrap_or(&self.errors);

        // 'At line' message needs to be removed

        // generation code for new structure goes here. It needs to be recursive.
        for (line, col_array) in &self.lines {
            if *line == -1 {
                continue;
            }
            for (col, struct_) in col_array {
                self.render_struct(&generator, &mut ret, struct_, Some(*line), Some(*col));
            }
        }
        if let Some(s) = self.lines.get(&-1).and_then(|m| m.get(&0)) {
            self.render_struct(&generator, &mut ret, s, None, None);
        }

        if errors.is_empty() {
            format!("<p>{}</p>", self.locale.get_message("ErrorCollector: No errors"))
        } else {
            format!("<ul><li>{}</li></ul>", ret.join("</li><li>"))
        }
    }

    fn render_struct(&self, generator: &Generator, ret: &mut Vec<String>, struct_: &ErrorStructRef, line: Option<i64>, col: Option<i64>) {
        let mut stack: Vec<ErrorStructRef> = vec![struct_.clone()];
        while let Some(current) = stack.pop() {
            let current = current.borrow();
            for (severity, msg) in &current.errors {
                let mut string = String::new();
                string.push_str("<div>");
                // W3C uses an icon to indicate the severity of the error.
                let error = self.locale.get_error_name(*severity);
                string.push_str(&format!("<span class=\"error e{severity}\"><strong>{error}</strong></span> "));
                if let (Some(line), Some(col)) = (line, col) {
                    string.push_str(&format!("<em class=\"location\">Line {line}, Column {col}: </em> "));
                } else {
                    string.push_str("<em class=\"location\">End of Document: </em> ");
                }
                string.push_str(&format!("<strong class=\"description\">{}</strong> ", generator.escape(msg, Quotes::Compat)));
                string.push_str("</div>");
                // Here, have a marker for the character on the column appropriate.
                // Be sure to clip extremely long lines.
                ret.push(string);
            }
            for (_, array) in current.children.iter() {
                let mut rev: Vec<ErrorStructRef> = array.values().cloned().collect();
                rev.reverse();
                stack.extend(rev);
            }
        }
    }
}
