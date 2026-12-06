//! SilverStripe\i18n\i18nEntityProvider – classes that provide their own translatable entities to the
//! text collector (`provide_i18n_entities()` of text_collection collects all implementations)

use serde_json::Value;

/// `i18nEntityProvider`: a class that provides its own translatable entities to the text collector.
pub trait I18nEntityProvider {
    /// provideI18nEntities(): entity => default string, or an array with `default`, `comment`,
    /// `module` and plural forms
    fn provide_i18n_entities(&self) -> Vec<(String, Value)>;
}
