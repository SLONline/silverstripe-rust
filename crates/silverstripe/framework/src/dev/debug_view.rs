//! SilverStripe\Dev\DebugView – the HTML output of the /dev pages, error reports and debug values

use super::backtrace::{self, basename, Frame};
use super::debug::{print_r, var_export, Caller};
use crate::control::join_links;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::raw2xml;
use crate::view::Engine;

/// `SilverStripe\Dev\DebugView`: renders the /dev pages, errors and debug values as HTML
pub struct DebugView<'a> {
    /// the templates of the /dev pages
    pub engine: &'a Engine,
    /// `$_SERVER['REQUEST_METHOD']`
    pub request_method: String,
    /// `$_SERVER['REQUEST_URI']` (path and query as requested)
    pub request_uri: String,
    /// Director::absoluteBaseURL() without the trailing slash (e.g. `http://example.com`)
    pub absolute_base_url: String,
}

use crate::core::convert::htmlentities_compat;

impl DebugView<'_> {
    /// DebugView::Breadcrumbs(): a link for each segment of the request path
    pub fn breadcrumbs(&self) -> String {
        // the base path is "/": the request URI without its leading slash, path only
        let rel = self.request_uri.get(1..).unwrap_or("");
        let rel_path = rel.split(['?', '#']).next().unwrap_or("");
        let mut path_part = String::new();
        let mut links = vec![];
        for part in rel_path.split('/') {
            if !part.is_empty() {
                path_part = join_links(&[&path_part, part]);
                let href = join_links(&[&self.absolute_base_url, &path_part]);
                links.push(format!("<a href=\"{href}\">{part}</a>"));
            }
        }
        links.join("&nbsp;&rarr;&nbsp;")
    }

    /// DebugView::renderHeader()
    pub fn render_header(&self) -> String {
        let url = htmlentities_compat(&format!("{} {}", self.request_method, self.request_uri));
        let debug_css = self.engine.module_resource_url("silverstripe/framework:client/styles/debug.css");
        format!(
            "<!DOCTYPE html><html><head><title>{url}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"{debug_css}\" /><meta name=\"robots\" content=\"noindex\"></head><body>"
        )
    }

    /// DebugView::renderInfo(); `description` is HTML
    pub fn render_info(&self, title: &str, subtitle: &str, description: Option<&str>) -> String {
        let mut out = String::from("<div class=\"info header\">");
        out.push_str(&format!("<h1>{}</h1>", raw2xml(title)));
        if !subtitle.is_empty() {
            out.push_str(&format!("<h3>{}</h3>", raw2xml(subtitle)));
        }
        match description.filter(|d| !d.is_empty()) {
            Some(d) => out.push_str(&format!("<p>{d}</p>")),
            None => out.push_str(&self.breadcrumbs()),
        }
        out.push_str("</div>");
        out
    }

    /// DebugView::renderFooter()
    pub fn render_footer(&self) -> String {
        "</body></html>".into()
    }

    /// DebugView::renderError(): `html_errors` is ini_get('html_errors') (on by default)
    pub fn render_error(&self, http_request: &str, errno: i64, errstr: &str, errfile: &str, errline: i64, html_errors: bool) -> String {
        let (title, class) = error_type(errno);
        let errstr = if html_errors { crate::view::dbfield::strip_tags(errstr) } else { raw2xml(errstr) };
        format!(
            "<div class=\"header info {class}\"><h1>[{title}] {errstr}</h1><h3>{}</h3><p>Line <strong>{errline}</strong> in <strong>{errfile}</strong></p></div>",
            htmlentities_compat(http_request)
        )
    }

    /// DebugView::renderSourceFragment(): `lines` are (line number, line with its newline)
    pub fn render_source_fragment(&self, lines: &[(i64, String)], errline: i64) -> String {
        let mut out = String::from("<div class=\"info\"><h3>Source</h3><pre>");
        for (offset, line) in lines {
            let line = htmlentities_compat(line);
            if *offset == errline {
                out.push_str(&format!("<span>{offset}</span> <span class=\"error\">{line}</span>"));
            } else {
                out.push_str(&format!("<span>{offset}</span> {line}"));
            }
        }
        out.push_str("</pre></div>");
        out
    }

    /// DebugView::renderTrace()
    pub fn render_trace(&self, trace: &[Frame]) -> String {
        format!("<div class=\"info\"><h3>Trace</h3>{}</div>", backtrace::get_rendered_backtrace(trace, false, &[], &|_, _| false))
    }

    /// DebugView::renderParagraph()
    pub fn render_paragraph(&self, text: &str) -> String {
        format!("<div class=\"info\"><p>{text}</p></div>")
    }

    /// DebugView::renderVariable()
    pub fn render_variable(&self, val: &PhpValue, caller: &Caller) -> String {
        let mut out = String::from("<pre style=\"background-color:#ccc;padding:5px;font-size:14px;line-height:18px;\">");
        out.push_str(&format!("<span style=\"font-size: 12px;color:#666;\">{} - </span>\n", format_caller(caller)));
        match val {
            PhpValue::Str(s) => out.push_str(&crate::core::convert::wordwrap(s, COLUMNS)),
            v => out.push_str(&var_export(v)),
        }
        out.push_str("</pre>");
        out
    }

    /// DebugView::renderMessage()
    pub fn render_message(&self, message: &str, caller: &Caller, show_header: bool) -> String {
        let header = if show_header { format!("<b>Debug (line {} of {}):</b>\n", caller.line, basename(&caller.file)) } else { String::new() };
        format!("<p class=\"alert alert-warning\">\n{header}{}</p>\n", raw2xml(message))
    }

    /// DebugView::debugVariable()
    pub fn debug_variable(&self, val: &PhpValue, caller: &Caller, show_header: bool) -> String {
        let text = self.debug_variable_text(val);
        if !show_header {
            return text;
        }
        format!(
            "<div style=\"background-color: white; text-align: left;\">\n<hr>\n<h3>Debug <span style=\"font-size: 65%\">({})</span>\n</h3>\n{text}</div>",
            format_caller(caller)
        )
    }

    /// DebugView::debugVariableText()
    pub fn debug_variable_text(&self, val: &PhpValue) -> String {
        match val {
            PhpValue::Array(items) => {
                let mut result = String::new();
                for (k, v) in items {
                    let key = match k {
                        crate::php_serialize::Key::Int(i) => i.to_string(),
                        crate::php_serialize::Key::Str(s) => raw2xml(s),
                    };
                    result.push_str(&format!("<li>{key} = {}</li>\n", self.debug_variable_text(v)));
                }
                format!("<ul>\n{result}</ul>\n")
            }
            PhpValue::Object(..) => var_export(val),
            PhpValue::Bool(b) => format!("(bool) {b}"),
            v => format!("<pre style=\"font-family: Courier new, serif\">{}</pre>\n", raw2xml(&v.to_php_string())),
        }
    }
}

/// DebugView.columns
pub const COLUMNS: usize = 100;

/// DebugView::$error_types (title, CSS class) by error number; DebugView::$unknown_error otherwise
pub fn error_type(errno: i64) -> (&'static str, &'static str) {
    match errno {
        0 => ("Emergency", "error"),
        1 => ("Alert", "error"),
        // 2 => Critical is overwritten by E_WARNING (2) in the PHP array
        3 => ("Error", "error"),
        4 => ("Warning", "warning"),
        5 => ("Notice", "notice"),
        6 => ("Information", "info"),
        7 => ("SilverStripe\\Dev\\Debug", "debug"),
        E_USER_ERROR => ("User Error", "error"),
        E_CORE_ERROR => ("Core Error", "error"),
        E_NOTICE => ("Notice", "notice"),
        E_USER_NOTICE => ("User Notice", "notice"),
        E_DEPRECATED => ("Deprecated", "notice"),
        E_USER_DEPRECATED => ("User Deprecated", "notice"),
        E_WARNING => ("Warning", "warning"),
        E_CORE_WARNING => ("Core Warning", "warning"),
        E_USER_WARNING => ("User Warning", "warning"),
        E_RECOVERABLE_ERROR => ("Recoverable Error", "warning"),
        _ => ("Unknown Error", "error"),
    }
}

/// is an error number one of DebugView::$error_types
pub fn is_known_error_type(errno: i64) -> bool {
    error_type(errno).0 != "Unknown Error"
}

/// PHP's `E_WARNING`
pub const E_WARNING: i64 = 2;
/// PHP's `E_NOTICE`
pub const E_NOTICE: i64 = 8;
/// PHP's `E_CORE_ERROR`
pub const E_CORE_ERROR: i64 = 16;
/// PHP's `E_CORE_WARNING`
pub const E_CORE_WARNING: i64 = 32;
/// PHP's `E_USER_ERROR`
pub const E_USER_ERROR: i64 = 256;
/// PHP's `E_USER_WARNING`
pub const E_USER_WARNING: i64 = 512;
/// PHP's `E_USER_NOTICE`
pub const E_USER_NOTICE: i64 = 1024;
/// PHP's `E_RECOVERABLE_ERROR`
pub const E_RECOVERABLE_ERROR: i64 = 4096;
/// PHP's `E_DEPRECATED`
pub const E_DEPRECATED: i64 = 8192;
/// PHP's `E_USER_DEPRECATED`
pub const E_USER_DEPRECATED: i64 = 16384;

/// DebugView::formatCaller()
pub fn format_caller(caller: &Caller) -> String {
    let mut out = format!("{}:{}", basename(&caller.file), caller.line);
    if !caller.class.is_empty() && !caller.function.is_empty() {
        out.push_str(&format!(" - {}::{}()", caller.class, caller.function));
    }
    out
}

/// print_r() for the CLI view's object output
pub fn print_r_value(val: &PhpValue) -> String {
    print_r(val)
}
