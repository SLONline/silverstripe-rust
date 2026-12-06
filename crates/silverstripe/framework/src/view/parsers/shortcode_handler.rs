//! `SilverStripe\View\Parsers\ShortcodeHandler` – a class whose static handle_shortcode() is the
//! callback of the shortcodes get_shortcodes() names

use super::shortcode_parser::{Attrs, ShortcodeParser};

/// The PHP interface name `SilverStripe\View\Parsers\ShortcodeHandler`.
pub const CLASS: &str = "SilverStripe\\View\\Parsers\\ShortcodeHandler";

/// `ShortcodeHandler` (PHP interface): a class that handles shortcodes.
pub trait ShortcodeHandler {
    /// get_shortcodes(): the shortcodes this handler handles (e.g. `['embed']`)
    fn get_shortcodes() -> Vec<&'static str>;

    /// handle_shortcode($arguments, $content, $parser, $shortcode, $extra = []): the replacement text
    /// (None = PHP null, the shortcode stays as it is)
    fn handle_shortcode(arguments: &Attrs, content: &str, parser: &ShortcodeParser, shortcode: &str, extra: &Attrs) -> Option<String>;
}
