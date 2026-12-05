//! `SilverStripe\Dev\Exceptions\ExpectedErrorException` – what SapphireTest::expectError() lets the
//! test's error handler throw for an E_USER_ERROR instead of failing the test

pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedErrorException";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpectedErrorException {
    pub message: String,
    pub code: i64,
}

impl ExpectedErrorException {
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
