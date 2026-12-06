//! `SilverStripe\Dev\Exceptions\ExpectedWarningException` – what SapphireTest::expectWarning() lets the
//! test's error handler throw for an E_USER_WARNING instead of failing the test

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedWarningException";

#[derive(Debug, Clone, PartialEq, Default)]
/// `ExpectedWarningException`: an expected E_USER_WARNING
pub struct ExpectedWarningException {
    /// the exception message
    pub message: String,
    /// the exception code
    pub code: i64,
}

impl ExpectedWarningException {
    /// `__construct($message, $code)`
    pub fn new(message: &str, code: i64) -> ExpectedWarningException {
        ExpectedWarningException { message: message.to_string(), code }
    }
}

impl std::fmt::Display for ExpectedWarningException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExpectedWarningException {}
