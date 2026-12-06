//! SilverStripe\i18n\Messages\MessageProvider – the backend of i18n::_t()

/// `MessageProvider`: the backend that translates and pluralises messages for `i18n::_t()`.
pub trait MessageProvider {
    /// translate($entity, $default, $injection)
    fn translate(&self, entity: &str, default: &str, injection: &[(&str, String)]) -> String;

    /// pluralise($entity, $default, $injection, $count): `default` is a `one|other` string
    fn pluralise(&self, entity: &str, default: &str, injection: &[(&str, String)], count: &str) -> String;
}
