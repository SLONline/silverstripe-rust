//! SilverStripe\Dev\Backtrace – filtering and rendering of a call trace (a PHP `debug_backtrace()` /
//! `Exception::getTrace()`; on the Rust side the frames are built by whoever reports the error).

use crate::core::convert::htmlentities_compat;
use crate::php_serialize::PhpValue;

/// one argument of a frame
#[derive(Clone, Debug, PartialEq)]
pub enum TraceArg {
    /// an object: `get_class($arg)`
    Object(String),
    /// a scalar or an array (`'Array'`)
    Value(PhpValue),
}

impl TraceArg {
    /// the text full_func_name() shows: the class of an object, 'Array', else strval()
    fn text(&self) -> String {
        match self {
            TraceArg::Object(class) => class.clone(),
            TraceArg::Value(PhpValue::Array(_)) => "Array".into(),
            TraceArg::Value(v) => v.to_php_string(),
        }
    }
}

/// a frame of a backtrace
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// `file`: the file of the call
    pub file: Option<String>,
    /// `line`: the line of the call
    pub line: Option<i64>,
    /// `class`: the class of a method call
    pub class: Option<String>,
    /// `->` or `::`
    pub type_: Option<String>,
    /// `function`: the called function or method
    pub function: String,
    /// `args`: the arguments of the call, when the trace has them
    pub args: Option<Vec<TraceArg>>,
}

/// an entry of Backtrace.ignore_function_args: a function, or a method of a class (`*`: any class)
#[derive(Clone, Debug, PartialEq)]
pub enum IgnoredArgs {
    /// a function, by name
    Function(String),
    /// a method: class (`*`: any class) and method name
    Method(String, String),
}

/// _config/backtrace.yml
pub fn ignore_function_args() -> Vec<IgnoredArgs> {
    let f = |n: &str| IgnoredArgs::Function(n.into());
    let m = |c: &str, n: &str| IgnoredArgs::Method(c.into(), n.into());
    vec![
        f("mssql_connect"),
        f("mysql_connect"),
        f("pg_connect"),
        m("mysqli", "mysqli"),
        m("mysqli", "real_connect"),
        m("mysqli", "select_db"),
        m("SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\GetParameter", "buildConfirmationItem"),
        m("SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\Url", "buildConfirmationItem"),
        m("SilverStripe\\Control\\Middleware\\ConfirmationMiddleware\\UrlPathStartswith", "buildConfirmationItem"),
        m("SilverStripe\\ORM\\DB", "connect"),
        m("SilverStripe\\ORM\\DB", "createDatabase"),
        m("SilverStripe\\Security\\Confirmation\\Item", "__construct"),
    ]
}

const DEFAULT_IGNORED_FUNCTIONS: &[&str] = &[
    "SilverStripe\\Logging\\Log::log",
    "SilverStripe\\Dev\\Backtrace::backtrace",
    "SilverStripe\\Dev\\Backtrace::filtered_backtrace",
    "Zend_Log_Writer_Abstract->write",
    "Zend_Log->log",
    "Zend_Log->__call",
    "Zend_Log->err",
    "SilverStripe\\Dev\\DebugView->renderTrace",
    "SilverStripe\\Dev\\CliDebugView->renderTrace",
    "SilverStripe\\Dev\\Debug::emailError",
    "SilverStripe\\Dev\\Debug::warningHandler",
    "SilverStripe\\Dev\\Debug::noticeHandler",
    "SilverStripe\\Dev\\Debug::fatalHandler",
    "errorHandler",
    "SilverStripe\\Dev\\Debug::showError",
    "SilverStripe\\Dev\\Debug::backtrace",
    "exceptionHandler",
];

/// Backtrace::filter_backtrace(): drop the leading frames of the error handling itself and replace the
/// arguments of the functions in ignore_function_args by `<filtered>`; `is_subclass` is is_subclass_of()
pub fn filter_backtrace(bt: &[Frame], ignored_functions: &[&str], is_subclass: &dyn Fn(&str, &str) -> bool) -> Vec<Frame> {
    let mut start = 0;
    while start < bt.len() {
        let name = full_func_name(&bt[start], false, 10000);
        if !DEFAULT_IGNORED_FUNCTIONS.contains(&name.as_str()) && !ignored_functions.contains(&name.as_str()) {
            break;
        }
        start += 1;
    }
    let ignored_args = ignore_function_args();
    bt[start..]
        .iter()
        .map(|frame| {
            let matched = match &frame.class {
                Some(class) if !class.is_empty() => ignored_args.iter().any(|spec| match spec {
                    IgnoredArgs::Method(c, f) => (c == "*" || class == c || is_subclass(class, c)) && frame.function == *f,
                    IgnoredArgs::Function(_) => false,
                }),
                _ => ignored_args.iter().any(|spec| matches!(spec, IgnoredArgs::Function(f) if *f == frame.function)),
            };
            let mut frame = frame.clone();
            if matched {
                if let Some(args) = frame.args.as_mut() {
                    args.iter_mut().for_each(|a| *a = TraceArg::Value(PhpValue::str("<filtered>")));
                }
            }
            frame
        })
        .collect()
}

/// Backtrace::full_func_name()
pub fn full_func_name(item: &Frame, show_args: bool, arg_char_limit: usize) -> String {
    let mut name = format!("{}{}{}", item.class.as_deref().unwrap_or(""), item.type_.as_deref().unwrap_or(""), item.function);
    if let Some(args) = item.args.as_ref().filter(|_| show_args) {
        let args: Vec<String> = args
            .iter()
            .map(|a| {
                let s = a.text();
                if !matches!(a, TraceArg::Object(_)) && s.len() > arg_char_limit {
                    format!("{}...", String::from_utf8_lossy(&s.as_bytes()[..arg_char_limit]))
                } else {
                    s
                }
            })
            .collect();
        name.push_str(&format!("({})", args.join(", ")));
    }
    name
}

/// basename()
pub fn basename(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or("")
}

/// Backtrace::get_rendered_backtrace(): an HTML list, or plain text (CLI, ajax)
pub fn get_rendered_backtrace(bt: &[Frame], plain_text: bool, ignored_functions: &[&str], is_subclass: &dyn Fn(&str, &str) -> bool) -> String {
    if bt.is_empty() {
        return String::new();
    }
    let bt = filter_backtrace(bt, ignored_functions, is_subclass);
    let mut result = if plain_text { String::new() } else { "<ul>".into() };
    for item in &bt {
        if plain_text {
            result.push_str(&full_func_name(item, true, 10000));
            result.push('\n');
            if let (Some(line), Some(file)) = (item.line, &item.file) {
                result.push_str(&format!("{}:{line}\n", basename(file)));
            }
            result.push('\n');
        } else {
            let name = if item.function == "user_error" {
                item.args.as_ref().and_then(|a| a.first()).map(|a| a.text()).unwrap_or_default()
            } else {
                full_func_name(item, true, 10000)
            };
            result.push_str(&format!("<li><b>{}</b>\n<br />\n", htmlentities_compat(&name)));
            if let Some(file) = &item.file {
                result.push_str(&htmlentities_compat(basename(file)));
            }
            if let Some(line) = item.line {
                result.push_str(&format!(":{line}"));
            }
            result.push_str("</li>\n");
        }
    }
    if !plain_text {
        result.push_str("</ul>");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(class: &str, type_: &str, function: &str, args: Vec<TraceArg>) -> Frame {
        Frame {
            file: Some("/var/www/src/Foo.php".into()),
            line: Some(12),
            class: (!class.is_empty()).then(|| class.into()),
            type_: (!type_.is_empty()).then(|| type_.into()),
            function: function.into(),
            args: Some(args),
        }
    }

    #[test]
    fn renders_and_filters() {
        let no = |_: &str, _: &str| false;
        let bt = vec![
            frame("SilverStripe\\Dev\\Debug", "::", "showError", vec![]),
            frame("SilverStripe\\ORM\\DB", "::", "connect", vec![TraceArg::Value(PhpValue::str("secret"))]),
            frame("", "", "strlen", vec![TraceArg::Value(PhpValue::arr()), TraceArg::Object("Foo\\Bar".into()), TraceArg::Value(PhpValue::Bool(true))]),
        ];
        let html = get_rendered_backtrace(&bt, false, &[], &no);
        assert_eq!(
            html,
            "<ul><li><b>SilverStripe\\ORM\\DB::connect(&lt;filtered&gt;)</b>\n<br />\nFoo.php:12</li>\n<li><b>strlen(Array, Foo\\Bar, 1)</b>\n<br />\nFoo.php:12</li>\n</ul>"
        );
        let text = get_rendered_backtrace(&bt[2..], true, &[], &no);
        assert_eq!(text, "strlen(Array, Foo\\Bar, 1)\nFoo.php:12\n\n");
    }
}
