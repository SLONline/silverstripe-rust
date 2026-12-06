//! `SilverStripe\View\Exception\MissingTemplateException` – no template of the candidates exists

/// `MissingTemplateException`: no template of the candidates exists (the message).
#[derive(Debug, Clone, PartialEq)]
pub struct MissingTemplateException(pub String);

impl std::fmt::Display for MissingTemplateException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MissingTemplateException {}

/// The PHP class name `SilverStripe\View\Exception\MissingTemplateException`.
pub const CLASS: &str = "SilverStripe\\View\\Exception\\MissingTemplateException";
