//! `SilverStripe\AssetAdmin\Exceptions` (asset-admin/code/Exceptions)

/// `SilverStripe\AssetAdmin\Exceptions\InvalidRemoteUrlException`: a URL that cannot be embedded (also
/// the NetworkException / RequestException of reading the embed): its code and message
#[derive(Debug, Clone, PartialEq)]
pub struct InvalidRemoteUrlException {
    /// The exception code.
    pub code: i64,
    /// The exception message.
    pub message: String,
}

impl InvalidRemoteUrlException {
    /// The PHP class name of the exception.
    pub const CLASS: &'static str = "SilverStripe\\AssetAdmin\\Exceptions\\InvalidRemoteUrlException";

    /// An exception with its code and message.
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        InvalidRemoteUrlException { code, message: message.into() }
    }
}
