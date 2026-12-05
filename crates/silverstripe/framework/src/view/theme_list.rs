//! `SilverStripe\View\ThemeList` (interface) – a set of themes (`$public`, `$default`)

pub trait ThemeList {
    /// getThemes(): the theme paths of the set
    fn get_themes(&self) -> Vec<String>;
}
