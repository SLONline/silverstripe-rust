//! SilverStripe\i18n\TextCollection\Parser – the SSTemplateParser subclass that only keeps
//! `<%t Entity 'Default' is 'Comment' name=$Arg %>` blocks. The template grammar matters here only
//! where it decides what a Translate block is: comments (`<%-- … --%>`) and escaped characters (`\x`)
//! hide what is inside them, everything else is scanned for `<%t`.

use serde_json::{Map, Value};

use super::i18n_text_collector::parse_plurals;

/// `SilverStripe\i18n\TextCollection\Parser`: extracts `<%t %>` translatables from a template.
pub struct Parser {
    string: Vec<u8>,
    pos: usize,
    warn_if_empty: bool,
    entities: Map<String, Value>,
}

impl Parser {
    /// Creates a parser over `template`; `warn_if_empty` warns on blocks without a default.
    pub fn new(template: &str, warn_if_empty: bool) -> Self {
        Parser { string: template.as_bytes().to_vec(), pos: 0, warn_if_empty, entities: Map::new() }
    }

    /// Parser::getTranslatables()
    pub fn get_translatables(template: &str, warn_if_empty: bool) -> Map<String, Value> {
        let mut parser = Parser::new(template, warn_if_empty);
        if template.as_bytes().starts_with(&[0xef, 0xbb, 0xbf]) {
            parser.pos = 3;
        }
        parser.match_top_template();
        parser.entities
    }

    /// The entities collected so far (entity => default or plural forms).
    pub fn get_entities(&self) -> &Map<String, Value> {
        &self.entities
    }

    fn starts(&self, at: usize, s: &str) -> bool {
        self.string[at..].starts_with(s.as_bytes())
    }

    fn match_top_template(&mut self) {
        while self.pos < self.string.len() {
            if self.starts(self.pos, "<%--") {
                // EmptyComment | CommentWithContent
                if self.starts(self.pos, "<%----%>") {
                    self.pos += 8;
                    continue;
                }
                if let Some(end) = find(&self.string[self.pos + 4..], b"--%>") {
                    if end > 0 {
                        self.pos += 4 + end + 4;
                        continue;
                    }
                }
            }
            if self.starts(self.pos, "<%t") {
                if let Some(end) = self.match_translate(self.pos) {
                    self.pos = end;
                    continue;
                }
            }
            if self.string[self.pos] == b'\\' && self.pos + 1 < self.string.len() {
                self.pos += 2;
                continue;
            }
            self.pos += 1;
        }
    }

    fn skip_ws(&self, mut i: usize) -> usize {
        while i < self.string.len() && matches!(self.string[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        i
    }

    /// QuotedString: q:/['"]/ String:/ (\\\\ | \\. | [^$q\\])* / '$q' → (end, raw text)
    fn quoted_string(&self, i: usize) -> Option<(usize, String)> {
        let q = *self.string.get(i)?;
        if q != b'\'' && q != b'"' {
            return None;
        }
        let mut j = i + 1;
        while j < self.string.len() {
            let c = self.string[j];
            if c == b'\\' && j + 1 < self.string.len() {
                j += 2;
                continue;
            }
            if c == q {
                return Some((j + 1, String::from_utf8_lossy(&self.string[i + 1..j]).to_string()));
            }
            j += 1;
        }
        None
    }

    fn word(&self, i: usize) -> Option<usize> {
        let s = &self.string;
        if i < s.len() && (s[i].is_ascii_alphabetic() || s[i] == b'_') {
            let mut j = i + 1;
            while j < s.len() && (s[j].is_ascii_alphanumeric() || s[j] == b'_') {
                j += 1;
            }
            return Some(j);
        }
        None
    }

    /// An Argument of an injection variable: a quoted string or a bare / $-marked lookup with calls
    fn argument(&self, i: usize) -> Option<usize> {
        if let Some((end, _)) = self.quoted_string(i) {
            return Some(end);
        }
        let s = &self.string;
        let mut j = i;
        if j < s.len() && s[j] == b'$' {
            j += 1;
        }
        let start = j;
        let mut depth = 0;
        while j < s.len() {
            let c = s[j];
            if depth == 0 && (matches!(c, b' ' | b'\t' | b'\n' | b'\r') || self.starts(j, "%>")) {
                break;
            }
            match c {
                b'(' => depth += 1,
                b')' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1
                }
                b'\'' | b'"' => {
                    j = self.quoted_string(j)?.0;
                    continue;
                }
                _ => {}
            }
            j += 1;
        }
        (j > start).then_some(j)
    }

    /// Translate: "<%t" < Entity < (Default:QuotedString)? < (!("is" "=") < "is" < Context:QuotedString)? <
    ///     (InjectionVariables)? > "%>"
    fn match_translate(&mut self, at: usize) -> Option<usize> {
        let s = self.string.clone();
        let mut i = self.skip_ws(at + 3);
        // Entity: / [A-Za-z_\\] [\w\.\\]* /
        let es = i;
        if !(i < s.len() && (s[i].is_ascii_alphabetic() || s[i] == b'_' || s[i] == b'\\')) {
            return None;
        }
        i += 1;
        while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_' || s[i] == b'.' || s[i] == b'\\') {
            i += 1;
        }
        let entity_text = String::from_utf8_lossy(&s[es..i]).to_string();
        let mut entity = Map::new();
        i = self.skip_ws(i);
        if let Some((end, text)) = self.quoted_string(i) {
            entity.insert("default".into(), Value::String(text));
            i = end;
        }
        let save = i;
        i = self.skip_ws(i);
        let mut matched_context = false;
        if !self.starts(i, "is=") && self.starts(i, "is") {
            let j = self.skip_ws(i + 2);
            if let Some((end, text)) = self.quoted_string(j) {
                entity.insert("comment".into(), Value::String(text));
                i = end;
                matched_context = true;
            }
        }
        if !matched_context {
            i = save;
        }
        // InjectionVariables: (< InjectionName:Word "=" Argument)+
        loop {
            let j = self.skip_ws(i);
            let Some(we) = self.word(j) else { break };
            if s.get(we) != Some(&b'=') {
                break;
            }
            let Some(ae) = self.argument(we + 1) else { break };
            i = ae;
        }
        i = self.skip_ws(i);
        if !self.starts(i, "%>") {
            return None;
        }
        // Translate_Entity: collapse escaped slashes
        let key = entity_text.replace("\\\\", "\\");
        self.finalise(key, entity);
        Some(i + 2)
    }

    /// Translate__finalise()
    fn finalise(&mut self, key: String, mut entity: Map<String, Value>) {
        let default = entity.get("default").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if default.is_empty() || default == "0" {
            let _ = self.warn_if_empty;
            return;
        }
        let plurals = parse_plurals(&default);
        if !plurals.is_empty() {
            entity.shift_remove("default");
            for (k, v) in plurals {
                entity.insert(k, v);
            }
        }
        if entity.len() == 1 {
            if let Some(Value::String(d)) = entity.get("default") {
                if !d.is_empty() && d != "0" {
                    let d = d.clone();
                    self.entities.insert(key, Value::String(d));
                    return;
                }
            }
        }
        self.entities.insert(key, Value::Object(entity));
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translatables() {
        let e = Parser::get_translatables("<p><%t Foo.BAR 'Hello' %> <%-- <%t X.Y 'no' %> --%> <%t A.B \"{count} item|{count} items\" is \"ctx\" count=$Count %></p>", true);
        assert_eq!(e["Foo.BAR"], "Hello");
        assert!(!e.contains_key("X.Y"));
        assert_eq!(e["A.B"]["comment"], "ctx");
        assert_eq!(e["A.B"]["one"], "{count} item");
    }
}
