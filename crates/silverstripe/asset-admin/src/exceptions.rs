//! asset-admin/code/Exceptions

/// `SilverStripe\AssetAdmin\Exceptions\InvalidRemoteUrlException`: a URL that cannot be embedded (also
/// the NetworkException / RequestException of reading the embed): its code and message
#[derive(Debug, Clone, PartialEq)]
pub struct InvalidRemoteUrlException {
    pub code: i64,
    pub message: String,
}

impl InvalidRemoteUrlException {
    pub const CLASS: &'static str = "SilverStripe\\AssetAdmin\\Exceptions\\InvalidRemoteUrlException";

    pub fn new(code: i64, message: impl Into<String>) -> Self {
        InvalidRemoteUrlException { code, message: message.into() }
    }
}
