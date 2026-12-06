//! SilverStripe\PolyExecution\AnsiToHtmlTheme – the SensioLabs Theme with readable cyan and yellow

/// Theme::asArray() with AnsiToHtmlTheme's overrides (cyan → royalblue, yellow → goldenrod)
pub struct AnsiToHtmlTheme;

impl AnsiToHtmlTheme {
    /// AnsiToHtmlTheme::asArray(): colour name => CSS colour
    pub fn as_array() -> &'static [(&'static str, &'static str)] {
        &[
            ("black", "black"),
            ("red", "darkred"),
            ("green", "green"),
            ("yellow", "goldenrod"),
            ("blue", "blue"),
            ("magenta", "darkmagenta"),
            ("cyan", "royalblue"),
            ("white", "white"),
            ("brblack", "black"),
            ("brred", "red"),
            ("brgreen", "lightgreen"),
            ("bryellow", "lightyellow"),
            ("brblue", "lightblue"),
            ("brmagenta", "magenta"),
            ("brcyan", "lightcyan"),
            ("brwhite", "white"),
        ]
    }

    /// The CSS colour for an ANSI colour name (e.g. `brgreen` => `lightgreen`); empty if unknown.
    pub fn color(name: &str) -> &'static str {
        Self::as_array().iter().find(|(n, _)| *n == name).map(|(_, c)| *c).unwrap_or("")
    }
}
