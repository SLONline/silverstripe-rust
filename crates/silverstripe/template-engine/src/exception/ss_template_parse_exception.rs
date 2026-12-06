//! `SilverStripe\TemplateEngine\Exception\SSTemplateParseException`

use std::fmt;

/// A template that cannot be parsed.
#[derive(Debug, Clone)]
pub struct SSTemplateParseException {
    /// The message: `Parse error in template on line <n>. Error was: <message>`.
    pub message: String,
}

impl SSTemplateParseException {
    /// `__construct($message, $parser)` – the line is counted in the source before `pos`
    pub fn new(message: &str, string: &str, pos: usize) -> Self {
        let prior = &string.as_bytes()[..pos.min(string.len())];
        let mut line = 1;
        let mut i = 0;
        while i < prior.len() {
            match prior[i] {
                b'\r' => {
                    line += 1;
                    if prior.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                }
                b'\n' => line += 1,
                _ => {}
            }
            i += 1;
        }
        SSTemplateParseException { message: format!("Parse error in template on line {line}. Error was: {message}") }
    }
}

impl fmt::Display for SSTemplateParseException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SSTemplateParseException {}
