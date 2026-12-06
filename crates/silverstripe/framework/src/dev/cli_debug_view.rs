//! SilverStripe\Dev\CliDebugView – the text version of DebugView (CLI and non-HTML requests), with
//! SilverStripe\Dev\CLI's ANSI colours.

use super::backtrace::{self, basename, Frame};
use super::debug::{print_r, var_export, Caller};
use super::debug_view::{error_type, format_caller, is_known_error_type, COLUMNS};
use crate::core::convert::wordwrap;
use crate::php_serialize::{Key, PhpValue};

/// SilverStripe\Dev\CLI
pub mod cli {
    use std::io::IsTerminal;

    /// CLI::supports_colour(): STDOUT is a terminal (and the `_` env var isn't a buildbot)
    pub fn supports_colour() -> bool {
        if std::env::var("_").is_ok_and(|v| v.contains("buildbot")) {
            return false;
        }
        std::io::stdout().is_terminal()
    }

    fn colour(name: &str) -> u8 {
        match name {
            "black" => 0,
            "red" => 1,
            "green" => 2,
            "yellow" => 3,
            "blue" => 4,
            "magenta" => 5,
            "cyan" => 6,
            _ => 7,
        }
    }

    /// CLI::start_colour()
    pub fn start_colour(fg: Option<&str>, bg: Option<&str>, bold: bool) -> String {
        if !supports_colour() {
            return String::new();
        }
        let mut prefix = String::new();
        if fg.is_some() || bold {
            prefix.push_str(&format!("\x1b[{}3{}m", if bold { "1;" } else { "" }, colour(fg.unwrap_or("white"))));
        }
        if let Some(bg) = bg {
            prefix.push_str(&format!("\x1b[4{}m", colour(bg)));
        }
        prefix
    }

    /// CLI::end_colour()
    pub fn end_colour() -> String {
        if supports_colour() { "\x1b[0m".into() } else { String::new() }
    }

    /// CLI::text()
    pub fn text(text: &str, fg: Option<&str>, bg: Option<&str>, bold: bool) -> String {
        if !supports_colour() {
            return text.to_string();
        }
        if fg.is_some() || bg.is_some() || bold {
            format!("{}{text}{}", start_colour(fg, bg, bold), end_colour())
        } else {
            text.to_string()
        }
    }
}

/// wordwrap() with its own break string, for a line of a file (its only newline is the trailing one)
fn wordwrap_break(text: &str, width: usize, brk: &str) -> String {
    let (body, nl) = match text.strip_suffix('\n') {
        Some(b) => (b, "\n"),
        None => (text, ""),
    };
    format!("{}{nl}", wordwrap(body, width).replace('\n', brk))
}

/// `SilverStripe\Dev\CliDebugView`: renders errors and debug values as plain text
pub struct CliDebugView;

impl CliDebugView {
    /// CliDebugView::renderHeader()
    pub fn render_header(&self) -> String {
        String::new()
    }

    /// CliDebugView::renderFooter()
    pub fn render_footer(&self) -> String {
        String::new()
    }

    /// CliDebugView::renderError()
    pub fn render_error(&self, http_request: &str, errno: i64, errstr: &str, errfile: &str, errline: i64) -> String {
        let title = if is_known_error_type(errno) { error_type(errno).0.to_string() } else { format!("UNKNOWN TYPE, ERRNO {errno}") };
        let mut out = cli::text(&format!("ERROR [{title}]: {errstr}\nIN {http_request}\n"), Some("red"), None, true);
        out.push_str(&cli::text(&format!("Line {errline} in {errfile}\n\n"), Some("red"), None, false));
        out
    }

    /// CliDebugView::renderSourceFragment()
    pub fn render_source_fragment(&self, lines: &[(i64, String)], errline: i64) -> String {
        let mut out = String::from("Source\n======\n");
        for (offset, line) in lines {
            out.push_str(if *offset == errline { "* " } else { "  " });
            out.push_str(&format!("{:<5}", format!("{offset}:")));
            out.push_str(&wordwrap_break(line, COLUMNS, "\n       "));
        }
        out.push('\n');
        out
    }

    /// CliDebugView::renderTrace()
    pub fn render_trace(&self, trace: &[Frame]) -> String {
        format!("Trace\n=====\n{}", backtrace::get_rendered_backtrace(trace, true, &[], &|_, _| false))
    }

    /// CliDebugView::renderParagraph()
    pub fn render_paragraph(&self, text: &str) -> String {
        format!("{}\n\n", wordwrap(text, COLUMNS))
    }

    /// CliDebugView::renderInfo()
    pub fn render_info(&self, title: &str, subtitle: &str, description: Option<&str>) -> String {
        let mut out = format!("{}\n", wordwrap(&title.to_uppercase(), COLUMNS));
        out.push_str(&format!("{}\n", wordwrap(subtitle, COLUMNS)));
        out.push_str(&format!("{}\n", "-".repeat(COLUMNS.min(title.len().max(subtitle.len())))));
        out.push_str(&format!("{}\n\n", wordwrap(description.unwrap_or(""), COLUMNS)));
        out
    }

    /// CliDebugView::renderVariable()
    pub fn render_variable(&self, val: &PhpValue, caller: &Caller) -> String {
        let rule = cli::text(&"=".repeat(COLUMNS), Some("green"), None, false);
        let mut out = format!("\n{rule}\n{}\n\n", cli::text(&format_caller(caller), Some("blue"), None, true));
        match val {
            PhpValue::Str(s) => out.push_str(&wordwrap(s, COLUMNS)),
            v => out.push_str(&var_export(v)),
        }
        out.push_str(&format!("\n{rule}\n"));
        out
    }

    /// CliDebugView::debugVariable()
    pub fn debug_variable(&self, val: &PhpValue, caller: &Caller, show_header: bool) -> String {
        let text = self.debug_variable_text(val);
        if show_header { format!("Debug ({})\n{text}\n\n", format_caller(caller)) } else { text }
    }

    /// CliDebugView::debugVariableText()
    pub fn debug_variable_text(&self, val: &PhpValue) -> String {
        match val {
            PhpValue::Array(items) => items
                .iter()
                .map(|(k, v)| {
                    let key = match k {
                        Key::Int(i) => i.to_string(),
                        Key::Str(s) => s.clone(),
                    };
                    format!("{key} = {}\n", self.debug_variable_text(v))
                })
                .collect(),
            PhpValue::Object(..) => print_r(val),
            PhpValue::Bool(b) => format!("(bool) {b}"),
            PhpValue::Str(s) => wordwrap(s, COLUMNS),
            v => var_export(v),
        }
    }

    /// CliDebugView::renderMessage()
    pub fn render_message(&self, message: &str, caller: &Caller, show_header: bool) -> String {
        let header = if show_header { format!("Debug (line {} of {}):\n", caller.line, basename(&caller.file)) } else { String::new() };
        format!("{header}{message}\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_output() {
        let v = CliDebugView;
        assert_eq!(v.render_info("Title", "Sub", Some("Desc")), "TITLE\nSub\n-----\nDesc\n\n");
        let mut a = PhpValue::arr();
        a.set("k", PhpValue::Bool(false));
        assert_eq!(v.debug_variable_text(&a), "k = (bool) false\n");
        assert_eq!(v.render_source_fragment(&[(9, "a\n".into()), (10, "b\n".into())], 10), "Source\n======\n  9:   a\n* 10:  b\n\n");
        let caller = Caller { file: "/x/Foo.php".into(), line: 3, ..Default::default() };
        assert_eq!(v.render_message("hi", &caller, true), "Debug (line 3 of Foo.php):\nhi\n\n");
    }
}
