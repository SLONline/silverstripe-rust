//! MySQLSchemaManager::normaliseGeneratedColumnExpression() / normaliseExpressionAST().
//!
//! PHP parses the expression with PHPSQLParser and renders it back with PHPSQLCreator. This is the same
//! normalisation on a token tree: escaped string literals cleaned up, charset introducers dropped,
//! column references in ANSI quotes, reserved words upper case, and the brackets MySQL adds around the
//! whole expression, around CASE … END and after WHEN removed. Tokens are rendered separated by one
//! space (PHPSQLCreator's output for the expressions models use).

#[derive(Clone, Debug, PartialEq)]
enum Node {
    /// an identifier, keyword, number, string or operator
    Tok(String),
    /// `( … )`
    Group(Vec<Node>),
}

/// PHPSQLParserConstants reserved words that occur in generated column expressions
const RESERVED: &[&str] = &[
    "CASE", "WHEN", "THEN", "ELSE", "END", "AND", "OR", "NOT", "NULL", "IS", "IN", "LIKE", "BETWEEN", "XOR", "DIV", "MOD",
    "TRUE", "FALSE", "BINARY", "COLLATE", "INTERVAL", "REGEXP", "RLIKE", "SOUNDS", "EXISTS", "DISTINCT", "AS", "IF",
    "LEFT", "RIGHT", "CHAR", "CONVERT", "CAST", "UNSIGNED", "SIGNED",
];

fn tokenize(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'\'' || c == b'"' || c == b'`' {
            let start = i;
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' && c != b'`' {
                    i += 2;
                    continue;
                }
                if b[i] == c {
                    // doubled quote escape
                    if b.get(i + 1) == Some(&c) {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(s[start..i.min(b.len())].to_string());
        } else if c == b'(' || c == b')' || c == b',' {
            out.push((c as char).to_string());
            i += 1;
        } else if b"=<>!+-*/%&|^~".contains(&c) {
            let start = i;
            while i < b.len() && b"=<>!".contains(&b[i]) && i - start < 2 {
                i += 1;
            }
            if i == start {
                i += 1;
            }
            out.push(s[start..i].to_string());
        } else {
            let start = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && !b"()',\"`=<>!+-*/%&|^~".contains(&b[i]) {
                i += 1;
            }
            out.push(s[start..i].to_string());
        }
    }
    out
}

fn tree(toks: &[String], i: &mut usize) -> Vec<Node> {
    let mut out = vec![];
    while *i < toks.len() {
        let t = &toks[*i];
        *i += 1;
        match t.as_str() {
            "(" => out.push(Node::Group(tree(toks, i))),
            ")" => return out,
            _ => out.push(Node::Tok(t.clone())),
        }
    }
    out
}

fn is_word(t: &str) -> bool {
    t.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false)
}

fn is_constant(n: Option<&Node>) -> bool {
    matches!(n, Some(Node::Tok(t)) if t.starts_with('\'') || t.starts_with('"') || t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
}

fn base_upper(n: &Node) -> String {
    match n {
        Node::Tok(t) => t.to_uppercase(),
        Node::Group(_) => String::new(),
    }
}

fn normalise_list(list: &mut Vec<Node>, charset: &str, top: bool) {
    let mut i = list.len();
    while i > 0 {
        i -= 1;
        let next_is_group = matches!(list.get(i + 1), Some(Node::Group(_)));
        let next_constant = is_constant(list.get(i + 1));
        let prev_when = i > 0 && base_upper(&list[i - 1]) == "WHEN";
        let has_next = list.get(i + 1).is_some();
        match &mut list[i] {
            Node::Tok(t) => {
                let upper = t.to_uppercase();
                if RESERVED.contains(&upper.as_str()) {
                    *t = upper;
                } else if t.starts_with('`') || (is_word(t) && !next_is_group) {
                    let bare = t.trim_matches('`').to_string();
                    if bare == format!("_{charset}") {
                        list.remove(i);
                        continue;
                    }
                    if !(bare.starts_with('_') && next_constant) && !bare.chars().all(|c| c.is_ascii_digit()) {
                        *t = format!("\"{bare}\"");
                    }
                }
            }
            Node::Group(children) => {
                let first = children.first().map(base_upper).unwrap_or_default();
                let last = children.last().map(base_upper).unwrap_or_default();
                if (top && i == 0 && !has_next) || (first == "CASE" && last == "END") {
                    let mut c = std::mem::take(children);
                    normalise_list(&mut c, charset, false);
                    list.splice(i..=i, c);
                    continue;
                } else if prev_when {
                    let mut c = std::mem::take(children);
                    normalise_list(&mut c, charset, false);
                    list.splice(i..=i, c);
                    continue;
                }
                normalise_list(children, charset, false);
            }
        }
    }
}

fn render(list: &[Node]) -> String {
    let mut out = String::new();
    for (i, n) in list.iter().enumerate() {
        let piece = match n {
            Node::Tok(t) => t.clone(),
            Node::Group(c) => format!("({})", render(c)),
        };
        if i > 0 && piece != "," && !(matches!(n, Node::Group(_)) && matches!(&list[i - 1], Node::Tok(t) if is_word(t) && !t.starts_with('"'))) {
            out.push(' ');
        }
        out.push_str(&piece);
    }
    out
}

/// The normalised form of a generation expression (as written or as MySQL reports it)
pub fn normalise(expression: &str, charset: &str) -> String {
    // Clean up string literals: \'…\' (MySQL's escaped quotes) become '…', \\\\ becomes \\
    let re = regex::Regex::new(r"\\'(?:[^']|''|\\\\')*\\'").unwrap();
    let cleaned = re.replace_all(expression, |c: &regex::Captures| {
        let m = &c[0];
        let x = format!("'{}'", &m[2..m.len() - 2]);
        x.replace("\\\\\\\\", "\\\\")
    });
    let toks = tokenize(&cleaned);
    let mut i = 0;
    let mut t = tree(&toks, &mut i);
    normalise_list(&mut t, charset, true);
    render(&t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn is_folder_expression() {
        let ours = "CASE WHEN \"ClassName\"='SilverStripe\\\\Assets\\\\Folder' THEN 1 ELSE 0 END";
        let mysql = "(case when (`ClassName` = _utf8mb4\\'SilverStripe\\\\\\\\Assets\\\\\\\\Folder\\') then 1 else 0 end)";
        let want = "CASE WHEN \"ClassName\" = 'SilverStripe\\\\Assets\\\\Folder' THEN 1 ELSE 0 END";
        assert_eq!(super::normalise(ours, "utf8mb4"), want);
        assert_eq!(super::normalise(mysql, "utf8mb4"), want);
    }
}
