//! `SilverStripe\View\PublicThemes` – the `$public` theme set: the public folder

use super::theme_list::ThemeList;

/// `PublicThemes`: the `$public` theme set (the public folder).
pub struct PublicThemes;

impl ThemeList for PublicThemes {
    /// getThemes(): `['/' . PUBLIC_DIR]`
    fn get_themes(&self) -> Vec<String> {
        vec![format!("/{}", crate::control::director::Director::public_dir())]
    }
}
