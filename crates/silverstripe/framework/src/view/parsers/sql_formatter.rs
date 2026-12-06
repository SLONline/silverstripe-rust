//! `SilverStripe\View\Parsers\SQLFormatter` – line breaks before the main SQL keywords (debug output).

use std::sync::OnceLock;

use regex::Regex;

/// SQLFormatter::$newline_before_tokens
const NEWLINE_BEFORE_TOKENS: [&str; 13] =
    ["SELECT", "UPDATE", "INSERT", "DELETE", "FROM", "INNER JOIN", "FULL JOIN", "LEFT JOIN", "RIGHT JOIN", "WHERE", "ORDER BY", "GROUP BY", "LIMIT"];

/// `SQLFormatter`: line breaks before the main SQL keywords.
#[derive(Default)]
pub struct SQLFormatter;

impl SQLFormatter {
    /// `SQLFormatter::formatPlain()`: a newline before each main keyword.
    pub fn format_plain(&self, sql: &str) -> String {
        add_newlines(sql, false)
    }

    /// `SQLFormatter::formatHTML()`: `<br />` and a newline before each main keyword.
    pub fn format_html(&self, sql: &str) -> String {
        add_newlines(sql, true)
    }
}

/// addNewlines(): `preg_replace('/[^\n](TOKEN)/', $break . '$1', $sql)` for each token in turn (the character
/// before the token is replaced too, case-sensitive)
fn add_newlines(sql: &str, use_html_formatting: bool) -> String {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    let res = RES.get_or_init(|| NEWLINE_BEFORE_TOKENS.iter().map(|t| Regex::new(&format!(r"[^\n]({t})")).unwrap()).collect());
    let eol = "\n";
    let break_token = if use_html_formatting { format!("<br />{eol}") } else { eol.to_string() };
    let mut sql = sql.to_string();
    for re in res {
        sql = re.replace_all(&sql, format!("{break_token}${{1}}").as_str()).into_owned();
    }
    sql
}

#[cfg(test)]
mod tests {
    use super::SQLFormatter;

    /// outputs of the PHP SQLFormatter (formatPlain, formatHTML)
    #[test]
    fn php_reference() {
        for (sql, plain, html) in [
            ("SELECT \"ID\", \"Title\" FROM \"SiteTree\" WHERE \"ID\" = 1 ORDER BY \"Sort\" LIMIT 10", "SELECT \"ID\", \"Title\"\nFROM \"SiteTree\"\nWHERE \"ID\" = 1\nORDER BY \"Sort\"\nLIMIT 10", "SELECT \"ID\", \"Title\"<br />\nFROM \"SiteTree\"<br />\nWHERE \"ID\" = 1<br />\nORDER BY \"Sort\"<br />\nLIMIT 10"),
            ("SELECT * FROM a INNER JOIN b ON a.x = b.x LEFT JOIN c ON 1 WHERE x GROUP BY y", "SELECT *\nFROM a\nINNER JOIN b ON a.x = b.x\nLEFT JOIN c ON 1\nWHERE x\nGROUP BY y", "SELECT *<br />\nFROM a<br />\nINNER JOIN b ON a.x = b.x<br />\nLEFT JOIN c ON 1<br />\nWHERE x<br />\nGROUP BY y"),
            ("SELECT\nFROM x", "SELECT\nFROM x", "SELECT\nFROM x"),
            ("UPDATE t SET a=1 WHERE b=2", "UPDATE t SET a=1\nWHERE b=2", "UPDATE t SET a=1<br />\nWHERE b=2"),
            ("INSERT INTO t (a) VALUES (1)", "INSERT INTO t (a) VALUES (1)", "INSERT INTO t (a) VALUES (1)"),
            ("DELETE FROM t WHERE id IN (SELECT id FROM u)", "DELETE\nFROM t\nWHERE id IN \nSELECT id\nFROM u)", "DELETE<br />\nFROM t<br />\nWHERE id IN <br />\nSELECT id<br />\nFROM u)"),
            ("select a from b where c", "select a from b where c", "select a from b where c"),
            ("FROM start", "FROM start", "FROM start"),
            ("xSELECTFROMWHERE", "\nSELEC\nFRO\nWHERE", "<br />\nSELEC<br />\nFRO<br />\nWHERE"),
            ("SELECT a FULL JOIN b RIGHT JOIN c ORDER BY d LIMIT 1", "SELECT a\nFULL JOIN b\nRIGHT JOIN c\nORDER BY d\nLIMIT 1", "SELECT a<br />\nFULL JOIN b<br />\nRIGHT JOIN c<br />\nORDER BY d<br />\nLIMIT 1"),
            ("", "", ""),
        ] {
            assert_eq!(SQLFormatter.format_plain(sql), plain, "{sql}");
            assert_eq!(SQLFormatter.format_html(sql), html, "{sql}");
        }
    }
}
