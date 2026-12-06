//! `SilverStripe\View\ThemeList` (interface) – a set of themes (`$public`, `$default`)

/// `ThemeList` (PHP interface): a named set of theme paths.
pub trait ThemeList {
    /// getThemes(): the theme paths of the set
    fn get_themes(&self) -> Vec<String>;
}
