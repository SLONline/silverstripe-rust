//! SilverStripe\PolyExecution\PolyOutput (Symfony Output with an OutputFormatter)

use super::html_output_formatter::HtmlOutputFormatter;
use crate::cli::output_formatter::OutputFormatter;
use crate::orm::db::echo;

/// `PolyOutput::FORMAT_HTML`
pub const FORMAT_HTML: &str = "Html";
/// `PolyOutput::FORMAT_ANSI`
pub const FORMAT_ANSI: &str = "Ansi";
/// `PolyOutput::LIST_UNORDERED`
pub const LIST_UNORDERED: &str = "ul";
/// `PolyOutput::LIST_ORDERED`
pub const LIST_ORDERED: &str = "ol";

/// The output format of a `PolyOutput`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// HTML output (for HTTP requests).
    Html,
    /// ANSI terminal output (for the CLI).
    Ansi,
}

/// OutputInterface::OUTPUT_NORMAL / OUTPUT_RAW / OUTPUT_PLAIN (bits of the `$options` of write())
pub const OUTPUT_NORMAL: i32 = 1;
/// `OutputInterface::OUTPUT_RAW`: write without formatting.
pub const OUTPUT_RAW: i32 = 2;
/// `OutputInterface::OUTPUT_PLAIN`: format, then strip tags.
pub const OUTPUT_PLAIN: i32 = 4;

/// OutputInterface::VERBOSITY_*
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verbosity {
    /// `VERBOSITY_SILENT`
    Silent = 8,
    /// `VERBOSITY_QUIET`
    Quiet = 16,
    /// `VERBOSITY_NORMAL`
    Normal = 32,
    /// `VERBOSITY_VERBOSE`
    Verbose = 64,
    /// `VERBOSITY_VERY_VERBOSE`
    VeryVerbose = 128,
    /// `VERBOSITY_DEBUG`
    Debug = 256,
}

impl Verbosity {
    /// the verbosity bits of an `$options` value (getVerbosityOption(): NORMAL when none)
    pub fn of_options(options: i32) -> Verbosity {
        let v = options & (16 | 32 | 64 | 128 | 256);
        [Verbosity::Quiet, Verbosity::Normal, Verbosity::Verbose, Verbosity::VeryVerbose, Verbosity::Debug]
            .into_iter()
            .find(|x| *x as i32 == v)
            .unwrap_or(Verbosity::Normal)
    }
}

struct ListInfo {
    ty: &'static str,
    offset: usize,
    /// the `$options` of startList()
    options: i32,
}

/// setWrappedOutput(): another output that gets the final text (raw)
pub type WrappedOutput = Box<dyn Fn(&str)>;

/// `SilverStripe\PolyExecution\PolyOutput`: output that renders as HTML or ANSI.
pub struct PolyOutput {
    format: Format,
    verbosity: Verbosity,
    decorated: bool,
    list_type_stack: Vec<ListInfo>,
    wrapped_output: Option<WrappedOutput>,
}

impl PolyOutput {
    /// An output of the given format with no wrapped output.
    pub fn new(format: Format, verbosity: Verbosity, decorated: bool) -> Self {
        PolyOutput { format, verbosity, decorated, list_type_stack: vec![], wrapped_output: None }
    }

    /// __construct($outputFormat, …, $wrappedOutput)
    pub fn with_wrapped_output(format: Format, verbosity: Verbosity, decorated: bool, wrapped_output: WrappedOutput) -> Self {
        let mut o = PolyOutput::new(format, verbosity, decorated);
        o.set_wrapped_output(wrapped_output);
        o
    }

    /// `getOutputFormat()`
    pub fn get_output_format(&self) -> Format {
        self.format
    }

    /// setOutputFormat(): "Html" or "Ansi"
    pub fn set_output_format(&mut self, output_format: &str) -> Result<(), String> {
        self.format = match output_format {
            FORMAT_HTML => Format::Html,
            FORMAT_ANSI => Format::Ansi,
            _ => return Err(format!("Unexpected format - got '{output_format}'.")),
        };
        Ok(())
    }

    /// setWrappedOutput()
    pub fn set_wrapped_output(&mut self, wrapped_output: WrappedOutput) {
        self.wrapped_output = Some(wrapped_output);
    }

    /// `getVerbosity()`
    pub fn get_verbosity(&self) -> Verbosity {
        self.verbosity
    }

    /// `setVerbosity()`
    pub fn set_verbosity(&mut self, verbosity: Verbosity) {
        self.verbosity = verbosity;
    }

    /// `setDecorated()`
    pub fn set_decorated(&mut self, decorated: bool) {
        self.decorated = decorated;
    }

    /// `isVerbose()`: verbosity is at least `Verbose`.
    pub fn is_verbose(&self) -> bool {
        self.verbosity >= Verbosity::Verbose
    }

    /// `isVeryVerbose()`: verbosity is at least `VeryVerbose`.
    pub fn is_very_verbose(&self) -> bool {
        self.verbosity >= Verbosity::VeryVerbose
    }

    /// `isDebug()`: verbosity is `Debug`.
    pub fn is_debug(&self) -> bool {
        self.verbosity >= Verbosity::Debug
    }

    /// `isQuiet()`: verbosity is `Quiet` or `Silent`.
    pub fn is_quiet(&self) -> bool {
        self.verbosity == Verbosity::Quiet || self.verbosity == Verbosity::Silent
    }

    /// `isDecorated()`
    pub fn is_decorated(&self) -> bool {
        self.decorated
    }

    /// Output::write() with OUTPUT_NORMAL (formatted) or OUTPUT_RAW
    fn write_opt(&self, messages: &[&str], newline: bool, raw: bool) {
        self.write_options(messages, newline, if raw { OUTPUT_RAW } else { OUTPUT_NORMAL });
    }

    /// Output::write($messages, $newline, $options): the output type and verbosity bits of $options
    pub fn write_options(&self, messages: &[&str], newline: bool, options: i32) {
        let ty = match options & (OUTPUT_NORMAL | OUTPUT_RAW | OUTPUT_PLAIN) {
            0 => OUTPUT_NORMAL,
            t => t,
        };
        if Verbosity::of_options(options) > self.verbosity {
            return;
        }
        for m in messages {
            let m = match ty {
                OUTPUT_NORMAL => self.format_message(m),
                OUTPUT_RAW => m.to_string(),
                OUTPUT_PLAIN => crate::view::dbfield::strip_tags(&self.format_message(m)),
                _ => m.to_string(),
            };
            self.do_write(&m, newline);
        }
    }

    /// `write($messages, $newline)`: formatted output (`OUTPUT_NORMAL`).
    pub fn write(&self, messages: &[&str], newline: bool) {
        self.write_opt(messages, newline, false);
    }

    /// write($messages, $newline, PolyOutput::OUTPUT_RAW)
    pub fn write_raw(&self, messages: &[&str], newline: bool) {
        self.write_opt(messages, newline, true);
    }

    /// `writeln($messages)`
    pub fn writeln(&self, messages: &[&str]) {
        self.write(messages, true);
    }

    /// `writeForHtml()`: writes the messages raw, only when the format is HTML.
    pub fn write_for_html(&self, messages: &[&str], newline: bool) {
        if self.format == Format::Html {
            self.write_opt(messages, newline, true);
        }
    }

    /// `writeForAnsi()`: writes the messages formatted, only when the format is ANSI.
    pub fn write_for_ansi(&self, messages: &[&str], newline: bool) {
        if self.format == Format::Ansi {
            self.write(messages, newline);
        }
    }

    /// `startList($listType)`: opens a list (`LIST_UNORDERED` or `LIST_ORDERED`).
    pub fn start_list(&mut self, list_type: &'static str) {
        self.start_list_options(list_type, OUTPUT_NORMAL);
    }

    /// startList($listType, $options)
    pub fn start_list_options(&mut self, list_type: &'static str, options: i32) {
        self.list_type_stack.push(ListInfo { ty: list_type, offset: 1, options });
        if self.format == Format::Html {
            self.write_options(&[&format!("<{list_type}>")], false, force_raw_output(options));
        }
    }

    /// `stopList()`: closes the innermost list; panics when no list is open.
    pub fn stop_list(&mut self) {
        let info = self.list_type_stack.pop().expect("No list to close.");
        if self.format == Format::Html {
            self.write_options(&[&format!("</{}>", info.ty)], false, force_raw_output(info.options));
        }
    }

    /// `writeListItem($items)`: writes items of the current list with the list's options.
    pub fn write_list_item(&mut self, items: &[&str]) {
        self.write_list_item_options(items, None);
    }

    /// writeListItem($items, $options): the list's options when null
    pub fn write_list_item_options(&mut self, items: &[&str], options: Option<i32>) {
        assert!(!self.list_type_stack.is_empty(), "No lists started. Call startList() first.");
        let options = options.unwrap_or(self.list_type_stack.last().unwrap().options);
        match self.format {
            Format::Html => {
                for item in items {
                    self.write_options(&["<li>"], false, force_raw_output(options));
                    self.write_options(&[item], false, options);
                    self.write_options(&["</li>"], false, force_raw_output(options));
                }
            }
            Format::Ansi => {
                let depth = self.list_type_stack.len();
                let info = self.list_type_stack.last().unwrap();
                let (ty, offset) = (info.ty, info.offset);
                for (i, item) in items.iter().enumerate() {
                    let bullet = match ty {
                        LIST_UNORDERED => "*".to_string(),
                        LIST_ORDERED => format!("{}.", i + offset),
                        _ => panic!("Unexpected list type - got '{ty}'."),
                    };
                    let indent = " ".repeat(depth);
                    self.write_options(&[&format!("{indent}{bullet} {item}")], true, options);
                }
                if ty == LIST_ORDERED {
                    self.list_type_stack.last_mut().unwrap().offset = offset + items.len();
                }
            }
        }
    }

    fn do_write(&self, message: &str, newline: bool) {
        let out = match (self.format, newline) {
            (Format::Html, true) => format!("{message}<br>\n"),
            (_, true) => format!("{message}\n"),
            _ => message.to_string(),
        };
        match &self.wrapped_output {
            Some(w) => w(&out),
            None => echo(&out),
        }
    }

    /// The formatter's format(): OutputFormatter, wrapped in an HtmlOutputFormatter for HTML (setFormatter())
    pub fn format_message(&self, message: &str) -> String {
        let formatter = OutputFormatter::new(self.decorated);
        match self.format {
            Format::Ansi => formatter.format(message),
            Format::Html => HtmlOutputFormatter::new(formatter).format(message),
        }
    }
}

/// forceRawOutput(): the verbosity of $options, raw
fn force_raw_output(options: i32) -> i32 {
    Verbosity::of_options(options) as i32 | OUTPUT_RAW
}

/// Symfony Terminal::getWidth(): COLUMNS, else `stty -a`, else 80
pub fn terminal_width() -> usize {
    if let Some(w) = std::env::var("COLUMNS").ok().and_then(|c| c.trim().parse().ok()) {
        return w;
    }
    let out = std::process::Command::new("sh")
        .args(["-c", "stty -a | grep columns"])
        .stderr(std::process::Stdio::null())
        .output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout);
        let re = regex::Regex::new(r"(?i)rows.(\d+);.columns.(\d+);|(\d+)\s+rows;\s*(\d+)\s+columns").unwrap();
        if let Some(c) = re.captures(&s) {
            if let Some(w) = c.get(2).or(c.get(4)).and_then(|m| m.as_str().parse().ok()) {
                return w;
            }
        }
    }
    80
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn format_strips_styles() {
        let o = PolyOutput::new(Format::Ansi, Verbosity::Normal, false);
        assert_eq!(o.format_message("<options=bold>Creating database</>"), "Creating database");
        assert_eq!(o.format_message("a <b>x</b>"), "a <b>x</b>");
        let d = PolyOutput::new(Format::Ansi, Verbosity::Normal, true);
        assert_eq!(d.format_message("<options=bold>X</>"), "\x1b[1mX\x1b[22m");
    }

    #[test]
    fn options_like_symfony() {
        let o = PolyOutput::new(Format::Ansi, Verbosity::Normal, false);
        let (_, out) = crate::orm::db::capture(|| {
            o.write_options(&["<info>a</info>"], true, OUTPUT_NORMAL);
            o.write_options(&["<info>b</info>"], true, OUTPUT_RAW);
            o.write_options(&["<info>c</info> <b>d</b>"], true, OUTPUT_PLAIN);
            o.write_options(&["hidden"], true, Verbosity::Verbose as i32);
        });
        assert_eq!(out, "a\n<info>b</info>\nc d\n");
        let mut h = PolyOutput::new(Format::Html, Verbosity::Normal, false);
        assert_eq!(h.set_output_format("Text"), Err("Unexpected format - got 'Text'.".into()));
        let (_, out) = crate::orm::db::capture(|| {
            h.start_list_options(LIST_ORDERED, Verbosity::Verbose as i32);
            h.write_list_item(&["x"]);
            h.stop_list();
            h.start_list(LIST_UNORDERED);
            h.write_list_item(&["y"]);
            h.stop_list();
        });
        assert_eq!(out, "<ul><li>y</li></ul>");
        let buf = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let b2 = buf.clone();
        let w = PolyOutput::with_wrapped_output(Format::Ansi, Verbosity::Normal, false, Box::new(move |s| b2.borrow_mut().push_str(s)));
        w.writeln(&["z"]);
        assert_eq!(*buf.borrow(), "z\n");
    }
}
