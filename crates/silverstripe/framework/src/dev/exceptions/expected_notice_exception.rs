//! `SilverStripe\Dev\Exceptions\ExpectedNoticeException` – what SapphireTest::expectNotice() lets the
//! test's error handler throw for an E_USER_NOTICE instead of failing the test

pub const CLASS: &str = "SilverStripe\\Dev\\Exceptions\\ExpectedNoticeException";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpectedNoticeException {
    pub message: String,
    pub code: i64,
}

impl ExpectedNoticeException {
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
