//! `SilverStripe\PolyExecution\PolyOutputLogHandler` – a Monolog handler that writes the formatted
//! log records to a PolyOutput, unformatted (OUTPUT_RAW)

use super::poly_output::PolyOutput;
use crate::logging::Level;

/// PHP class name `SilverStripe\PolyExecution\PolyOutputLogHandler`.
pub const CLASS: &str = "SilverStripe\\PolyExecution\\PolyOutputLogHandler";

/// The parts of a Monolog LogRecord the handler reads
#[derive(Clone, Debug, PartialEq)]
pub struct LogRecord {
    /// The record's log level.
    pub level: Level,
    /// `$record->formatted` (the formatter's output)
    pub formatted: String,
}

/// `PolyOutputLogHandler`: a Monolog handler writing log records to a `PolyOutput`.
pub struct PolyOutputLogHandler<'a> {
    output: &'a PolyOutput,
    /// AbstractHandler::$level (Level::Debug)
    pub level: Level,
    /// AbstractHandler::$bubble (true)
    pub bubble: bool,
}

impl<'a> PolyOutputLogHandler<'a> {
    /// __construct(PolyOutput $output, $level = Level::Debug, bool $bubble = true)
    pub fn new(output: &'a PolyOutput, level: Level, bubble: bool) -> PolyOutputLogHandler<'a> {
        PolyOutputLogHandler { output, level, bubble }
    }

    /// AbstractHandler::isHandling()
    pub fn is_handling(&self, level: Level) -> bool {
        level >= self.level
    }

    /// AbstractProcessingHandler::handle(): write() the record when handled; true stops the bubbling
    pub fn handle(&self, record: &LogRecord) -> bool {
        if !self.is_handling(record.level) {
            return false;
        }
        self.write(record);
        !self.bubble
    }

    /// write(): the formatted record without trailing newlines, as one raw line
    fn write(&self, record: &LogRecord) {
        let message = record.formatted.trim_end_matches('\n');
        self.output.write_raw(&[message], true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poly_execution::poly_output::{Format, Verbosity};

    #[test]
    fn writes_raw_lines() {
        let o = PolyOutput::new(Format::Html, Verbosity::Normal, false);
        let h = PolyOutputLogHandler::new(&o, Level::Info, true);
        let (stop, out) = crate::orm::db::capture(|| {
            h.handle(&LogRecord { level: Level::Debug, formatted: "skipped\n".into() });
            h.handle(&LogRecord { level: Level::Error, formatted: "<b>x</b>\n\n".into() })
        });
        assert!(!stop);
        assert_eq!(out, "<b>x</b><br>\n");
    }
}
