//! `SilverStripe\Dev\Exceptions\ExpectedNoticeException` – what SapphireTest::expectNotice() lets the
//! test's error handler throw for an E_USER_NOTICE instead of failing the test

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedNoticeException";

#[derive(Debug, Clone, PartialEq, Default)]
/// `ExpectedNoticeException`: an expected E_USER_NOTICE
pub struct ExpectedNoticeException {
    /// the exception message
    pub message: String,
    /// the exception code
    pub code: i64,
}

impl ExpectedNoticeException {
    /// `__construct($message, $code)`
    pub fn new(message: &str, code: i64) -> ExpectedNoticeException {
        ExpectedNoticeException { message: message.to_string(), code }
    }
}

impl std::fmt::Display for ExpectedNoticeException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExpectedNoticeException {}
