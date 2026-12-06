//! SilverStripe\PolyExecution\AnsiToHtmlConverter (SensioLabs AnsiToHtmlConverter with inline styles,
//! OSC 8 links and no default black background)

use std::sync::LazyLock;

use regex::Regex;

use super::ansi_to_html_theme::AnsiToHtmlTheme;
use crate::view::dbfield::raw2xml as html_special_chars_quotes;

/// `$this->colorNames`
const COLOR_NAMES: [&str; 18] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "", "", "brblack", "brred", "brgreen", "bryellow", "brblue", "brmagenta",
    "brcyan", "brwhite",
];

static CURSOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[(K|s|u|2J|2K|\d+(A|B|C|D|E|F|G|J|K|S|T)|\d+;\d+(H|f))").unwrap());
static CHARSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b(\(|\))(A|B|[0-2])").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b]8;;([^\x1b]*)\x1b\\([^\x1b]*)\x1b]8;;\x1b\\").unwrap());
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\x1b\[(.*?)m|(\x08))").unwrap());
static EMPTY_SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<span[^>]*></span>").unwrap());

/// `AnsiToHtmlConverter`: converts ANSI escape codes to HTML spans.
pub struct AnsiToHtmlConverter {
    /// Use inline `style` attributes instead of CSS classes (true by default).
    pub inline_styles: bool,
}

impl Default for AnsiToHtmlConverter {
    fn default() -> Self {
        AnsiToHtmlConverter { inline_styles: true }
    }
}

enum Token {
    Text(String),
    Color(String),
    Backspace,
}

impl AnsiToHtmlConverter {
    /// AnsiToHtmlConverter::convert()
    pub fn convert(&self, text: &str) -> String {
        // remove cursor movement sequences and character set sequences
        let text = CURSOR.replace_all(text, "");
        let text = CHARSET.replace_all(&text, "");
        let text = html_special_chars_quotes(&text);
        // convert hyperlinks to `<a>` tags (this is new to this subclass)
        let text = LINK.replace_all(&text, "<a href=\"$1\">$2</a>");
        // carriage return
        let text = strip_carriage_returns(&text);
        let mut tokens = tokenize(&text);
        // a backspace remove the previous character but only from a text token
        for i in 0..tokens.len() {
            if matches!(tokens[i], Token::Backspace) {
                for j in (0..i).rev() {
                    if let Token::Text(t) = &mut tokens[j] {
                        if !t.is_empty() {
                            // substr($t, 0, -1): one byte
                            let mut b = std::mem::take(t).into_bytes();
                            b.pop();
                            *t = String::from_utf8_lossy(&b).into_owned();
                            break;
                        }
                    }
                }
            }
        }
        let mut html = String::new();
        for t in &tokens {
            match t {
                Token::Text(s) => html.push_str(s),
                Token::Color(c) => html.push_str(&self.convert_ansi_to_color(c)),
                Token::Backspace => {}
            }
        }
        // remove empty span
        let html = format!("<span>{html}</span>");
        let html = EMPTY_SPAN.replace_all(&html, "");
        // remove unnecessary span
        unwrap_plain_spans(&html)
    }

    /// AnsiToHtmlConverter::convertAnsiToColor() of this subclass (no default colours)
    fn convert_ansi_to_color(&self, ansi: &str) -> String {
        let (mut bg, mut fg): (Option<usize>, Option<usize>) = (None, None);
        let mut style: Vec<String> = vec![];
        let mut classes: Vec<String> = vec![];
        if ansi != "0" && !ansi.is_empty() {
            let options: Vec<&str> = ansi.split(';').collect();
            for o in &options {
                let n = php_num(o);
                if (30.0..38.0).contains(&n) {
                    fg = Some(n as usize - 30);
                } else if (40.0..48.0).contains(&n) {
                    bg = Some(n as usize - 40);
                } else if n == 39.0 {
                    fg = None;
                } else if n == 49.0 {
                    bg = None;
                }
            }
            // in_array(1, $options): loose comparison
            if options.iter().any(|o| php_num(o) == 1.0) {
                style.push("font-weight: bold".into());
                classes.push("ansi_bold".into());
            }
            if options.iter().any(|o| php_num(o) == 4.0) {
                style.push("text-decoration: underline".into());
                classes.push("ansi_underline".into());
            }
            if options.iter().any(|o| php_num(o) == 7.0) {
                std::mem::swap(&mut fg, &mut bg);
            }
        }
        if let Some(bg) = bg {
            style.push(format!("background-color: {}", AnsiToHtmlTheme::color(COLOR_NAMES[bg])));
            classes.push(format!("ansi_color_bg_{}", COLOR_NAMES[bg]));
        }
        if let Some(fg) = fg {
            style.push(format!("color: {}", AnsiToHtmlTheme::color(COLOR_NAMES[fg])));
            classes.push(format!("ansi_color_fg_{}", COLOR_NAMES[fg]));
        }
        if self.inline_styles && !style.is_empty() {
            return format!("</span><span style=\"{}\">", style.join("; "));
        }
        if !self.inline_styles && !classes.is_empty() {
            return format!("</span><span class=\"{}\">", classes.join("; "));
        }
        "</span><span>".into()
    }
}

/// a numeric string compared with an int (PHP 8: numeric strings compare as numbers, others never match)
fn php_num(s: &str) -> f64 {
    s.trim_start().parse::<f64>().unwrap_or(f64::NAN)
}

/// AnsiToHtmlConverter::tokenize()
fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = vec![];
    let mut offset = 0;
    for c in TOKEN.captures_iter(text) {
        let m = c.get(0).unwrap();
        if m.start() > offset {
            tokens.push(Token::Text(text[offset..m.start()].to_string()));
        }
        if m.as_str() == "\x08" {
            tokens.push(Token::Backspace);
        } else {
            tokens.push(Token::Color(c.get(1).map(|x| x.as_str().to_string()).unwrap_or_default()));
        }
        offset = m.end();
    }
    if offset < text.len() {
        tokens.push(Token::Text(text[offset..].to_string()));
    }
    tokens
}

/// `preg_replace('#^.*\r(?!\n)#m', '', $text)`: a line up to its last lone carriage return goes
fn strip_carriage_returns(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    text.split('\n')
        .map(|line| {
            let b = line.as_bytes();
            // the last \r of the line not followed by \n (a \r at the end of a split line is followed by \n)
            let last = (0..b.len()).rev().find(|&i| b[i] == b'\r' && i + 1 < b.len());
            match last {
                Some(i) => &line[i + 1..],
                None => line,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `preg_replace('#<span>(.*?(?!</span>)[^<]*)</span>#', '$1', $html)`: the content is the shortest
/// run without a newline in its lazy part that ends in a non-empty `[^<]*` run right before `</span>`
fn unwrap_plain_spans(html: &str) -> String {
    const OPEN: &str = "<span>";
    const CLOSE: &str = "</span>";
    let mut out = String::new();
    let mut pos = 0;
    while pos < html.len() {
        let Some(rel) = html[pos..].find(OPEN) else { break };
        let start = pos + rel;
        let content = start + OPEN.len();
        let mut matched = None;
        // the lazy part `.*?` grows one char at a time and never crosses a newline
        let mut a = content;
        loop {
            // `[^<]*` from `a` up to the next `<`, which must open `</span>`; the run must not be empty
            let p = html[a..].find('<').map(|i| a + i);
            if let Some(p) = p {
                if p > a && html[p..].starts_with(CLOSE) {
                    matched = Some(p);
                    break;
                }
            }
            let Some(ch) = html[a..].chars().next() else { break };
            if ch == '\n' {
                break;
            }
            a += ch.len_utf8();
        }
        match matched {
            Some(end) => {
                out.push_str(&html[pos..start]);
                out.push_str(&html[content..end]);
                pos = end + CLOSE.len();
            }
            None => {
                out.push_str(&html[pos..content]);
                pos = content;
            }
        }
    }
    out.push_str(&html[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans() {
        assert_eq!(unwrap_plain_spans("<span>The x <a href=\"u\">h()</a></span>"), "The x <a href=\"u\">h()</a>");
        assert_eq!(unwrap_plain_spans("<span>a</span><span style=\"c\">b</span><span>c</span>"), "a<span style=\"c\">b</span>c");
    }

    #[test]
    fn convert() {
        let c = AnsiToHtmlConverter::default();
        assert_eq!(c.convert("Can be \x1b]8;;https://x.y/a.php\x1b\\hash()\x1b]8;;\x1b\\"), "Can be <a href=\"https://x.y/a.php\">hash()</a>");
        assert_eq!(
            c.convert("Don't \x1b[32mx\x1b[39m & \x1b[33my\x1b[39m \x1b[37;41me\x1b[39;49m \x1b[1mb\x1b[22m \x1b[36mc\x1b[39m\nline2"),
            "Don&#039;t <span style=\"color: green\">x</span> &amp; <span style=\"color: goldenrod\">y</span> <span style=\"background-color: darkred; color: white\">e</span> <span style=\"font-weight: bold\">b</span> <span style=\"color: royalblue\">c</span>\nline2"
        );
    }
}
