//! `Embed\EmbedCode` – the HTML code of the embed and its size

#[derive(Clone, Debug, PartialEq)]
pub struct EmbedCode {
    pub html: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    /// height / width * 100, rounded to 3 decimals
    pub ratio: Option<f64>,
}

impl EmbedCode {
    pub fn new(html: String, width: Option<i64>, height: Option<i64>) -> EmbedCode {
        let ratio = match (width, height) {
            (Some(w), Some(h)) if w != 0 && h != 0 => Some(((h as f64 / w as f64) * 100.0 * 1000.0).round() / 1000.0),
            _ => None,
        };
        EmbedCode { html, width, height, ratio }
    }
}

impl std::fmt::Display for EmbedCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.html)
    }
}
