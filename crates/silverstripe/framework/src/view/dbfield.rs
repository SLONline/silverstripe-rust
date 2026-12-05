//! DBField methods callable from templates – DBField, DBString, DBText, DBVarchar, DBHTMLText,
//! DBInt, DBDate and DBDatetime (framework/src/ORM/FieldType) – plus the PHP string helpers
//! they rely on (htmlspecialchars, nl2br, strip_tags, html_entity_decode, urlencode, …).

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

use super::i18n::{locale_data, DateStyle, LocaleData};
use super::render::Renderer;
use super::value::Value;

// ---------------------------------------------------------------------------------------------
// PHP string helpers

/// `Convert::raw2xml()` – htmlspecialchars(ENT_QUOTES, 'UTF-8')
pub fn raw2xml(s: &str) -> String {
    if !s.contains(['&', '<', '>', '"', '\'']) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            _ => out.push(c),
        }
    }
    out
}

/// `Convert::raw2js()`
pub fn raw2js(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\'' => out.push_str("\\'"),
            '<' => out.push_str("\\x3c"),
            '>' => out.push_str("\\x3e"),
            '&' => out.push_str("\\x26"),
            _ => out.push(c),
        }
    }
    out
}

/// nl2br() – `<br />` inserted before every \r\n, \n\r, \n and \r
pub fn nl2br(s: &str) -> String {
    if !s.contains(['\n', '\r']) {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        if b[i] == b'\n' || b[i] == b'\r' {
            out.push_str(&s[start..i]);
            out.push_str("<br />");
            let pair = i + 1 < b.len() && (b[i + 1] == b'\n' || b[i + 1] == b'\r') && b[i + 1] != b[i];
            let end = if pair { i + 2 } else { i + 1 };
            out.push_str(&s[i..end]);
            i = end;
            start = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[start..]);
    out
}

/// PHP trim() default characters
pub fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// json_encode() of a string with default flags
pub fn json_encode(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// urlencode() (`raw == false`) / rawurlencode() (`raw == true`)
pub fn urlencode(s: &str, raw: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b'~' if raw => out.push('~'),
            b' ' if !raw => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// html_entity_decode($s, ENT_QUOTES, 'UTF-8') with the HTML 4.01 entity table
pub fn html_entity_decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let decoded = rest[1..].find(';').filter(|&e| e > 0 && e <= 32).and_then(|e| {
            let name = &rest[1..=e];
            let ch = if let Some(num) = name.strip_prefix('#') {
                let n = if let Some(h) = num.strip_prefix(['x', 'X']) {
                    u32::from_str_radix(h, 16).ok()
                } else if num.bytes().all(|b| b.is_ascii_digit()) {
                    num.parse::<u32>().ok()
                } else {
                    None
                };
                n.filter(|&n| n != 0 && !(0xD800..=0xDFFF).contains(&n) && !(0x80..=0x9f).contains(&n))
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
            } else {
                super::entities401::ENTITIES
                    .binary_search_by(|(k, _)| k.cmp(&name))
                    .ok()
                    .map(|i| super::entities401::ENTITIES[i].1.to_string())
            };
            ch.map(|c| (c, e + 2))
        });
        match decoded {
            Some((c, len)) => {
                out.push_str(&c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// strip_tags() without allowed tags (PHP's php_strip_tags state machine, simplified:
/// tags, comments and `<?…?>` are removed, quotes inside tags are honoured).
pub fn strip_tags(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'<' {
            let next = b.get(i + 1).copied();
            // "<" followed by whitespace is not a tag
            if next.is_none_or(|n| n.is_ascii_whitespace()) {
                out.push(c);
                i += 1;
                continue;
            }
            if b[i..].starts_with(b"<!--") {
                match find(b, i + 4, b"-->") {
                    Some(e) => i = e + 3,
                    None => i = b.len(),
                }
                continue;
            }
            // inside a tag: skip to the matching '>' honouring quotes and nested '<'
            let mut depth = 0;
            let mut quote: Option<u8> = None;
            i += 1;
            while i < b.len() {
                let d = b[i];
                match quote {
                    Some(q) => {
                        if d == q {
                            quote = None;
                        }
                    }
                    None => match d {
                        b'"' | b'\'' => quote = Some(d),
                        b'<' => depth += 1,
                        b'>' => {
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    },
                }
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

fn find(b: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    b.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

fn re(pat: &'static str, cell: &'static std::sync::OnceLock<regex::Regex>) -> &'static regex::Regex {
    cell.get_or_init(|| regex::Regex::new(pat).unwrap())
}

macro_rules! regex {
    ($pat:expr) => {{
        static CELL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        re($pat, &CELL)
    }};
}

/// DBHTMLText::Plain()
pub fn html_plain(html: &str) -> String {
    let t = regex!(r"(?i)<br(\s*)?/?>").replace_all(html, "\n");
    let t = regex!(r"(?i)</p>").replace_all(&t, "\n\n");
    let t = strip_tags(&t);
    let t = regex!(r"(?:\r\n|[\n\x0b\x0c\r\x{85}\x{2028}\x{2029}]){2,}").replace_all(&t, "\n\n");
    php_trim(&html_entity_decode(&t)).to_string()
}

fn split_ws(s: &str) -> Vec<&str> {
    regex!(r"\s+").split(s).collect()
}

// ---------------------------------------------------------------------------------------------
// String fields

/// Which DBField class a string value is cast to.
#[derive(Clone, Copy, PartialEq)]
pub enum StrKind {
    /// DBText (plain PHP strings are cast to Text)
    Text,
    /// DBVarchar
    Varchar,
    /// DBHTMLText / HTMLFragment
    Html,
    /// DBString without DBText/DBVarchar extras (DBEnum)
    String,
    /// DBHTMLVarchar – DBVarchar methods, HTML output and its own Plain()
    HtmlVarchar,
}

impl StrKind {
    fn is_html(self) -> bool {
        matches!(self, StrKind::Html | StrKind::HtmlVarchar)
    }
}

fn ellipsis(r: &Renderer) -> String {
    r.engine.translate("SilverStripe\\ORM\\FieldType\\DBString.ELLIPSIS", "…")
}

fn arg_int(args: &[Value], i: usize, d: i64, r: &Renderer) -> i64 {
    match args.get(i) {
        Some(Value::Int(n)) => *n,
        Some(Value::Bool(b)) => *b as i64,
        Some(Value::Null) | None => d,
        Some(v) => {
            let s = v.raw(r);
            let t = s.trim();
            let digits: String = t
                .char_indices()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
                .map(|(_, c)| c)
                .collect();
            digits.parse().unwrap_or(0)
        }
    }
}

/// string|false argument: missing or `false` → None
fn arg_add(args: &[Value], i: usize, r: &Renderer) -> Option<String> {
    match args.get(i) {
        None | Some(Value::Bool(false)) => None,
        Some(v) => Some(v.raw(r)),
    }
}

fn arg_bool(args: &[Value], i: usize, d: bool) -> bool {
    match args.get(i) {
        None => d,
        Some(v) => v.truthy(),
    }
}

fn mb_substr(s: &str, start: usize, len: usize) -> String {
    s.chars().skip(start).take(len).collect()
}

/// Methods of DBString / DBText / DBVarchar / DBHTMLText on `raw` (the RAW() value).
pub fn string_method(kind: StrKind, raw: &str, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let plain = || match kind {
        StrKind::Text | StrKind::Varchar | StrKind::String => php_trim(raw).to_string(),
        StrKind::Html => html_plain(raw),
        // DBHTMLVarchar::Plain() – trim(Convert::xml2raw(strip_tags($raw)))
        StrKind::HtmlVarchar => php_trim(&html_entity_decode(&strip_tags(raw))).to_string(),
    };
    let text = |s: String| Some(Value::text(s));
    let is_text = matches!(kind, StrKind::Text | StrKind::Html);
    let is_varchar = matches!(kind, StrKind::Varchar | StrKind::HtmlVarchar);
    match name {
        "plain" => text(plain()),
        "lowercase" => {
            let s = raw.to_lowercase();
            Some(if kind.is_html() { Value::html(s) } else { Value::text(s) })
        }
        "uppercase" => {
            let s = raw.to_uppercase();
            Some(if kind.is_html() { Value::html(s) } else { Value::text(s) })
        }
        "limitcharacters" => {
            let limit = arg_int(args, 0, 20, r).max(0) as usize;
            let v = plain();
            if v.chars().count() <= limit {
                return text(v);
            }
            let add = arg_add(args, 1, r).unwrap_or_else(|| ellipsis(r));
            text(mb_substr(&v, 0, limit) + &add)
        }
        "limitcharacterstoclosestword" => {
            let limit = arg_int(args, 0, 20, r).max(0) as usize;
            let v = plain();
            if v.chars().count() <= limit {
                return text(v);
            }
            let v = mb_substr(&v, 0, limit);
            // mb_substr($v, 0, mb_strrpos($v, ' ')) – no space: length false → ''
            let cut = match v.rfind(' ') {
                Some(p) => &v[..p],
                None => "",
            };
            // preg_replace('/[^\w_]+$/', '') without /u: strips trailing non-ASCII-word bytes
            let bytes = cut.as_bytes();
            let mut end = bytes.len();
            while end > 0 && !(bytes[end - 1].is_ascii_alphanumeric() || bytes[end - 1] == b'_') {
                end -= 1;
            }
            let add = arg_add(args, 1, r).unwrap_or_else(|| ellipsis(r));
            text(String::from_utf8_lossy(&bytes[..end]).into_owned() + &add)
        }
        "limitwordcount" => {
            let n = arg_int(args, 0, 26, r).max(0) as usize;
            let v = plain();
            let words: Vec<&str> = v.split(' ').collect();
            if words.len() <= n {
                return text(v);
            }
            let add = arg_add(args, 1, r).unwrap_or_else(|| ellipsis(r));
            text(words[..n].join(" ") + &add)
        }
        "summary" if is_text => {
            let max = arg_int(args, 0, 50, r);
            let add = arg_add(args, 1, r);
            text(summary(&plain(), max, add, r))
        }
        "limitsentences" if is_text => {
            let n = arg_int(args, 0, 2, r);
            text(limit_sentences(&plain(), n, r))
        }
        "firstsentence" if is_text => text(limit_sentences(&plain(), 1, r)),
        "firstparagraph" if is_text => {
            let v = plain();
            if v.is_empty() || v == "0" {
                return text(String::new());
            }
            let first = regex!(r"\n{2,}").split(&v).next().unwrap_or("").to_string();
            text(first)
        }
        "contextsummary" if is_text => Some(Value::html(context_summary(&plain(), args, r))),
        // DBVarchar
        "initial" if is_varchar => {
            // exists(): non-empty string; $value[0] is the first byte
            match raw.as_bytes().first() {
                Some(&b) if b.is_ascii() => text(format!("{}.", b as char)),
                // a lone UTF-8 lead byte: htmlspecialchars() returns '' for invalid UTF-8
                Some(_) => text(String::new()),
                None => text(String::new()),
            }
        }
        "url" if is_varchar => {
            if regex!(r"^[a-zA-Z]+://").is_match(raw) {
                text(raw.to_string())
            } else {
                text(format!("http://{raw}"))
            }
        }
        "rtf" if is_varchar => text(raw.replace('\n', "\\par ")),
        // DBHTMLText
        // DBHTMLText::AbsoluteLinks() – HTTP::absoluteURLs($this->forTemplate())
        "absolutelinks" if kind == StrKind::Html => Some(Value::html(crate::control::http::absolute_urls(raw, r.req))),
        "cdata" if kind.is_html() => {
            Some(Value::html(format!("<![CDATA[{}]]>", raw.replace("]]>", "]]]]><![CDATA[>"))))
        }
        _ => field_method(raw, name),
    }
}

/// Methods of every DBField (ATT, JS, XML, …) on `raw`.
pub fn field_method(raw: &str, name: &str) -> Option<Value> {
    Some(match name {
        "raw" => Value::html(raw),
        "xml" | "html" | "att" | "htmlatt" | "cdata" => Value::html(raw2xml(raw)),
        "js" => Value::html(raw2js(raw)),
        "json" => Value::text(json_encode(raw)),
        "urlatt" => Value::html(urlencode(raw, false)),
        "rawurlatt" => Value::html(urlencode(raw, true)),
        _ => return None,
    })
}

/// DBText::Summary()
fn summary(value: &str, max_words: i64, add: Option<String>, r: &Renderer) -> String {
    if value.is_empty() || value == "0" {
        return String::new();
    }
    let add = add.unwrap_or_else(|| ellipsis(r));
    // preg_split('@(?<=[.?!])@') – split after every separator
    let mut possible = vec![];
    let mut start = 0;
    for (i, c) in value.char_indices() {
        if matches!(c, '.' | '?' | '!') {
            possible.push(&value[start..i + 1]);
            start = i + 1;
        }
    }
    possible.push(&value[start..]);
    let mut sentences: std::collections::VecDeque<&str> =
        possible.into_iter().map(php_trim).filter(|s| !s.is_empty() && *s != "0").collect();
    let mut word_count = split_ws(sentences.front().copied().unwrap_or("")).len() as i64;
    if word_count > max_words {
        let first = sentences.front().copied().unwrap_or("");
        let words: Vec<&str> = first.split(' ').collect();
        let n = (max_words.max(0) as usize).min(words.len());
        return words[..n].join(" ") + &add;
    }
    let mut result = String::new();
    loop {
        result.push(' ');
        if let Some(s) = sentences.pop_front() {
            result.push_str(s);
        }
        if let Some(next) = sentences.front() {
            word_count += split_ws(next).len() as i64;
        }
        if !(word_count < max_words && !sentences.is_empty() && !php_trim(sentences[0]).is_empty()) {
            break;
        }
    }
    php_trim(&result).to_string()
}

/// DBText::LimitSentences()
fn limit_sentences(value: &str, max: i64, r: &Renderer) -> String {
    if value.is_empty() || value == "0" {
        return String::new();
    }
    let words = split_ws(value);
    let mut sentences = 0;
    for (i, w) in words.iter().enumerate() {
        if regex!(r"(!|\?|\.)$").is_match(w) && !regex!(r"(?i)(Dr|Mr|Mrs|Ms|Miss|Sr|Jr|No)\.$").is_match(w) {
            sentences += 1;
            if sentences >= max {
                return words[..=i].join(" ");
            }
        }
    }
    if max > 1 {
        return value.to_string();
    }
    summary(value, 20, None, r)
}

/// DBText::ContextSummary()
fn context_summary(plain: &str, args: &[Value], r: &Renderer) -> String {
    let characters = arg_int(args, 0, 500, r);
    let keywords = match args.get(1) {
        Some(v) if v.truthy() => v.raw(r),
        // $_REQUEST['Search']
        _ => r.req.query.as_deref().and_then(|q| query_param(q, "Search")).unwrap_or_default(),
    };
    let highlight = arg_bool(args, 2, true);
    let prefix = arg_add(args, 3, r).unwrap_or_else(|| ellipsis(r) + " ");
    let suffix = arg_add(args, 4, r).unwrap_or_else(|| ellipsis(r));

    let text = raw2xml(plain);
    let keywords = raw2xml(&keywords);
    let chars: Vec<char> = text.chars().collect();
    let position = if keywords.is_empty() { 0 } else { mb_stripos(&chars, &keywords).unwrap_or(0) as i64 };
    let mut position = ((position as f64 - characters as f64 / 2.0).max(0.0)).floor() as i64;
    if position > 0 {
        let head: Vec<char> = chars[..(position as usize).min(chars.len())].to_vec();
        let sp = head.iter().rposition(|&c| c == ' ').unwrap_or(0);
        let nl = head.iter().rposition(|&c| c == '\n').unwrap_or(0);
        position = sp.max(nl) as i64;
    }
    let mut summary: String = chars.iter().skip(position as usize).take(characters.max(0) as usize).collect();
    if highlight {
        for piece in keywords.split(' ') {
            if piece.chars().count() > 2 {
                let re = regex::bytes::Regex::new(&format!("(?i-u){}", regex_escape_bytes(piece))).unwrap();
                summary = String::from_utf8_lossy(&re.replace_all(summary.as_bytes(), &b"<mark>$0</mark>"[..]))
                    .into_owned();
            }
        }
    }
    let mut summary = php_trim(&summary).to_string();
    if position > 0 {
        summary = format!("{prefix}{summary}");
    }
    if text.len() as i64 > characters + position {
        summary.push_str(&suffix);
    }
    nl2br(&summary)
}

pub(crate) fn regex_escape_bytes(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii() {
            out.push_str(&regex::escape(&c.to_string()));
        } else {
            for b in c.to_string().bytes() {
                out.push_str(&format!("\\x{:02X}", b));
            }
        }
    }
    out
}

pub(crate) fn mb_stripos(hay: &[char], needle: &str) -> Option<usize> {
    let n: Vec<char> = needle.chars().flat_map(|c| c.to_lowercase()).collect();
    let h: Vec<char> = hay.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()] == n[..])
}

/// value of a query string parameter (urldecoded)
pub fn query_param(q: &str, name: &str) -> Option<String> {
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (urldecode(k) == name).then(|| urldecode(v))
    })
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------------------------
// Numbers

/// DBInt methods
pub fn int_method(n: i64, name: &str) -> Option<Value> {
    match name {
        "formatted" => Some(Value::text(number_format(n))),
        "nice" | "json" => Some(Value::text(n.to_string())),
        _ => field_method(&n.to_string(), name),
    }
}

/// number_format($n) – thousands separated by ","
pub fn number_format(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

// ---------------------------------------------------------------------------------------------
// Dates

/// DBDate (`time == false`) / DBDatetime methods
pub fn date_method(d: &NaiveDateTime, has_time: bool, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let locale = r.engine.locale();
    let ld = locale_data(locale);
    let text = |s: String| Some(Value::text(s));
    let styled = |s: DateStyle| {
        let pat = if has_time { ld.datetime[s as usize] } else { ld.date[s as usize] };
        text(icu_format_with(d, pat, ld))
    };
    match name {
        "nice" => styled(DateStyle::Medium),
        "short" => styled(DateStyle::Short),
        "long" => styled(DateStyle::Long),
        "full" => styled(DateStyle::Full),
        "year" => text(icu_format_with(d, "y", ld)),
        "dayofweek" => text(icu_format_with(d, "cccc", ld)),
        "month" => text(icu_format_with(d, "LLLL", ld)),
        "shortmonth" => text(icu_format_with(d, "LLL", ld)),
        "dayofmonth" => text(day_of_month(d, arg_bool(args, 0, false), ld)),
        "format" => {
            let mut pat = args.first().map(|a| a.raw(r)).unwrap_or_default();
            let ld = match args.get(1) {
                Some(l) if l.truthy() => locale_data(&l.raw(r)),
                _ => ld,
            };
            if pat.contains("{o}") {
                pat = pat.replace("{o}", &format!("'{}'", day_of_month(d, true, ld)));
            }
            text(icu_format_with(d, &pat, ld))
        }
        "rfc822" => text(d.format("%a, %d %b %Y %H:%M:%S +0000").to_string()),
        "rfc2822" => text(d.format("%Y-%m-%d %H:%M:%S").to_string()),
        "rfc3339" => text(d.format("%Y-%m-%dT%H:%M:%S+00:00").to_string()),
        "urldate" => text(urlencode(&d.format("%Y-%m-%d").to_string(), true)),
        "urldatetime" if has_time => text(urlencode(&d.format("%Y-%m-%d %H:%M:%S").to_string(), true)),
        "date" if has_time => text(icu_format_with(d, ld.date[DateStyle::Medium as usize], ld)),
        "time" if has_time => text(icu_format_with(d, ld.time_medium, ld)),
        // FormatFromSettings(): the member's (locale's) medium date and time formats
        "formatfromsettings" if has_time => text(icu_format_with(d, &format!("{} {}", ld.date[DateStyle::Medium as usize], ld.time_medium), ld)),
        "formatfromsettings" => text(icu_format_with(d, ld.date[DateStyle::Medium as usize], ld)),
        "time12" if has_time => text(icu_format_with(d, "h:mm a", ld)),
        "time24" if has_time => text(icu_format_with(d, "H:mm", ld)),
        "inpast" => Some(Value::Bool(d.and_utc().timestamp() < now().and_utc().timestamp())),
        "infuture" => Some(Value::Bool(d.and_utc().timestamp() > now().and_utc().timestamp())),
        "istoday" => Some(Value::Bool(d.date() == now().date())),
        "ago" => {
            let include_seconds = arg_bool(args, 0, true);
            let significance = arg_int(args, 1, 2, r);
            let diff = time_diff(d, include_seconds, significance, r);
            let past = d.and_utc().timestamp() <= now().and_utc().timestamp();
            let s = if past {
                r.engine.t("SilverStripe\\ORM\\FieldType\\DBDate.TIMEDIFFAGO", "{difference} ago", &[("difference", diff)])
            } else {
                r.engine.t("SilverStripe\\ORM\\FieldType\\DBDate.TIMEDIFFIN", "in {difference}", &[("difference", diff)])
            };
            text(s)
        }
        "timediff" => text(time_diff(d, arg_bool(args, 0, true), arg_int(args, 1, 2, r), r)),
        "timediffin" => {
            let f = args.first().map(|a| a.raw(r)).unwrap_or_default();
            time_diff_in(d, &f, r).map(Value::text)
        }
        "timestamp" | "gettimestamp" => Some(Value::Int(d.and_utc().timestamp())),
        _ => {
            let raw = if has_time { d.format("%Y-%m-%d %H:%M:%S") } else { d.format("%Y-%m-%d") }.to_string();
            field_method(&raw, name)
        }
    }
}

/// DBDatetime::now() – PHP runs with the default timezone UTC
pub fn now() -> NaiveDateTime {
    chrono::Utc::now().naive_utc()
}

fn day_of_month(d: &NaiveDateTime, ordinal: bool, ld: &LocaleData) -> String {
    if ordinal {
        ld.ordinals[d.day0() as usize].to_string()
    } else {
        d.day().to_string()
    }
}

fn time_diff(d: &NaiveDateTime, include_seconds: bool, significance: i64, r: &Renderer) -> String {
    let ago = (d.and_utc().timestamp() - now().and_utc().timestamp()).abs();
    let f = if ago < 60 && !include_seconds {
        return r.engine.translate("SilverStripe\\ORM\\FieldType\\DBDate.LessThanMinuteAgo", "less than a minute");
    } else if ago < significance * 60 && include_seconds {
        "seconds"
    } else if ago < significance * 3600 {
        "minutes"
    } else if ago < significance * 86400 {
        "hours"
    } else if ago < significance * 86400 * 30 {
        "days"
    } else if ago < significance * 86400 * 365 {
        "months"
    } else {
        "years"
    };
    time_diff_in(d, f, r).unwrap_or_default()
}

fn time_diff_in(d: &NaiveDateTime, format: &str, r: &Renderer) -> Option<String> {
    let ago = (d.and_utc().timestamp() - now().and_utc().timestamp()).abs() as f64;
    // PHP round() – half away from zero
    let (key, default, span) = match format {
        "seconds" => ("SECONDS_SHORT_PLURALS", "{count} sec|{count} secs", ago),
        "minutes" => ("MINUTES_SHORT_PLURALS", "{count} min|{count} mins", (ago / 60.0).round()),
        "hours" => ("HOURS_SHORT_PLURALS", "{count} hour|{count} hours", (ago / 3600.0).round()),
        "days" => ("DAYS_SHORT_PLURALS", "{count} day|{count} days", (ago / 86400.0).round()),
        "months" => ("MONTHS_SHORT_PLURALS", "{count} month|{count} months", (ago / 86400.0 / 30.0).round()),
        "years" => ("YEARS_SHORT_PLURALS", "{count} year|{count} years", (ago / 86400.0 / 365.0).round()),
        _ => return None,
    };
    let key = format!("SilverStripe\\ORM\\FieldType\\DBDate.{key}");
    Some(r.engine.t(&key, default, &[("count", php_float_str(span))]))
}

/// (string) of a PHP float without fraction (round() returns float)
fn php_float_str(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", f as i64) } else { f.to_string() }
}

/// Minimal ICU (IntlDateFormatter) pattern formatter in the en_US locale.
pub fn icu_format(d: &NaiveDateTime, pat: &str) -> String {
    icu_format_with(d, pat, locale_data("en_US"))
}

/// ICU SimpleDateFormat pattern formatting with the given locale data (timezone UTC).
pub fn icu_format_with(d: &NaiveDateTime, pat: &str, ld: &LocaleData) -> String {
    let mut out = String::new();
    let chars: Vec<char> = pat.chars().collect();
    let mut i = 0;
    let pad = |v: u32, n: usize| format!("{:0>width$}", v, width = n);
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // '' is a literal quote, 'text' is quoted literal text
            if i + 1 < chars.len() && chars[i + 1] == '\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if i + 1 < chars.len() && chars[i + 1] == '\'' {
                        out.push('\'');
                        i += 2;
                        continue;
                    }
                    break;
                }
                out.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            out.push(c);
            i += 1;
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let m0 = d.month0() as usize;
        let wd = d.weekday().num_days_from_sunday() as usize;
        let h12 = match d.hour() % 12 {
            0 => 12,
            h => h,
        };
        let s = match (c, n) {
            ('y', 2) => pad((d.year() % 100) as u32, 2),
            ('y', 1) => d.year().to_string(),
            ('y', _) | ('u', _) | ('Y', _) => pad(d.year() as u32, n),
            ('M', 1..=2) | ('L', 1..=2) => pad(d.month(), n),
            ('M', 3) => ld.month_abbr[m0].to_string(),
            ('M', 4) => ld.month_wide[m0].to_string(),
            ('M', _) => ld.month_wide[m0].chars().next().map(|c| c.to_string()).unwrap_or_default(),
            ('L', 3) => ld.month_abbr_sa[m0].to_string(),
            ('L', 4) => ld.month_wide_sa[m0].to_string(),
            ('L', _) => ld.month_wide_sa[m0].chars().next().map(|c| c.to_string()).unwrap_or_default(),
            ('d', _) => pad(d.day(), n),
            ('D', _) => pad(d.ordinal(), n),
            ('E', 1..=3) => ld.day_abbr[wd].to_string(),
            ('E', 4) => ld.day_wide[wd].to_string(),
            ('E', _) => ld.day_wide[wd].chars().next().map(|c| c.to_string()).unwrap_or_default(),
            ('c' | 'e', 1..=2) => pad(d.weekday().number_from_monday(), n),
            ('c', 3) => ld.day_abbr_sa[wd].to_string(),
            ('c', 4) => ld.day_wide_sa[wd].to_string(),
            ('e', 3) => ld.day_abbr[wd].to_string(),
            ('e', 4) => ld.day_wide[wd].to_string(),
            ('c' | 'e', _) => ld.day_wide_sa[wd].chars().next().map(|c| c.to_string()).unwrap_or_default(),
            ('a', _) => ld.ampm[usize::from(d.hour() >= 12)].to_string(),
            ('h', _) => pad(h12, n),
            ('H', _) => pad(d.hour(), n),
            ('k', _) => pad(if d.hour() == 0 { 24 } else { d.hour() }, n),
            ('K', _) => pad(d.hour() % 12, n),
            ('m', _) => pad(d.minute(), n),
            ('s', _) => pad(d.second(), n),
            ('S', _) => "0".repeat(n),
            ('Q' | 'q', 1..=2) => pad(d.month0() / 3 + 1, n),
            ('G', _) => if d.year() > 0 { "AD" } else { "BC" }.to_string(),
            ('Z', 1..=3) => "+0000".into(),
            ('Z', 4) => "GMT".into(),
            ('Z', _) | ('X', _) => "Z".into(),
            ('x', _) => "+00".into(),
            ('z', 1..=3) => "UTC".into(),
            ('z', _) => "Coordinated Universal Time".into(),
            _ => std::iter::repeat_n(c, n).collect(),
        };
        out.push_str(&s);
        i += n;
    }
    out
}

/// Parse a DB date / datetime string ('Y-m-d' or 'Y-m-d H:i:s')
pub fn parse_date(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .or_else(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| d.and_hms_opt(0, 0, 0).unwrap()))
}
