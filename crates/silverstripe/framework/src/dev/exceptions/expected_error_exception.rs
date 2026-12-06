//! `SilverStripe\Dev\Exceptions\ExpectedErrorException` – what SapphireTest::expectError() lets the
//! test's error handler throw for an E_USER_ERROR instead of failing the test

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedErrorException";

#[derive(Debug, Clone, PartialEq, Default)]
/// `ExpectedErrorException`: an expected E_USER_ERROR
pub struct ExpectedErrorException {
    /// the exception message
    pub message: String,
    /// the exception code
    pub code: i64,
}

impl ExpectedErrorException {
    /// `__construct($message, $code)`
    pub fn new(message: &str, code: i64) -> ExpectedErrorException {
        ExpectedErrorException { message: message.to_string(), code }
    }
}

impl std::fmt::Display for ExpectedErrorException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExpectedErrorException {}
