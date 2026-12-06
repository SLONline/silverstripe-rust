//! Symfony\Component\Console\Formatter\OutputFormatter (with OutputFormatterStyle and Color): style tags
//! such as `<info>`, `<fg=green;options=bold>` or `<href=…>` become ANSI codes when decorated, or vanish

use std::sync::LazyLock;

use regex::Regex;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<(([a-z](?:[^\\<>]*))|/([a-z](?:[^\\<>]*))?)>").unwrap());

/// Symfony `OutputFormatter`: converts style tags to ANSI codes.
pub struct OutputFormatter {
    /// Whether to emit ANSI codes (otherwise style tags are stripped).
    pub decorated: bool,
}

/// OutputFormatterStyle: Color set/unset codes and an optional link
#[derive(Clone, Default)]
struct Style {
    set: Vec<String>,
    unset: Vec<String>,
    href: Option<String>,
}

impl Style {
    /// OutputFormatterStyle::apply()
    fn apply(&self, text: &str) -> String {
        let mut text = text.to_string();
        if let Some(href) = &self.href {
            if handles_href_gracefully() {
                text = format!("\x1b]8;;{href}\x1b\\{text}\x1b]8;;\x1b\\");
            }
        }
        let set = if self.set.is_empty() { String::new() } else { format!("\x1b[{}m", self.set.join(";")) };
        let unset = if self.unset.is_empty() { String::new() } else { format!("\x1b[{}m", self.unset.join(";")) };
        format!("{set}{text}{unset}")
    }
}

/// OutputFormatterStyle::$handlesHrefGracefully
fn handles_href_gracefully() -> bool {
    std::env::var("TERMINAL_EMULATOR").ok().as_deref() != Some("JetBrains-JediTerm")
        && std::env::var("KONSOLE_VERSION").ok().filter(|v| !v.is_empty() && v != "0").is_none_or(|v| v.parse::<i64>().unwrap_or(0) > 201100)
        && std::env::var_os("IDEA_INITIAL_DIRECTORY").is_none()
}

impl OutputFormatter {
    /// `new OutputFormatter($decorated)`
    pub fn new(decorated: bool) -> Self {
        OutputFormatter { decorated }
    }

    /// OutputFormatter::format() (formatAndWrap() without a width)
    pub fn format(&self, message: &str) -> String {
        let mut out = String::new();
        let mut stack: Vec<Style> = vec![];
        let mut last = 0;
        for m in TAG.captures_iter(message) {
            let whole = m.get(0).unwrap();
            let pos = whole.start();
            // (?<!\\)
            if pos > 0 && message.as_bytes()[pos - 1] == b'\\' {
                continue;
            }
            out.push_str(&self.apply_current_style(&message[last..pos], stack.last()));
            last = whole.end();
            let opening = !whole.as_str().starts_with("</");
            let tag = if opening { m.get(2).map(|x| x.as_str()) } else { m.get(3).map(|x| x.as_str()) }.unwrap_or("");
            if !opening && tag.is_empty() {
                stack.pop();
            } else {
                match Self::create_style_from_string(tag) {
                    None => out.push_str(&self.apply_current_style(whole.as_str(), stack.last())),
                    Some(style) if opening => stack.push(style),
                    Some(_) => {
                        stack.pop();
                    }
                }
            }
        }
        out.push_str(&self.apply_current_style(&message[last..], stack.last()));
        out.replace('\0', "\\")
    }

    fn apply_current_style(&self, text: &str, style: Option<&Style>) -> String {
        if text.is_empty() {
            return String::new();
        }
        let text = text.replace("\\<", "<").replace("\\>", ">");
        match style {
            Some(s) if self.decorated => s.apply(&text),
            _ => text,
        }
    }

    /// OutputFormatter::createStyleFromString(): a named style or `fg=…;bg=…;options=…;href=…`
    fn create_style_from_string(tag: &str) -> Option<Style> {
        let lower = tag.to_lowercase();
        let named = match lower.as_str() {
            "error" => Some("fg=white;bg=red"),
            "info" => Some("fg=green"),
            "comment" => Some("fg=yellow"),
            "question" => Some("fg=black;bg=cyan"),
            _ => None,
        };
        let spec = named.unwrap_or(tag);
        let re = Regex::new(r"([^=]+)=([^;]+)(;|$)").unwrap();
        let matches: Vec<_> = re.captures_iter(spec).collect();
        if matches.is_empty() {
            return None;
        }
        let (mut fg, mut bg, mut options): (Option<String>, Option<String>, Vec<(&str, &str)>) = (None, None, vec![]);
        let mut href = None;
        for m in matches {
            let key = m[1].to_lowercase();
            let val = &m[2];
            match key.as_str() {
                "fg" => fg = Some(Self::parse_color(&val.to_lowercase(), false)?),
                "bg" => bg = Some(Self::parse_color(&val.to_lowercase(), true)?),
                "href" => href = Some(val.replace("\\<", "<").replace("\\>", ">")),
                "options" => {
                    for o in val.to_lowercase().split([',', ';']).filter(|o| !o.is_empty()) {
                        let codes = match o {
                            "bold" => ("1", "22"),
                            "underscore" => ("4", "24"),
                            "blink" => ("5", "25"),
                            "reverse" => ("7", "27"),
                            "conceal" => ("8", "28"),
                            _ => return None,
                        };
                        if !options.contains(&codes) {
                            options.push(codes);
                        }
                    }
                }
                _ => return None,
            }
        }
        let mut style = Style { href, ..Default::default() };
        if let Some(f) = fg {
            style.set.push(f);
            style.unset.push("39".into());
        }
        if let Some(b) = bg {
            style.set.push(b);
            style.unset.push("49".into());
        }
        for (s, u) in options {
            style.set.push(s.into());
            style.unset.push(u.into());
        }
        Some(style)
    }

    /// Color::parseColor()
    fn parse_color(color: &str, background: bool) -> Option<String> {
        let basic = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
        let bright = ["gray", "bright-red", "bright-green", "bright-yellow", "bright-blue", "bright-magenta", "bright-cyan", "bright-white"];
        if color == "default" {
            return Some(format!("{}9", if background { 4 } else { 3 }));
        }
        if let Some(i) = basic.iter().position(|c| *c == color) {
            return Some(format!("{}{i}", if background { 4 } else { 3 }));
        }
        if let Some(i) = bright.iter().position(|c| *c == color) {
            return Some(format!("{}{i}", if background { 10 } else { 9 }));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format() {
        let plain = OutputFormatter::new(false);
        assert_eq!(plain.format("<options=bold>Creating database</>"), "Creating database");
        assert_eq!(plain.format("a <b>x</b>"), "a <b>x</b>");
        let d = OutputFormatter::new(true);
        assert_eq!(d.format("<options=bold>X</>"), "\x1b[1mX\x1b[22m");
        assert_eq!(d.format("<error>e</error>"), "\x1b[37;41me\x1b[39;49m");
    }
}
