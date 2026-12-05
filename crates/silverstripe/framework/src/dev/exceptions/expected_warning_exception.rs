//! `SilverStripe\Dev\Exceptions\ExpectedWarningException` – what SapphireTest::expectWarning() lets the
//! test's error handler throw for an E_USER_WARNING instead of failing the test

pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedWarningException";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpectedWarningException {
    pub message: String,
    pub code: i64,
}

impl ExpectedWarningException {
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
