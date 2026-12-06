//! SilverStripe\PolyExecution\HtmlOutputFormatter – formats like the wrapped ANSI OutputFormatter, then
//! converts the ANSI codes to HTML when decorated

use super::ansi_to_html_converter::AnsiToHtmlConverter;
use crate::cli::output_formatter::OutputFormatter;

/// `HtmlOutputFormatter`: formats like the ANSI `OutputFormatter`, then converts to HTML.
pub struct HtmlOutputFormatter {
    ansi_formatter: OutputFormatter,
    ansi_converter: AnsiToHtmlConverter,
}

impl HtmlOutputFormatter {
    /// `__construct($formatter)`: wraps an ANSI formatter.
    pub fn new(formatter: OutputFormatter) -> Self {
        HtmlOutputFormatter { ansi_formatter: formatter, ansi_converter: AnsiToHtmlConverter::default() }
    }

    /// HtmlOutputFormatter::create(): the Injector's OutputFormatterInterface is decorated (_config/cli.yml)
    pub fn create() -> Self {
        Self::new(OutputFormatter::new(true))
    }

    /// `isDecorated()`: whether the wrapped formatter is decorated.
    pub fn is_decorated(&self) -> bool {
        self.ansi_formatter.decorated
    }

    /// HtmlOutputFormatter::format()
    pub fn format(&self, message: &str) -> String {
        let formatted = self.ansi_formatter.format(message);
        if self.is_decorated() {
            return self.ansi_converter.convert(&formatted);
        }
        formatted
    }
}
