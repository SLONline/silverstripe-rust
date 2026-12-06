//! SilverStripe\Dev\Debug – debug output of values and messages (show, endshow, dump, text, message), in
//! HTML (DebugView) or as text (CliDebugView), plus PHP's var_export()/print_r() for it.

use super::cli_debug_view::CliDebugView;
use super::debug_view::DebugView;
use crate::php_serialize::{Key, PhpValue};

/// Debug::caller(): where the debug call was made
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caller {
    /// the file of the call
    pub file: String,
    /// the line of the call
    pub line: i64,
    /// the class of the calling method
    pub class: String,
    /// the calling function or method
    pub function: String,
}

/// the view create_debug_view() picks
pub enum DebugRenderer<'a> {
    /// the HTML view (DebugView)
    Html(DebugView<'a>),
    /// the text view (CliDebugView)
    Cli(CliDebugView),
}

impl DebugRenderer<'_> {
    /// DebugView::debugVariable()
    pub fn debug_variable(&self, val: &PhpValue, caller: &Caller, show_header: bool) -> String {
        match self {
            DebugRenderer::Html(v) => v.debug_variable(val, caller, show_header),
            DebugRenderer::Cli(v) => v.debug_variable(val, caller, show_header),
        }
    }
    /// DebugView::debugVariableText()
    pub fn debug_variable_text(&self, val: &PhpValue) -> String {
        match self {
            DebugRenderer::Html(v) => v.debug_variable_text(val),
            DebugRenderer::Cli(v) => v.debug_variable_text(val),
        }
    }
    /// DebugView::renderVariable()
    pub fn render_variable(&self, val: &PhpValue, caller: &Caller) -> String {
        match self {
            DebugRenderer::Html(v) => v.render_variable(val, caller),
            DebugRenderer::Cli(v) => v.render_variable(val, caller),
        }
    }
    /// DebugView::renderMessage()
    pub fn render_message(&self, message: &str, caller: &Caller, show_header: bool) -> String {
        match self {
            DebugRenderer::Html(v) => v.render_message(message, caller, show_header),
            DebugRenderer::Cli(v) => v.render_message(message, caller, show_header),
        }
    }
}

/// Debug::supportsHTML(): not on the CLI; else by the request's Accept header (text/html or */*, but
/// not application/json)
pub fn supports_html(is_cli: bool, accept: Option<&str>) -> bool {
    if is_cli {
        return false;
    }
    let accepted: Vec<&str> = accept.map(|a| a.split(',').map(str::trim).collect()).unwrap_or_default();
    if accepted.contains(&"text/html") {
        return true;
    }
    if accepted.contains(&"application/json") {
        return false;
    }
    accepted.contains(&"*/*")
}

/// Debug::show() / Debug::endshow() output (nothing on a live site)
pub fn show(view: &DebugRenderer, is_live: bool, val: &PhpValue, caller: &Caller, show_header: bool) -> String {
    if is_live {
        return String::new();
    }
    view.debug_variable(val, caller, show_header)
}

/// Debug::message() output (nothing on a live site)
pub fn message(view: &DebugRenderer, is_live: bool, msg: &str, caller: &Caller, show_header: bool) -> String {
    if is_live {
        return String::new();
    }
    view.render_message(msg, caller, show_header)
}

/// Debug::dump() output
pub fn dump(view: &DebugRenderer, val: &PhpValue, caller: &Caller) -> String {
    view.render_variable(val, caller)
}

/// Debug::text()
pub fn text(view: &DebugRenderer, val: &PhpValue) -> String {
    view.debug_variable_text(val)
}

fn export_key(k: &Key) -> String {
    match k {
        Key::Int(i) => i.to_string(),
        Key::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
    }
}

/// var_export() of a float (serialize_precision -1: the shortest repr, `.0` on whole numbers)
fn export_float(f: f64) -> String {
    if f.is_nan() {
        return "NAN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF".into() } else { "-INF".into() };
    }
    let s = format!("{f:?}");
    match s.split_once('e') {
        Some((m, e)) => {
            let e: i32 = e.parse().unwrap_or(0);
            let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
            format!("{m}E{}{}", if e < 0 { "-" } else { "+" }, e.abs())
        }
        None => s,
    }
}

/// var_export($val, true)
pub fn var_export(val: &PhpValue) -> String {
    fn go(val: &PhpValue, indent: usize) -> String {
        match val {
            PhpValue::Null => "NULL".into(),
            PhpValue::Bool(b) => b.to_string(),
            PhpValue::Int(i) => i.to_string(),
            PhpValue::Float(f) => export_float(*f),
            PhpValue::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
            PhpValue::Array(items) => {
                let pad = " ".repeat(indent);
                let mut out = String::from("array (\n");
                for (k, v) in items {
                    let inner = go(v, indent + 2);
                    if matches!(v, PhpValue::Array(_) | PhpValue::Object(..)) {
                        out.push_str(&format!("{pad}  {} => \n{pad}  {inner},\n", export_key(k)));
                    } else {
                        out.push_str(&format!("{pad}  {} => {inner},\n", export_key(k)));
                    }
                }
                out.push_str(&format!("{pad})"));
                out
            }
            PhpValue::Object(class, _) => format!("\\{class}::__set_state(array(\n{})", " ".repeat(indent) + ")"),
        }
    }
    go(val, 0)
}

/// print_r($val, true)
pub fn print_r(val: &PhpValue) -> String {
    fn go(val: &PhpValue, indent: usize) -> String {
        match val {
            PhpValue::Array(items) => {
                let pad = " ".repeat(indent);
                let mut out = format!("Array\n{pad}(\n");
                for (k, v) in items {
                    let key = match k {
                        Key::Int(i) => i.to_string(),
                        Key::Str(s) => s.clone(),
                    };
                    out.push_str(&format!("{pad}    [{key}] => {}\n", go(v, indent + 8)));
                }
                out.push_str(&format!("{pad})\n"));
                out
            }
            PhpValue::Object(class, _) => format!("{class} Object\n{}(\n{})\n", " ".repeat(indent), " ".repeat(indent)),
            v => v.to_php_string(),
        }
    }
    go(val, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn var_export_formats() {
        let mut inner = PhpValue::arr();
        inner.set("b", PhpValue::Int(2));
        let mut a = PhpValue::arr();
        a.set("a", PhpValue::str("it's"));
        a.set("n", inner);
        a.set("f", PhpValue::Float(1.0));
        assert_eq!(var_export(&a), "array (\n  'a' => 'it\\'s',\n  'n' => \n  array (\n    'b' => 2,\n  ),\n  'f' => 1.0,\n)");
        assert_eq!(var_export(&PhpValue::Null), "NULL");
        assert_eq!(var_export(&PhpValue::Float(0.1)), "0.1");
    }

    #[test]
    fn print_r_formats() {
        let mut a = PhpValue::arr();
        a.set("x", PhpValue::Int(1));
        assert_eq!(print_r(&a), "Array\n(\n    [x] => 1\n)\n");
    }

    #[test]
    fn accept_header() {
        assert!(supports_html(false, Some("text/html,application/xhtml+xml")));
        assert!(!supports_html(false, Some("application/json, */*")));
        assert!(supports_html(false, Some("*/*")));
        assert!(!supports_html(true, Some("text/html")));
        assert!(!supports_html(false, None));
    }
}
