//! `SilverStripe\Core\Manifest\ClassManifestVisitor` – finds the class, interface, trait and enum
//! declarations of a PHP file: a small PHP lexer, enough for namespaces, imports and headers.

use std::collections::HashMap;

use super::class_manifest::ClassInfoEntry;

#[derive(Debug, PartialEq, Clone)]
pub(crate) enum Tok {
    Name(String),
    Var,
    Punct(char),
    DoubleColon,
    Arrow,
    Str,
}

pub(crate) fn lex(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let mut out = vec![];
    // skip inline HTML before <?php
    let mut i = match src.find("<?php") {
        Some(p) => p + 5,
        None => return out,
    };
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'?' && b.get(i + 1) == Some(&b'>') {
            // back to HTML until the next <?php
            match src[i..].find("<?php") {
                Some(p) => i += p + 5,
                None => break,
            }
        } else if c == b'#' && b.get(i + 1) == Some(&b'[') {
            // attribute: skip the bracketed group
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    b'\'' | b'"' => {
                        i = skip_string(b, i);
                        continue;
                    }
                    _ => {}
                }
                i += 1;
            }
        } else if c == b'#' || (c == b'/' && b.get(i + 1) == Some(&b'/')) {
            while i < b.len() && b[i] != b'\n' {
                if b[i] == b'?' && b.get(i + 1) == Some(&b'>') {
                    break;
                }
                i += 1;
            }
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            match src[i + 2..].find("*/") {
                Some(p) => i += p + 4,
                None => break,
            }
        } else if c == b'\'' || c == b'"' || c == b'`' {
            i = skip_string(b, i);
            out.push(Tok::Str);
        } else if c == b'<' && src[i..].starts_with("<<<") {
            // heredoc / nowdoc
            let rest = &src[i + 3..];
            let line_end = rest.find('\n').unwrap_or(rest.len());
            let label = rest[..line_end].trim().trim_matches(|c| c == '\'' || c == '"').to_string();
            let mut j = i + 3 + line_end + 1;
            loop {
                if j >= b.len() {
                    break;
                }
                let le = src[j..].find('\n').map(|p| j + p).unwrap_or(b.len());
                if src[j..le].trim_start().starts_with(&label) {
                    j = j + src[j..le].find(&label).unwrap() + label.len();
                    break;
                }
                j = le + 1;
            }
            i = j;
            out.push(Tok::Str);
        } else if c == b'$' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Tok::Var);
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80 {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'\\' || b[i] >= 0x80) {
                i += 1;
            }
            out.push(Tok::Name(src[s..i].to_string()));
        } else if c == b':' && b.get(i + 1) == Some(&b':') {
            out.push(Tok::DoubleColon);
            i += 2;
        } else if c == b'-' && b.get(i + 1) == Some(&b'>') {
            out.push(Tok::Arrow);
            i += 2;
        } else if c == b'?' && b.get(i + 1) == Some(&b'-') && b.get(i + 2) == Some(&b'>') {
            out.push(Tok::Arrow);
            i += 3;
        } else {
            out.push(Tok::Punct(c as char));
            i += 1;
        }
    }
    out
}

fn skip_string(b: &[u8], start: usize) -> usize {
    let q = b[start];
    let mut i = start + 1;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == q {
            return i + 1;
        }
        i += 1;
    }
    b.len()
}

/// NameResolver: a class name in the current namespace and imports
pub(crate) fn resolve(name: &str, ns: &str, uses: &HashMap<String, String>) -> String {
    if let Some(n) = name.strip_prefix('\\') {
        return n.to_string();
    }
    let (first, rest) = match name.split_once('\\') {
        Some((f, r)) => (f, Some(r)),
        None => (name, None),
    };
    if let Some(full) = uses.get(&first.to_lowercase()) {
        return match rest {
            Some(r) => format!("{full}\\{r}"),
            None => full.clone(),
        };
    }
    if let Some(n) = name.strip_prefix("namespace\\") {
        return if ns.is_empty() { n.to_string() } else { format!("{ns}\\{n}") };
    }
    if ns.is_empty() {
        name.to_string()
    } else {
        format!("{ns}\\{name}")
    }
}

/// a `use A\B [as C], D\{E, F as G};` import statement at token `i` (`use function` / `use const` skipped):
/// the aliases go into `uses`, the result is the token after the imports
pub(crate) fn parse_use(toks: &[Tok], i: usize, uses: &mut HashMap<String, String>) -> usize {
    let name_at = |i: usize| -> Option<&str> {
        match toks.get(i) {
            Some(Tok::Name(n)) => Some(n.as_str()),
            _ => None,
        }
    };
    // use A\B [as C], D\{E, F as G};  (skip `use function` / `use const`)
    let mut j = i + 1;
    let mut kind_skip = false;
    if let Some(k) = name_at(j) {
        if k.eq_ignore_ascii_case("function") || k.eq_ignore_ascii_case("const") {
            kind_skip = true;
            j += 1;
        }
    }
    let mut prefix = String::new();
    let mut in_group = false;
    loop {
        match toks.get(j) {
            Some(Tok::Name(name)) => {
                let full = if in_group { format!("{prefix}{name}") } else { name.clone() };
                let full = full.trim_start_matches('\\').to_string();
                if matches!(toks.get(j + 1), Some(Tok::Punct('{'))) {
                    prefix = full.clone();
                    if !prefix.ends_with('\\') {
                        prefix.push('\\');
                    }
                    in_group = true;
                    j += 2;
                    continue;
                }
                let mut alias = full.rsplit('\\').next().unwrap_or(&full).to_string();
                j += 1;
                if name_at(j).map(|a| a.eq_ignore_ascii_case("as")).unwrap_or(false) {
                    if let Some(a) = name_at(j + 1) {
                        alias = a.to_string();
                    }
                    j += 2;
                }
                if !kind_skip {
                    uses.insert(alias.to_lowercase(), full);
                }
            }
            Some(Tok::Punct(',')) => j += 1,
            Some(Tok::Punct('}')) => {
                in_group = false;
                j += 1;
            }
            _ => break,
        }
    }
    j
}

/// `SilverStripe\Core\Manifest\ClassManifestVisitor`: the classes, interfaces, traits and enums
/// declared in a file (with NameResolver's fully qualified names). PHP walks the PhpParser AST;
/// Rust reads the declarations from a small lexer.
#[derive(Default, Debug, Clone)]
pub struct ClassManifestVisitor {
    /// private $classes: name => extends / interfaces (and whether it is abstract)
    classes: Vec<ClassInfoEntry>,
    /// private $traits
    traits: Vec<String>,
    /// private $interfaces: name => extends
    interfaces: Vec<(String, Vec<String>)>,
    /// private $enums (with the interfaces they implement)
    enums: Vec<(String, Vec<String>)>,
}

/// The classes declared in a PHP file
pub fn parse_classes(src: &str) -> Vec<ClassInfoEntry> {
    let mut v = ClassManifestVisitor::new();
    v.traverse(src);
    v.get_classes().to_vec()
}

impl ClassManifestVisitor {
    /// A visitor with empty state.
    pub fn new() -> ClassManifestVisitor {
        ClassManifestVisitor::default()
    }

    /// resetState()
    pub fn reset_state(&mut self) {
        self.classes.clear();
        self.traits.clear();
        self.enums.clear();
        self.interfaces.clear();
    }

    /// getClasses()
    pub fn get_classes(&self) -> &[ClassInfoEntry] {
        &self.classes
    }

    /// getTraits()
    pub fn get_traits(&self) -> &[String] {
        &self.traits
    }

    /// getEnums()
    pub fn get_enums(&self) -> &[(String, Vec<String>)] {
        &self.enums
    }

    /// getInterfaces()
    pub fn get_interfaces(&self) -> &[(String, Vec<String>)] {
        &self.interfaces
    }

    /// NodeTraverser::traverse(): beforeTraverse() resets, then the declarations of the file
    pub fn traverse(&mut self, src: &str) {
        self.reset_state();
        let toks = lex(src);
        let mut out = vec![];
        let mut ns = String::new();
        let mut uses: HashMap<String, String> = HashMap::new();
        let mut depth = 0i32;
        // brace depth inside a braced `namespace X { }` block
        let mut ns_base = 0i32;
        let mut i = 0;
        let name_at = |i: usize| -> Option<&str> {
            match toks.get(i) {
                Some(Tok::Name(n)) => Some(n.as_str()),
                _ => None,
            }
        };
        while i < toks.len() {
            match &toks[i] {
                Tok::Punct('{') => depth += 1,
                Tok::Punct('}') => depth -= 1,
                Tok::Name(n) => {
                    let lower = n.to_lowercase();
                    let prev = if i > 0 { toks.get(i - 1) } else { None };
                    let after_access = matches!(prev, Some(Tok::DoubleColon) | Some(Tok::Arrow));
                    if after_access {
                        i += 1;
                        continue;
                    }
                    if lower == "namespace" && depth == 0 && !matches!(toks.get(i + 1), Some(Tok::Punct('\\'))) {
                        // `namespace Foo;` or `namespace Foo {`
                        match name_at(i + 1) {
                            Some(nn) if !nn.starts_with("namespace\\") => {
                                ns = nn.trim_start_matches('\\').to_string();
                                i += 2;
                            }
                            _ => {
                                ns = String::new();
                                i += 1;
                            }
                        }
                        ns_base = if matches!(toks.get(i), Some(Tok::Punct('{'))) { 1 } else { 0 };
                        uses.clear();
                        continue;
                    }
                    if lower == "use" && depth == ns_base {
                        let j = parse_use(&toks, i, &mut uses);
                        i = j;
                        continue;
                    }
                    if matches!(lower.as_str(), "interface" | "trait" | "enum") {
                        let declares = matches!(toks.get(i + 1), Some(Tok::Name(_)))
                            && !matches!(prev, Some(Tok::Name(p)) if ["new", "function", "const", "use", "instanceof"].contains(&p.to_lowercase().as_str()));
                        let Some(iname) = name_at(i + 1).filter(|_| declares) else {
                            i += 1;
                            continue;
                        };
                        let full = if ns.is_empty() { iname.to_string() } else { format!("{ns}\\{iname}") };
                        let mut j = i + 2;
                        // enum Suit: string implements …
                        if lower == "enum" && matches!(toks.get(j), Some(Tok::Punct(':'))) {
                            j += 2;
                        }
                        let mut names = vec![];
                        if name_at(j).is_some_and(|e| e.eq_ignore_ascii_case("extends") || e.eq_ignore_ascii_case("implements")) {
                            j += 1;
                            loop {
                                match toks.get(j) {
                                    Some(Tok::Name(n)) => {
                                        names.push(resolve(n, &ns, &uses));
                                        j += 1;
                                    }
                                    Some(Tok::Punct(',')) => j += 1,
                                    _ => break,
                                }
                            }
                        }
                        if !matches!(toks.get(j), Some(Tok::Punct('{'))) {
                            i += 1;
                            continue;
                        }
                        match lower.as_str() {
                            "interface" => self.interfaces.push((full, names)),
                            "trait" => self.traits.push(full),
                            _ => self.enums.push((full, names)),
                        }
                        i = j;
                        continue;
                    }
                    if lower == "class" {
                        // `new class` (anonymous) and `Foo::class` are not declarations
                        let anonymous = matches!(prev, Some(Tok::Name(p)) if p.eq_ignore_ascii_case("new"));
                        if anonymous {
                            i += 1;
                            continue;
                        }
                        let Some(cname) = name_at(i + 1) else {
                            i += 1;
                            continue;
                        };
                        let mut is_abstract = false;
                        let mut k = i;
                        while k > 0 {
                            match &toks[k - 1] {
                                Tok::Name(m) if ["abstract", "final", "readonly"].contains(&m.to_lowercase().as_str()) => {
                                    if m.eq_ignore_ascii_case("abstract") {
                                        is_abstract = true;
                                    }
                                    k -= 1;
                                }
                                _ => break,
                            }
                        }
                        let full = if ns.is_empty() { cname.to_string() } else { format!("{ns}\\{cname}") };
                        let mut j = i + 2;
                        let mut extends = vec![];
                        let mut interfaces = vec![];
                        if name_at(j).map(|e| e.eq_ignore_ascii_case("extends")).unwrap_or(false) {
                            if let Some(p) = name_at(j + 1) {
                                extends.push(resolve(p, &ns, &uses));
                            }
                            j += 2;
                        }
                        if name_at(j).map(|e| e.eq_ignore_ascii_case("implements")).unwrap_or(false) {
                            j += 1;
                            loop {
                                match toks.get(j) {
                                    Some(Tok::Name(n)) => {
                                        interfaces.push(resolve(n, &ns, &uses));
                                        j += 1;
                                    }
                                    Some(Tok::Punct(',')) => j += 1,
                                    _ => break,
                                }
                            }
                        }
                        out.push(ClassInfoEntry { name: full, extends, interfaces, is_abstract });
                        i = j;
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        self.classes = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_class_headers() {
        let src = r#"<?php
namespace App\Model;
use SilverStripe\ORM\DataObject as DO, SilverStripe\Security\{Member, PermissionProvider};
use function foo;
// class Nope extends X
/* class Nope2 */
$x = Foo::class; $y = new class extends Bar {};
#[\Attribute]
abstract class Thing extends DO implements PermissionProvider, \Countable {
    use SomeTrait;
    public function f() { return "class Fake extends Y"; }
}
final class Other extends Thing {}
"#;
        let c = parse_classes(src);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].name, "App\\Model\\Thing");
        assert_eq!(c[0].extends, vec!["SilverStripe\\ORM\\DataObject"]);
        assert_eq!(c[0].interfaces, vec!["SilverStripe\\Security\\PermissionProvider", "Countable"]);
        assert!(c[0].is_abstract);
        assert_eq!(c[1].extends, vec!["App\\Model\\Thing"]);
    }

    #[test]
    fn interfaces_traits_enums() {
        let src = r#"<?php
namespace A;
use B\Base;
interface I extends Base, \Countable {}
trait T { public function interface() {} }
enum Suit: string implements I { case H = 'h'; }
enum Plain { case X; }
$x = enum_exists('A');
"#;
        let mut v = ClassManifestVisitor::new();
        v.traverse(src);
        assert_eq!(v.get_interfaces(), &[("A\\I".to_string(), vec!["B\\Base".to_string(), "Countable".to_string()])]);
        assert_eq!(v.get_traits(), &["A\\T".to_string()]);
        assert_eq!(v.get_enums(), &[("A\\Suit".to_string(), vec!["A\\I".to_string()]), ("A\\Plain".to_string(), vec![])]);
        assert!(v.get_classes().is_empty());
        v.reset_state();
        assert!(v.get_interfaces().is_empty());
    }
}
