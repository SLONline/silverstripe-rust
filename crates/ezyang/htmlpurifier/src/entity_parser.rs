//! `HTMLPurifier_EntityParser`: handles referencing and derefencing character entities

use std::rc::Rc;

use fancy_regex::Regex as FRegex;
use regex::{Captures, Regex};

use crate::encoder::Encoder;
use crate::entity_lookup::EntityLookup;
use crate::php;

const SEMI_OPTIONAL: &str = "quot|QUOT|lt|LT|gt|GT|amp|AMP|AElig|Aacute|Acirc|Agrave|Aring|Atilde|Auml|COPY|Ccedil|ETH|Eacute|Ecirc|Egrave|Euml|Iacute|Icirc|Igrave|Iuml|Ntilde|Oacute|Ocirc|Ograve|Oslash|Otilde|Ouml|REG|THORN|Uacute|Ucirc|Ugrave|Uuml|Yacute|aacute|acirc|acute|aelig|agrave|aring|atilde|auml|brvbar|ccedil|cedil|cent|copy|curren|deg|divide|eacute|ecirc|egrave|eth|euml|frac12|frac14|frac34|iacute|icirc|iexcl|igrave|iquest|iuml|laquo|macr|micro|middot|nbsp|not|ntilde|oacute|ocirc|ograve|ordf|ordm|oslash|otilde|ouml|para|plusmn|pound|raquo|reg|sect|shy|sup1|sup2|sup3|szlig|thorn|times|uacute|ucirc|ugrave|uml|uuml|yacute|yen|yuml";

/// Handles referencing and derefencing character entities
pub struct EntityParser {
    entity_lookup: std::cell::RefCell<Option<Rc<EntityLookup>>>,
    text_entities_regex: Regex,
    attr_entities_regex: FRegex,
    semi_optional_prefix_regex: Regex,
    substitute_entities_regex: Regex,
}

impl Default for EntityParser {
    fn default() -> Self {
        Self::new()
    }
}

/// the matched groups of an entity regex (PHP's `$matches`, unmatched groups as None)
struct M<'a> {
    whole: &'a str,
    g: [Option<&'a str>; 4],
}

impl EntityParser {
    /// `new HTMLPurifier_EntityParser()`
    pub fn new() -> Self {
        EntityParser {
            entity_lookup: std::cell::RefCell::new(None),
            text_entities_regex: Regex::new(&format!(
                "&(?:[#]x([a-fA-F0-9]+);?|[#]0*([0-9]+);?|([A-Za-z_:][A-Za-z0-9.\\-_:]*);|({SEMI_OPTIONAL}))"
            ))
            .unwrap(),
            attr_entities_regex: FRegex::new(&format!(
                "&(?:[#]x([a-fA-F0-9]+);?|[#]0*([0-9]+);?|([A-Za-z_:][A-Za-z0-9.\\-_:]*);|({SEMI_OPTIONAL})(?![=;A-Za-z0-9]))"
            ))
            .unwrap(),
            semi_optional_prefix_regex: Regex::new(&format!("&()()()({SEMI_OPTIONAL})")).unwrap(),
            substitute_entities_regex: Regex::new("&(?:[#]x([a-fA-F0-9]+)|[#]0*([0-9]+)|([A-Za-z_:][A-Za-z0-9.\\-_:]*));?").unwrap(),
        }
    }

    fn lookup(&self) -> Rc<EntityLookup> {
        self.entity_lookup.borrow_mut().get_or_insert_with(EntityLookup::instance).clone()
    }

    /// Substitute entities with the parsed equivalents. Use this on textual data in an HTML document
    /// (as opposed to attributes.)
    pub fn substitute_text_entities(&self, string: &str) -> String {
        self.text_entities_regex
            .replace_all(string, |c: &Captures| self.entity_callback(&caps(c)))
            .into_owned()
    }

    /// Substitute entities with the parsed equivalents. Use this on attribute contents in documents.
    pub fn substitute_attr_entities(&self, string: &str) -> String {
        let mut out = String::with_capacity(string.len());
        let mut last = 0;
        for c in self.attr_entities_regex.captures_iter(string) {
            let Ok(c) = c else { break };
            let m0 = c.get(0).unwrap();
            out.push_str(&string[last..m0.start()]);
            let m = M { whole: m0.as_str(), g: [1, 2, 3, 4].map(|i| c.get(i).map(|x| x.as_str())) };
            out.push_str(&self.entity_callback(&m));
            last = m0.end();
        }
        out.push_str(&string[last..]);
        out
    }

    /// Callback function for substituteNonSpecialEntities() that does the work.
    fn entity_callback(&self, matches: &M) -> String {
        let entity = matches.whole;
        let hex_part = matches.g[0];
        let dec_part = matches.g[1];
        let named_part = match (matches.g[2], matches.g[3]) {
            (Some(n), _) if !n.is_empty() && n != "0" => n,
            (_, Some(n)) if !n.is_empty() && n != "0" => n,
            _ => "",
        };
        if let Some(h) = hex_part.filter(|h| !h.is_empty()) {
            return Encoder::unichr_f(php::hexdec(h));
        }
        if let Some(d) = dec_part.filter(|d| !d.is_empty()) {
            return Encoder::unichr(php::to_int(d));
        }
        let lookup = self.lookup();
        if let Some(v) = lookup.table.get(named_part) {
            return v.to_string();
        }
        if matches.g[2].is_some_and(|n| !n.is_empty() && n != "0") {
            return self
                .semi_optional_prefix_regex
                .replace_all(entity, |c: &Captures| self.entity_callback(&caps(c)))
                .into_owned();
        }
        entity.to_string()
    }

    /// Substitutes non-special entities with their parsed equivalents. Since running this whenever you
    /// have parsed character is t3h 5uck, we run it before everything else.
    pub fn substitute_non_special_entities(&self, string: &str) -> String {
        self.substitute_entities_regex
            .replace_all(string, |c: &Captures| self.non_special_entity_callback(&caps(c)))
            .into_owned()
    }

    fn non_special_entity_callback(&self, m: &M) -> String {
        let entity = m.whole;
        let is_num = entity.as_bytes().get(1) == Some(&b'#');
        if is_num {
            let is_hex = entity.as_bytes().get(2) == Some(&b'x');
            let code = if is_hex { php::float_to_int(php::hexdec(m.g[0].unwrap_or(""))) } else { php::to_int(m.g[1].unwrap_or("")) };
            if special_dec2str(code).is_some() {
                return entity.to_string();
            }
            if is_hex {
                return Encoder::unichr_f(php::hexdec(m.g[0].unwrap_or("")));
            }
            return Encoder::unichr(code);
        }
        let name = m.g[2].unwrap_or("");
        if special_ent2dec(name).is_some() {
            return entity.to_string();
        }
        match self.lookup().table.get(name) {
            Some(v) => v.to_string(),
            None => entity.to_string(),
        }
    }

    /// Substitutes only special entities with their parsed equivalents.
    ///
    /// Notice: We don't have to worry about converting entities in attributes, as all the
    /// non-special characters have already been converted by substituteNonSpecialEntities().
    pub fn substitute_special_entities(&self, string: &str) -> String {
        self.substitute_entities_regex
            .replace_all(string, |c: &Captures| self.special_entity_callback(&caps(c)))
            .into_owned()
    }

    fn special_entity_callback(&self, m: &M) -> String {
        let entity = m.whole;
        let is_num = entity.as_bytes().get(1) == Some(&b'#');
        if is_num {
            let is_hex = entity.as_bytes().get(2) == Some(&b'x');
            let int = if is_hex { php::float_to_int(php::hexdec(m.g[0].unwrap_or(""))) } else { php::to_int(m.g[1].unwrap_or("")) };
            return special_dec2str(int).map(|s| s.to_string()).unwrap_or_else(|| entity.to_string());
        }
        match special_ent2dec(m.g[2].unwrap_or("")) {
            Some(d) => special_dec2str(d).unwrap().to_string(),
            None => entity.to_string(),
        }
    }
}

fn caps<'a>(c: &Captures<'a>) -> M<'a> {
    M { whole: c.get(0).unwrap().as_str(), g: [1, 2, 3, 4].map(|i| c.get(i).map(|x| x.as_str())) }
}

/// `$_special_dec2str`
fn special_dec2str(code: i64) -> Option<&'static str> {
    match code {
        34 => Some("\""),
        38 => Some("&"),
        39 => Some("'"),
        60 => Some("<"),
        62 => Some(">"),
        _ => None,
    }
}

/// `$_special_ent2dec`
fn special_ent2dec(name: &str) -> Option<i64> {
    match name {
        "quot" => Some(34),
        "amp" => Some(38),
        "lt" => Some(60),
        "gt" => Some(62),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities() {
        let p = EntityParser::new();
        assert_eq!(p.substitute_text_entities("&amp;&lt;&eacute;&#x41;&#66;&copy&bogus;&nbspx"), "&<éAB©&bogus;\u{a0}x");
        assert_eq!(p.substitute_attr_entities("&copy=1&copy;&nbspx&nbsp."), "&copy=1©&nbspx\u{a0}.");
        assert_eq!(p.substitute_non_special_entities("&amp;&eacute;&#38;&#233;"), "&amp;é&#38;é");
        assert_eq!(p.substitute_special_entities("&amp;&eacute;&#38;&#x3c;"), "&&eacute;&<");
    }
}
