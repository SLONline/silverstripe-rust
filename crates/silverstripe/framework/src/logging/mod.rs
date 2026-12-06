//! `SilverStripe\Logging`: how an uncaught error is shown (_config/logging.yml). In dev the
//! ErrorOutputHandler formats it with the DetailedErrorFormatter (message, source, trace); elsewhere with the
//! friendly formatter (errorpage's ErrorPageErrorFormatter, falling back to DebugViewFriendlyErrorFormatter),
//! while the CLI always gets the details.

use crate::dev::backtrace::Frame;
use crate::dev::cli_debug_view::CliDebugView;
use crate::dev::debug::DebugRenderer;
use crate::dev::debug_view::{DebugView, E_USER_DEPRECATED};
use crate::view::dbfield::raw2xml;

/// the Monolog record of an error (`$record['context']`, or an exception in it)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ErrorRecord {
    /// the error number, or the exception's code
    pub code: Option<i64>,
    /// The error message.
    pub message: String,
    /// The file the error happened in.
    pub file: String,
    /// The line the error happened on.
    pub line: i64,
    /// The backtrace, when there is one.
    pub trace: Option<Vec<Frame>>,
    /// get_class() of the exception (the message is then `Uncaught <class>: <message>`)
    pub exception_class: Option<String>,
}

/// Monolog log levels
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// `Logger::DEBUG`.
    Debug = 100,
    /// `Logger::INFO`.
    Info = 200,
    /// `Logger::NOTICE`.
    Notice = 250,
    /// `Logger::WARNING`.
    Warning = 300,
    /// `Logger::ERROR`.
    Error = 400,
    /// `Logger::CRITICAL`.
    Critical = 500,
    /// `Logger::ALERT`.
    Alert = 550,
    /// `Logger::EMERGENCY`.
    Emergency = 600,
}

/// SilverStripe\Logging\DetailedErrorFormatter
pub struct DetailedErrorFormatter;

impl DetailedErrorFormatter {
    /// format(): `http_request` is `<METHOD> <REQUEST_URI>` (`$_SERVER`), when there was a request
    pub fn format(&self, view: &DebugRenderer, record: &ErrorRecord, http_request: Option<&str>) -> String {
        let message = match &record.exception_class {
            Some(class) => format!("Uncaught {class}: {}", record.message),
            None => record.message.clone(),
        };
        self.output(view, record.code.unwrap_or(0), &message, &record.file, record.line, record.trace.as_deref().unwrap_or(&[]), http_request)
    }

    /// formatBatch()
    pub fn format_batch(&self, view: &DebugRenderer, records: &[ErrorRecord], http_request: Option<&str>) -> String {
        records.iter().map(|r| self.format(view, r, http_request)).collect::<Vec<_>>().join("\n")
    }

    /// output(): header, error, the 16 source lines around the error line, trace, footer
    #[allow(clippy::too_many_arguments)]
    pub fn output(&self, view: &DebugRenderer, errno: i64, errstr: &str, errfile: &str, errline: i64, trace: &[Frame], http_request: Option<&str>) -> String {
        let http_request = http_request.unwrap_or("");
        let lines = source_lines(errfile, errline);
        match view {
            DebugRenderer::Html(v) => {
                let mut out = v.render_header();
                out.push_str(&v.render_error(http_request, errno, errstr, errfile, errline, true));
                if let Some(lines) = &lines {
                    out.push_str(&v.render_source_fragment(lines, errline));
                }
                out.push_str(&v.render_trace(trace));
                out.push_str(&v.render_footer());
                out
            }
            DebugRenderer::Cli(v) => {
                let mut out = v.render_header();
                out.push_str(&v.render_error(http_request, errno, errstr, errfile, errline));
                if let Some(lines) = &lines {
                    out.push_str(&v.render_source_fragment(lines, errline));
                }
                out.push_str(&v.render_trace(trace));
                out.push_str(&v.render_footer());
                out
            }
        }
    }
}

/// file($errfile) renumbered from 1, sliced to 16 lines from `errline - 10` (None: no such file)
pub fn source_lines(file: &str, errline: i64) -> Option<Vec<(i64, String)>> {
    let content = std::fs::read_to_string(file).ok()?;
    let lines: Vec<(i64, String)> = content.split_inclusive('\n').enumerate().map(|(i, l)| (i as i64 + 1, l.to_string())).collect();
    // array_slice() with a negative offset counts from the end
    let len = lines.len() as i64;
    let offset = errline - 10;
    let start = if offset < 0 { (len + offset).max(0) } else { offset.min(len) } as usize;
    Some(lines.into_iter().skip(start).take(16).collect())
}

/// Email::obfuscate($email, 'visible')
pub fn obfuscate_email(email: &str) -> String {
    email.replace('@', " [at] ").replace('.', " [dot] ").replace('-', " [dash] ")
}

/// Email.admin_email: an address, or (address, name)
#[derive(Clone, Debug, PartialEq)]
pub enum AdminEmail {
    /// Only an email address.
    Address(String),
    /// An (address, name) pair.
    Named(String, String),
}

/// SilverStripe\Logging\DebugViewFriendlyErrorFormatter
#[derive(Clone, Debug, PartialEq)]
pub struct DebugViewFriendlyErrorFormatter {
    /// The HTTP status used when the record has no code (500).
    pub status_code: u16,
    /// The title of the error page ("There has been an error").
    pub title: String,
    /// The text under the title, if any.
    pub body: Option<String>,
}

impl Default for DebugViewFriendlyErrorFormatter {
    /// Monolog\Formatter\FormatterInterface.friendly (_config/logging.yml)
    fn default() -> Self {
        DebugViewFriendlyErrorFormatter {
            status_code: 500,
            title: "There has been an error".into(),
            body: Some("The website server has not been able to respond to your request".into()),
        }
    }
}

impl DebugViewFriendlyErrorFormatter {
    /// format(): the record's code, else the status code
    pub fn format(&self, view: &DebugView, record_code: Option<i64>, is_ajax: bool, admin_email: Option<&AdminEmail>) -> String {
        let code = record_code.filter(|c| *c != 0).map(|c| c as u16).unwrap_or(self.status_code);
        self.output(view, code, is_ajax, admin_email)
    }

    /// output(): the title for ajax, else a DebugView page ("Website Error")
    pub fn output(&self, view: &DebugView, _status_code: u16, is_ajax: bool, admin_email: Option<&AdminEmail>) -> String {
        if is_ajax {
            return self.title.clone();
        }
        let mut out = view.render_header();
        out.push_str(&view.render_info("Website Error", &self.title, self.body.as_deref()));
        if let Some(info) = contact_administrator_info(admin_email) {
            out.push_str(&view.render_paragraph(&info));
        }
        out.push_str(&view.render_footer());
        out
    }
}

/// addContactAdministratorInfo()
fn contact_administrator_info(admin_email: Option<&AdminEmail>) -> Option<String> {
    match admin_email? {
        AdminEmail::Address(a) if a.is_empty() => None,
        AdminEmail::Address(a) => Some(format!("Contact an administrator: {}", obfuscate_email(a))),
        AdminEmail::Named(email, name) => Some(format!("Contact {}: {}", raw2xml(name), obfuscate_email(email))),
    }
}

/// what an ErrorOutputHandler writes: the response of a web request, or the text echoed on the CLI
#[derive(Clone, Debug, PartialEq)]
pub enum ErrorOutput {
    /// The HTTP response of a web request.
    Response {
        /// The HTTP status (200 when headers were already sent).
        status: u16,
        /// The `Content-Type` header.
        content_type: String,
        /// The formatted error.
        body: String,
    },
    /// The text echoed on the CLI.
    Cli(String),
    /// the error is not shown (a deprecation notice nobody asked for)
    None,
}

/// SilverStripe\Logging\ErrorOutputHandler
#[derive(Clone, Debug, PartialEq)]
pub struct ErrorOutputHandler {
    /// the lowest level handled ("notice" in dev, "error" elsewhere)
    pub level: Level,
    /// The response's `Content-Type` ("text/html").
    pub content_type: String,
    /// The response's HTTP status (500).
    pub status_code: u16,
}

impl ErrorOutputHandler {
    /// A handler for errors at `level` and above, writing `text/html` with status 500.
    pub fn new(level: Level) -> Self {
        ErrorOutputHandler { level, content_type: "text/html".into(), status_code: 500 }
    }

    /// the dev handler (_config/logging.yml dev-logging)
    pub fn dev() -> Self {
        Self::new(Level::Notice)
    }

    /// the live handler (live-logging)
    pub fn live() -> Self {
        Self::new(Level::Error)
    }

    /// isHandling()
    pub fn is_handling(&self, level: Level) -> bool {
        level >= self.level
    }

    /// shouldShowError(): deprecations only when Deprecation shows them
    pub fn should_show_error(&self, error_code: i64, deprecation_triggering: bool, deprecation_shown: bool) -> bool {
        error_code != E_USER_DEPRECATED || !deprecation_triggering || deprecation_shown
    }

    /// getFormatter(): the CLI formatter (detailed) on the CLI, else the default formatter
    pub fn uses_detailed_formatter(&self, is_cli: bool, is_dev: bool) -> bool {
        is_cli || is_dev
    }

    /// write(): `headers_sent` turns the status into 200
    pub fn write(&self, record: &ErrorRecord, formatted: String, is_cli: bool, headers_sent: bool, deprecation_shown: bool) -> ErrorOutput {
        if let Some(code) = record.code {
            if !self.should_show_error(code, true, deprecation_shown) {
                return ErrorOutput::None;
            }
        }
        if is_cli {
            return ErrorOutput::Cli(formatted);
        }
        let status = if headers_sent { 200 } else { self.status_code };
        ErrorOutput::Response { status, content_type: self.content_type.clone(), body: formatted }
    }
}

/// SilverStripe\Logging\PreformattedEchoHandler::write()
pub fn preformatted_echo(formatted: &str) -> String {
    format!("<pre>{}</pre>", raw2xml(formatted))
}

/// SilverStripe\Logging\ErrorHandler
pub trait ErrorHandler {
    /// start(): register the handler
    fn start(&mut self) -> Result<(), String>;
}

/// SilverStripe\Logging\MonologErrorHandler: the loggers errors and exceptions go to (the default
/// logger and the error handler's)
#[derive(Default)]
pub struct MonologErrorHandler {
    /// The loggers pushed with `push_logger()`.
    pub loggers: Vec<String>,
    /// Whether `start()` has run.
    pub started: bool,
}

impl MonologErrorHandler {
    /// pushLogger()
    pub fn push_logger(&mut self, logger: &str) -> &mut Self {
        self.loggers.push(logger.into());
        self
    }
}

impl ErrorHandler for MonologErrorHandler {
    fn start(&mut self) -> Result<(), String> {
        if self.loggers.is_empty() {
            return Err("No Logger properties passed to MonologErrorHandler. Is your Injector config correct?".into());
        }
        // E_DEPRECATED / E_USER_DEPRECATED are logged as warnings (Monolog ErrorHandler::register())
        self.started = true;
        Ok(())
    }
}

/// the detailed or friendly view for an error, as Debug::create_debug_view() picks it
pub fn renderer<'a>(html: Option<DebugView<'a>>) -> DebugRenderer<'a> {
    match html {
        Some(v) => DebugRenderer::Html(v),
        None => DebugRenderer::Cli(CliDebugView),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_and_detailed_cli() {
        let rec = ErrorRecord { code: Some(256), message: "Boom".into(), file: "/nope.php".into(), line: 3, ..Default::default() };
        let out = DetailedErrorFormatter.format(&renderer(None), &rec, Some("GET /x"));
        assert_eq!(out, "ERROR [User Error]: Boom\nIN GET /x\nLine 3 in /nope.php\n\nTrace\n=====\n");
        assert_eq!(contact_administrator_info(Some(&AdminEmail::Address("a.b-c@x.sk".into()))).unwrap(), "Contact an administrator: a [dot] b [dash] c [at] x [dot] sk");
        let h = ErrorOutputHandler::live();
        assert!(!h.is_handling(Level::Warning));
        assert_eq!(h.write(&rec, "x".into(), false, false, false), ErrorOutput::Response { status: 500, content_type: "text/html".into(), body: "x".into() });
        assert_eq!(preformatted_echo("<a>"), "<pre>&lt;a&gt;</pre>");
        assert!(MonologErrorHandler::default().start().is_err());
    }

    #[test]
    fn source_slice() {
        let dir = std::env::temp_dir().join(format!("ss-rust-logging-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("src.php");
        std::fs::write(&f, (1..=30).map(|i| format!("line{i}\n")).collect::<String>()).unwrap();
        let l = source_lines(&f.to_string_lossy(), 20).unwrap();
        assert_eq!(l.first().unwrap().0, 11);
        assert_eq!(l.len(), 16);
        let l = source_lines(&f.to_string_lossy(), 3).unwrap();
        assert_eq!(l.first().unwrap().0, 24);
    }
}

/// `Logger::setHandlers([new NullHandler()])` of the user logger (LoggerState): nothing logged
static NULL_HANDLER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// the user logger's handlers replaced by a NullHandler (true) or the configured ones (false)
pub fn set_null_handler(null: bool) {
    NULL_HANDLER.store(null, std::sync::atomic::Ordering::Relaxed);
}

/// the user logger logs nothing
pub fn has_null_handler() -> bool {
    NULL_HANDLER.load(std::sync::atomic::Ordering::Relaxed)
}
