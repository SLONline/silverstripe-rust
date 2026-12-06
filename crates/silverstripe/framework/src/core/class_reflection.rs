//! The method lookups PHP gets from `ReflectionClass` (`hasMethod()`, `getMethod()->getDeclaringClass()`,
//! `getMethods()`), read from the PHP source the way the ClassManifest reads it: the declarations of a
//! class's file (its methods with their modifiers, the traits it uses and their adaptations), the
//! file found through the class manifest or else Composer's classmap / PSR-4 autoload maps.
//!
//! Methods resolve like PHP's: the class's own methods, then its traits' (declared by the using
//! class, with `as` / `insteadof` adaptations), then the parent class's, then the interfaces'.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::manifest::class_manifest::ClassManifest;
use crate::manifest::class_manifest_visitor::{lex, parse_use, resolve, Tok};

/// The kind of a PHP type declaration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// `class`
    Class,
    /// `interface`
    Interface,
    /// `trait`
    Trait,
    /// `enum`
    Enum,
}

/// A method as declared in a class, interface, trait or enum
#[derive(Clone, Debug)]
pub struct MethodDecl {
    /// The method name as declared.
    pub name: String,
    /// Declared `public` (or with no visibility).
    pub public: bool,
    /// Declared `private`.
    pub private: bool,
    /// Declared `static`.
    pub is_static: bool,
}

/// `use T { [T2::]m as [visibility] [alias]; T::m insteadof A, B; }`
#[derive(Clone, Debug)]
pub enum Adaptation {
    /// `[T::]m as [visibility] [alias]`
    Alias {
        /// The trait named before `::`, if any.
        trait_name: Option<String>,
        /// The trait method adapted.
        method: String,
        /// The new name, if any.
        alias: Option<String>,
        /// (isPublic, isPrivate) of a visibility given
        public: Option<(bool, bool)>,
    },
    /// `T::m insteadof A, B`
    Insteadof {
        /// The trait whose method is used.
        trait_name: String,
        /// The method name.
        method: String,
        /// The traits whose method is excluded.
        instead_of: Vec<String>,
    },
}

/// A declaration of a PHP file
#[derive(Clone, Debug)]
pub struct TypeDecl {
    /// The fully qualified name.
    pub name: String,
    /// Class, interface, trait or enum.
    pub kind: Kind,
    /// the class extended
    pub parent: Option<String>,
    /// the interfaces implemented (classes, enums) or extended (interfaces)
    pub interfaces: Vec<String>,
    /// The methods declared in the body.
    pub methods: Vec<MethodDecl>,
    /// The traits used (fully qualified).
    pub traits: Vec<String>,
    /// The `as` / `insteadof` adaptations of the trait uses.
    pub adaptations: Vec<Adaptation>,
}

/// A method found on a class: `ReflectionMethod`
#[derive(Clone, Debug, PartialEq)]
pub struct FoundMethod {
    /// getName()
    pub name: String,
    /// getDeclaringClass()->getName()
    pub declaring_class: String,
    /// isPublic()
    pub public: bool,
    /// isPrivate()
    pub private: bool,
    /// isStatic()
    pub is_static: bool,
}

const MODIFIERS: [&str; 7] = ["public", "protected", "private", "static", "abstract", "final", "readonly"];

/// The class, interface, trait and enum declarations of a PHP file, with their members
pub fn parse_declarations(src: &str) -> Vec<TypeDecl> {
    let toks = lex(src);
    let name_at = |i: usize| -> Option<&str> {
        match toks.get(i) {
            Some(Tok::Name(n)) => Some(n.as_str()),
            _ => None,
        }
    };
    let mut out: Vec<TypeDecl> = vec![];
    let mut ns = String::new();
    let mut uses: HashMap<String, String> = HashMap::new();
    let mut depth = 0i32;
    let mut ns_base = 0i32;
    // the declaration being read and the depth of its body
    let mut current: Option<(usize, i32)> = None;
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Punct('{') => depth += 1,
            Tok::Punct('}') => {
                depth -= 1;
                if current.is_some_and(|(_, d)| depth < d) {
                    current = None;
                }
            }
            Tok::Name(n) => {
                let lower = n.to_lowercase();
                let prev = if i > 0 { toks.get(i - 1) } else { None };
                if matches!(prev, Some(Tok::DoubleColon) | Some(Tok::Arrow)) {
                    i += 1;
                    continue;
                }
                // members of the declaration being read
                if let Some((idx, body)) = current.filter(|(_, d)| *d == depth) {
                    if lower == "use" {
                        i = read_trait_use(&toks, i, &ns, &uses, &mut out[idx]);
                        continue;
                    }
                    if lower == "function" {
                        let mut j = i + 1;
                        if matches!(toks.get(j), Some(Tok::Punct('&'))) {
                            j += 1;
                        }
                        if let Some(mname) = name_at(j) {
                            let (mut public, mut private, mut is_static) = (true, false, false);
                            let mut k = i;
                            while k > 0 {
                                match &toks[k - 1] {
                                    Tok::Name(m) if MODIFIERS.contains(&m.to_lowercase().as_str()) => {
                                        match m.to_lowercase().as_str() {
                                            "protected" => public = false,
                                            "private" => {
                                                public = false;
                                                private = true;
                                            }
                                            "static" => is_static = true,
                                            _ => {}
                                        }
                                        k -= 1;
                                    }
                                    _ => break,
                                }
                            }
                            out[idx].methods.push(MethodDecl { name: mname.to_string(), public, private, is_static });
                        }
                        let _ = body;
                        i = j + 1;
                        continue;
                    }
                    i += 1;
                    continue;
                }
                if current.is_some() {
                    i += 1;
                    continue;
                }
                if lower == "namespace" && depth == 0 && !matches!(toks.get(i + 1), Some(Tok::Punct('\\'))) {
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
                    i = parse_use(&toks, i, &mut uses);
                    continue;
                }
                if matches!(lower.as_str(), "class" | "interface" | "trait" | "enum") {
                    let declares = matches!(toks.get(i + 1), Some(Tok::Name(_)))
                        && !matches!(prev, Some(Tok::Name(p)) if ["new", "function", "const", "use", "instanceof"].contains(&p.to_lowercase().as_str()));
                    let Some(dname) = name_at(i + 1).filter(|_| declares) else {
                        i += 1;
                        continue;
                    };
                    let kind = match lower.as_str() {
                        "class" => Kind::Class,
                        "interface" => Kind::Interface,
                        "trait" => Kind::Trait,
                        _ => Kind::Enum,
                    };
                    let full = if ns.is_empty() { dname.to_string() } else { format!("{ns}\\{dname}") };
                    let mut j = i + 2;
                    let mut backed = false;
                    if kind == Kind::Enum && matches!(toks.get(j), Some(Tok::Punct(':'))) {
                        backed = true;
                        j += 2;
                    }
                    let mut parent = None;
                    let mut interfaces = vec![];
                    while let Some(kw) = name_at(j).map(str::to_lowercase).filter(|k| k == "extends" || k == "implements") {
                        j += 1;
                        let mut names = vec![];
                        loop {
                            match toks.get(j) {
                                Some(Tok::Name(n)) if !n.eq_ignore_ascii_case("implements") && !n.eq_ignore_ascii_case("extends") => {
                                    names.push(resolve(n, &ns, &uses));
                                    j += 1;
                                }
                                Some(Tok::Punct(',')) => j += 1,
                                _ => break,
                            }
                        }
                        if kw == "extends" && kind == Kind::Class {
                            parent = names.into_iter().next();
                        } else {
                            interfaces.extend(names);
                        }
                    }
                    if !matches!(toks.get(j), Some(Tok::Punct('{'))) {
                        i += 1;
                        continue;
                    }
                    let mut methods = vec![];
                    if kind == Kind::Enum {
                        // UnitEnum::cases(), BackedEnum::from() / tryFrom(): declared by the enum
                        methods.push(MethodDecl { name: "cases".into(), public: true, private: false, is_static: true });
                        if backed {
                            methods.push(MethodDecl { name: "from".into(), public: true, private: false, is_static: true });
                            methods.push(MethodDecl { name: "tryFrom".into(), public: true, private: false, is_static: true });
                        }
                    }
                    out.push(TypeDecl { name: full, kind, parent, interfaces, methods, traits: vec![], adaptations: vec![] });
                    depth += 1;
                    current = Some((out.len() - 1, depth));
                    i = j + 1;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// `use A, B;` or `use A, B { … }` inside a class body: the traits and their adaptations
fn read_trait_use(toks: &[Tok], i: usize, ns: &str, uses: &HashMap<String, String>, decl: &mut TypeDecl) -> usize {
    let mut j = i + 1;
    loop {
        match toks.get(j) {
            Some(Tok::Name(n)) => {
                decl.traits.push(resolve(n, ns, uses));
                j += 1;
            }
            Some(Tok::Punct(',')) => j += 1,
            _ => break,
        }
    }
    match toks.get(j) {
        Some(Tok::Punct(';')) => j + 1,
        Some(Tok::Punct('{')) => {
            j += 1;
            // one adaptation per `;`
            let mut stmt: Vec<&Tok> = vec![];
            while let Some(t) = toks.get(j) {
                j += 1;
                match t {
                    Tok::Punct('}') => break,
                    Tok::Punct(';') => {
                        if let Some(a) = adaptation(&stmt, ns, uses) {
                            decl.adaptations.push(a);
                        }
                        stmt.clear();
                    }
                    t => stmt.push(t),
                }
            }
            j
        }
        _ => j,
    }
}

fn adaptation(stmt: &[&Tok], ns: &str, uses: &HashMap<String, String>) -> Option<Adaptation> {
    let name = |k: usize| -> Option<&str> {
        match stmt.get(k) {
            Some(Tok::Name(n)) => Some(n.as_str()),
            _ => None,
        }
    };
    let (trait_name, method, mut k) = if matches!(stmt.get(1), Some(Tok::DoubleColon)) {
        (Some(resolve(name(0)?, ns, uses)), name(2)?.to_string(), 3)
    } else {
        (None, name(0)?.to_string(), 1)
    };
    match name(k).map(str::to_lowercase).as_deref() {
        Some("insteadof") => {
            let mut instead_of = vec![];
            k += 1;
            while k < stmt.len() {
                if let Some(n) = name(k) {
                    instead_of.push(resolve(n, ns, uses));
                }
                k += 1;
            }
            Some(Adaptation::Insteadof { trait_name: trait_name?, method, instead_of })
        }
        Some("as") => {
            k += 1;
            let mut public = None;
            if let Some(v) = name(k).map(str::to_lowercase).filter(|v| ["public", "protected", "private"].contains(&v.as_str())) {
                public = Some((v == "public", v == "private"));
                k += 1;
            }
            Some(Adaptation::Alias { trait_name, method, alias: name(k).map(str::to_string), public })
        }
        _ => None,
    }
}

/// Composer's autoload maps (vendor/composer/autoload_classmap.php and autoload_psr4.php)
struct Autoload {
    classmap: HashMap<String, PathBuf>,
    psr4: Vec<(String, Vec<PathBuf>)>,
}

fn autoload() -> &'static Autoload {
    static A: OnceLock<Autoload> = OnceLock::new();
    A.get_or_init(|| {
        let base = ClassManifest::inst().base().to_path_buf();
        let vendor = base.join("vendor");
        let path_re = regex::Regex::new(r"\$(vendorDir|baseDir) \. '([^']*)'").unwrap();
        let to_path = |dir: &str, rel: &str| -> PathBuf {
            let root = if dir == "vendorDir" { &vendor } else { &base };
            PathBuf::from(format!("{}{rel}", root.display()))
        };
        let unescape = |s: &str| s.replace("\\\\", "\\");
        let mut classmap = HashMap::new();
        let entry = regex::Regex::new(r"(?m)^\s*'((?:[^'\\]|\\.)*)' => (.*),\s*$").unwrap();
        if let Ok(src) = std::fs::read_to_string(vendor.join("composer/autoload_classmap.php")) {
            for c in entry.captures_iter(&src) {
                if let Some(p) = path_re.captures(&c[2]) {
                    classmap.insert(unescape(&c[1]).to_lowercase(), to_path(&p[1], &p[2]));
                }
            }
        }
        let mut psr4 = vec![];
        if let Ok(src) = std::fs::read_to_string(vendor.join("composer/autoload_psr4.php")) {
            for c in entry.captures_iter(&src) {
                let dirs = path_re.captures_iter(&c[2]).map(|p| to_path(&p[1], &p[2])).collect();
                psr4.push((unescape(&c[1]), dirs));
            }
        }
        Autoload { classmap, psr4 }
    })
}

/// ClassLoader::findFile(): the classmap, else the first PSR-4 prefix with the file
fn composer_file(class: &str) -> Option<PathBuf> {
    let a = autoload();
    if let Some(p) = a.classmap.get(&class.to_lowercase()) {
        return Some(p.clone());
    }
    for (prefix, dirs) in &a.psr4 {
        if let Some(rest) = class.strip_prefix(prefix.as_str()) {
            for d in dirs {
                let f = d.join(format!("{}.php", rest.replace('\\', "/")));
                if f.is_file() {
                    return Some(f);
                }
            }
        }
    }
    None
}

type DeclCache = HashMap<String, Option<Arc<TypeDecl>>>;

fn cache() -> &'static Mutex<DeclCache> {
    static C: OnceLock<Mutex<DeclCache>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn file_of(name: &str) -> Option<PathBuf> {
    ClassManifest::inst().get_item_path(name).map(Path::to_path_buf).or_else(|| composer_file(name))
}

/// The declaration of a class, interface, trait or enum (None for one without a source file)
pub fn declaration(name: &str) -> Option<Arc<TypeDecl>> {
    let name = name.trim_start_matches('\\');
    let lower = name.to_lowercase();
    if let Some(d) = cache().lock().unwrap().get(&lower) {
        return d.clone();
    }
    let found = file_of(name).and_then(|f| std::fs::read(&f).ok().map(|src| (f, src))).and_then(|(file, src)| {
        let src = String::from_utf8_lossy(&src);
        let mut decls = parse_declarations(&src);
        // classes of the files the file requires (`require_once($base . '/../thirdparty/x.php')` with
        // `$base = dirname(__FILE__)`, or `__DIR__ . '/x.php'`)
        let re = regex::Regex::new(r"(?:require|include)(?:_once)?\s*\(?\s*(?:\$base|__DIR__|dirname\(__FILE__\))\s*\.\s*'([^']+)'").unwrap();
        for c in re.captures_iter(&src) {
            if let Some(dir) = file.parent() {
                if let Ok(required) = std::fs::read(dir.join(c[1].trim_start_matches('/'))) {
                    decls.extend(parse_declarations(&String::from_utf8_lossy(&required)));
                }
            }
        }
        let mut c = cache().lock().unwrap();
        let mut hit = None;
        for d in decls {
            let l = d.name.to_lowercase();
            let d = Arc::new(d);
            if l == lower {
                hit = Some(d.clone());
            }
            c.entry(l).or_insert(Some(d));
        }
        hit
    });
    cache().lock().unwrap().insert(lower, found.clone());
    found
}

/// a trait's method (its own, or of the traits it uses), with the trait's adaptations
fn trait_method(trait_name: &str, method: &str) -> Option<MethodDecl> {
    let t = declaration(trait_name)?;
    if let Some(m) = t.methods.iter().find(|m| m.name.eq_ignore_ascii_case(method)) {
        return Some(m.clone());
    }
    own_trait_method(&t, method)
}

/// the method a declaration gets from its traits (`as` aliases and visibility, `insteadof` exclusions)
fn own_trait_method(decl: &TypeDecl, method: &str) -> Option<MethodDecl> {
    // `x as [visibility] method`
    for a in &decl.adaptations {
        if let Adaptation::Alias { trait_name, method: original, alias: Some(alias), public } = a {
            if alias.eq_ignore_ascii_case(method) {
                let sources: Vec<String> = match trait_name {
                    Some(t) => vec![t.clone()],
                    None => decl.traits.clone(),
                };
                for t in sources {
                    if let Some(mut m) = trait_method(&t, original) {
                        m.name = alias.clone();
                        if let Some(p) = public {
                            m.public = p.0;
                            m.private = p.1;
                        }
                        return Some(m);
                    }
                }
            }
        }
    }
    for t in &decl.traits {
        let excluded = decl.adaptations.iter().any(|a| {
            matches!(a, Adaptation::Insteadof { method: m, instead_of, .. }
                if m.eq_ignore_ascii_case(method) && instead_of.iter().any(|x| x.eq_ignore_ascii_case(t)))
        });
        if excluded {
            continue;
        }
        if let Some(mut m) = trait_method(t, method) {
            // `method as protected`
            for a in &decl.adaptations {
                if let Adaptation::Alias { trait_name, method: original, alias: None, public: Some(p) } = a {
                    if original.eq_ignore_ascii_case(method) && trait_name.as_ref().is_none_or(|x| x.eq_ignore_ascii_case(t)) {
                        m.public = p.0;
                        m.private = p.1;
                    }
                }
            }
            return Some(m);
        }
    }
    None
}

/// class_exists() / interface_exists(): the declaration and the classes and interfaces it extends can
/// be loaded (PHP fails to load a class whose parent is missing)
pub fn exists(class: &str) -> bool {
    match declaration(class) {
        Some(d) => d.parent.iter().chain(d.interfaces.iter()).chain(d.traits.iter()).all(|p| exists(p)),
        None => !builtin_methods(class).is_empty() || BUILTIN_EMPTY.iter().any(|c| c.eq_ignore_ascii_case(class.trim_start_matches('\\'))),
    }
}

/// internal interfaces without methods of their own (and so not in BUILTIN_METHODS)
const BUILTIN_EMPTY: &[&str] = &["Traversable", "UnitEnum", "BackedEnum"];

/// ReflectionClass::getMethod($method) (None where hasMethod() is false)
pub fn find_method(class: &str, method: &str) -> Option<FoundMethod> {
    if !exists(class) {
        return None;
    }
    find_loaded_method(class, method)
}

fn find_loaded_method(class: &str, method: &str) -> Option<FoundMethod> {
    let Some(decl) = declaration(class) else {
        return builtin_methods(class).into_iter().find(|m| m.name.eq_ignore_ascii_case(method));
    };
    let found = |m: MethodDecl, declaring: &str| FoundMethod {
        name: m.name,
        declaring_class: declaring.to_string(),
        public: m.public,
        private: m.private,
        is_static: m.is_static,
    };
    if let Some(m) = decl.methods.iter().find(|m| m.name.eq_ignore_ascii_case(method)) {
        return Some(found(m.clone(), &decl.name));
    }
    if let Some(m) = own_trait_method(&decl, method) {
        return Some(found(m, &decl.name));
    }
    if let Some(parent) = &decl.parent {
        // a parent's private method is not inherited
        if let Some(f) = find_loaded_method(parent, method).filter(|f| !f.private) {
            return Some(f);
        }
    }
    decl.interfaces.iter().find_map(|i| find_loaded_method(i, method))
}

/// method_exists($class, $method)
pub fn method_exists(class: &str, method: &str) -> bool {
    !method.is_empty() && find_method(class, method).is_some()
}

/// the names of the methods a declaration has (own, traits, parent, interfaces), lower-cased
fn method_names(class: &str, out: &mut Vec<String>) {
    let Some(decl) = declaration(class) else {
        for m in builtin_methods(class) {
            if !out.contains(&m.name.to_lowercase()) {
                out.push(m.name.to_lowercase());
            }
        }
        return;
    };
    let mut push = |n: &str| {
        let l = n.to_lowercase();
        if !out.contains(&l) {
            out.push(l);
        }
    };
    for m in &decl.methods {
        push(&m.name);
    }
    for a in &decl.adaptations {
        if let Adaptation::Alias { alias: Some(alias), .. } = a {
            push(alias);
        }
    }
    let mut trait_names = vec![];
    for t in &decl.traits {
        method_names(t, &mut trait_names);
    }
    for n in trait_names {
        push(&n);
    }
    let mut inherited = vec![];
    if let Some(p) = &decl.parent {
        method_names(p, &mut inherited);
    }
    for i in &decl.interfaces {
        method_names(i, &mut inherited);
    }
    for n in inherited {
        push(&n);
    }
}

/// ReflectionClass::getMethods()
pub fn get_methods(class: &str) -> Vec<FoundMethod> {
    if !exists(class) {
        return vec![];
    }
    let mut names = vec![];
    method_names(class, &mut names);
    names.iter().filter_map(|n| find_method(class, n)).collect()
}

/// ReflectionClass::getMethods(ReflectionMethod::IS_PUBLIC): the names as declared
pub fn public_method_names(class: &str) -> Vec<String> {
    get_methods(class).into_iter().filter(|m| m.public).map(|m| m.name).collect()
}

/// PHP's internal classes and interfaces the project's classes extend or implement (no source to read):
/// class, method, declaring class, public, static (ReflectionClass::getMethods() of PHP 8)
const BUILTIN_METHODS: &[(&str, &str, &str, bool, bool)] = &[
    ("ArrayAccess", "offsetExists", "ArrayAccess", true, false),
    ("ArrayAccess", "offsetGet", "ArrayAccess", true, false),
    ("ArrayAccess", "offsetSet", "ArrayAccess", true, false),
    ("ArrayAccess", "offsetUnset", "ArrayAccess", true, false),
    ("ArrayIterator", "__construct", "ArrayIterator", true, false),
    ("ArrayIterator", "offsetExists", "ArrayIterator", true, false),
    ("ArrayIterator", "offsetGet", "ArrayIterator", true, false),
    ("ArrayIterator", "offsetSet", "ArrayIterator", true, false),
    ("ArrayIterator", "offsetUnset", "ArrayIterator", true, false),
    ("ArrayIterator", "append", "ArrayIterator", true, false),
    ("ArrayIterator", "getArrayCopy", "ArrayIterator", true, false),
    ("ArrayIterator", "count", "ArrayIterator", true, false),
    ("ArrayIterator", "getFlags", "ArrayIterator", true, false),
    ("ArrayIterator", "setFlags", "ArrayIterator", true, false),
    ("ArrayIterator", "asort", "ArrayIterator", true, false),
    ("ArrayIterator", "ksort", "ArrayIterator", true, false),
    ("ArrayIterator", "uasort", "ArrayIterator", true, false),
    ("ArrayIterator", "uksort", "ArrayIterator", true, false),
    ("ArrayIterator", "natsort", "ArrayIterator", true, false),
    ("ArrayIterator", "natcasesort", "ArrayIterator", true, false),
    ("ArrayIterator", "unserialize", "ArrayIterator", true, false),
    ("ArrayIterator", "serialize", "ArrayIterator", true, false),
    ("ArrayIterator", "__serialize", "ArrayIterator", true, false),
    ("ArrayIterator", "__unserialize", "ArrayIterator", true, false),
    ("ArrayIterator", "rewind", "ArrayIterator", true, false),
    ("ArrayIterator", "current", "ArrayIterator", true, false),
    ("ArrayIterator", "key", "ArrayIterator", true, false),
    ("ArrayIterator", "next", "ArrayIterator", true, false),
    ("ArrayIterator", "valid", "ArrayIterator", true, false),
    ("ArrayIterator", "seek", "ArrayIterator", true, false),
    ("ArrayIterator", "__debugInfo", "ArrayIterator", true, false),
    ("Countable", "count", "Countable", true, false),
    ("Exception", "__clone", "Exception", false, false),
    ("Exception", "__construct", "Exception", true, false),
    ("Exception", "__wakeup", "Exception", true, false),
    ("Exception", "getMessage", "Exception", true, false),
    ("Exception", "getCode", "Exception", true, false),
    ("Exception", "getFile", "Exception", true, false),
    ("Exception", "getLine", "Exception", true, false),
    ("Exception", "getTrace", "Exception", true, false),
    ("Exception", "getPrevious", "Exception", true, false),
    ("Exception", "getTraceAsString", "Exception", true, false),
    ("Exception", "__toString", "Exception", true, false),
    ("Iterator", "current", "Iterator", true, false),
    ("Iterator", "next", "Iterator", true, false),
    ("Iterator", "key", "Iterator", true, false),
    ("Iterator", "valid", "Iterator", true, false),
    ("Iterator", "rewind", "Iterator", true, false),
    ("IteratorAggregate", "getIterator", "IteratorAggregate", true, false),
    ("JsonSerializable", "jsonSerialize", "JsonSerializable", true, false),
    ("LogicException", "__construct", "Exception", true, false),
    ("LogicException", "__wakeup", "Exception", true, false),
    ("LogicException", "getMessage", "Exception", true, false),
    ("LogicException", "getCode", "Exception", true, false),
    ("LogicException", "getFile", "Exception", true, false),
    ("LogicException", "getLine", "Exception", true, false),
    ("LogicException", "getTrace", "Exception", true, false),
    ("LogicException", "getPrevious", "Exception", true, false),
    ("LogicException", "getTraceAsString", "Exception", true, false),
    ("LogicException", "__toString", "Exception", true, false),
    ("SeekableIterator", "seek", "SeekableIterator", true, false),
    ("SeekableIterator", "current", "Iterator", true, false),
    ("SeekableIterator", "next", "Iterator", true, false),
    ("SeekableIterator", "key", "Iterator", true, false),
    ("SeekableIterator", "valid", "Iterator", true, false),
    ("SeekableIterator", "rewind", "Iterator", true, false),
    ("Serializable", "serialize", "Serializable", true, false),
    ("Serializable", "unserialize", "Serializable", true, false),
    ("SessionHandlerInterface", "open", "SessionHandlerInterface", true, false),
    ("SessionHandlerInterface", "close", "SessionHandlerInterface", true, false),
    ("SessionHandlerInterface", "read", "SessionHandlerInterface", true, false),
    ("SessionHandlerInterface", "write", "SessionHandlerInterface", true, false),
    ("SessionHandlerInterface", "destroy", "SessionHandlerInterface", true, false),
    ("SessionHandlerInterface", "gc", "SessionHandlerInterface", true, false),
    ("SessionUpdateTimestampHandlerInterface", "validateId", "SessionUpdateTimestampHandlerInterface", true, false),
    ("SessionUpdateTimestampHandlerInterface", "updateTimestamp", "SessionUpdateTimestampHandlerInterface", true, false),
    ("Stringable", "__toString", "Stringable", true, false),
    ("Throwable", "getMessage", "Throwable", true, false),
    ("Throwable", "getCode", "Throwable", true, false),
    ("Throwable", "getFile", "Throwable", true, false),
    ("Throwable", "getLine", "Throwable", true, false),
    ("Throwable", "getTrace", "Throwable", true, false),
    ("Throwable", "getPrevious", "Throwable", true, false),
    ("Throwable", "getTraceAsString", "Throwable", true, false),
    ("Throwable", "__toString", "Stringable", true, false),
];

/// the methods of an internal class or interface
fn builtin_methods(class: &str) -> Vec<FoundMethod> {
    let class = class.trim_start_matches('\\');
    BUILTIN_METHODS
        .iter()
        .filter(|(c, ..)| c.eq_ignore_ascii_case(class))
        .map(|(_, name, declaring, public, is_static)| FoundMethod {
            name: name.to_string(),
            declaring_class: declaring.to_string(),
            public: *public,
            // the only non-public method of the table, Exception::__clone(), is private
            private: !*public,
            is_static: *is_static,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_and_traits() {
        let src = r#"<?php
namespace A;
use B\T1;
abstract class C extends Base implements I {
    use T1, T2 { T1::x insteadof T2; T2::x as protected y; z as public; }
    const F = 'function nope';
    public static function &make() { $f = function inner() {}; return new class { function anon() {} }; }
    private function priv() {}
    abstract protected function abs();
    function plain() {}
}
interface I extends \Countable { public function i(); }
enum E: string { case X = 'x'; public function label() {} }
"#;
        let d = parse_declarations(src);
        assert_eq!(d.len(), 3);
        let c = &d[0];
        assert_eq!(c.name, "A\\C");
        assert_eq!(c.parent.as_deref(), Some("A\\Base"));
        assert_eq!(c.interfaces, vec!["A\\I"]);
        assert_eq!(c.traits, vec!["B\\T1", "A\\T2"]);
        assert_eq!(c.adaptations.len(), 3);
        let names: Vec<(&str, bool, bool)> = c.methods.iter().map(|m| (m.name.as_str(), m.public, m.is_static)).collect();
        assert_eq!(names, vec![("make", true, true), ("priv", false, false), ("abs", false, false), ("plain", true, false)]);
        assert_eq!(d[1].interfaces, vec!["Countable"]);
        assert_eq!(d[1].kind, Kind::Interface);
        let e: Vec<&str> = d[2].methods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(e, vec!["cases", "from", "tryFrom", "label"]);
    }

    #[test]
    fn declaring_classes_of_the_framework() {
        let f = find_method("SilverStripe\\Security\\Member", "write").unwrap();
        assert_eq!(f.declaring_class, "SilverStripe\\ORM\\DataObject");
        // a trait method is declared by the class using it
        let f = find_method("SilverStripe\\ORM\\DataObject", "config").unwrap();
        assert_eq!(f.declaring_class, "SilverStripe\\Model\\ModelData");
        assert!(method_exists("SilverStripe\\Security\\Member", "getName"));
        assert!(!method_exists("SilverStripe\\Security\\Member", "noSuchMethod"));
    }
}

#[cfg(test)]
mod compare {
    use super::*;

    /// every method (lower class, lower method, declaring class, public) of the manifest's classes,
    /// interfaces, traits and enums, as tools/… compares with PHP's ReflectionClass: REFLECT_OUT=file
    #[test]
    #[ignore]
    fn dump_methods() {
        let m = ClassManifest::inst();
        let mut names: Vec<String> = m.get_class_names();
        names.extend(m.get_interface_names().values().cloned());
        names.extend(m.get_trait_names().values().cloned());
        names.extend(m.get_enum_names().values().cloned());
        let mut rows = vec![];
        for c in names {
            for f in get_methods(&c) {
                rows.push(format!("{}\t{}\t{}\t{}", c.to_lowercase(), f.name.to_lowercase(), f.declaring_class, if f.public { 1 } else { 0 }));
            }
        }
        rows.sort();
        rows.dedup();
        std::fs::write(std::env::var("REFLECT_OUT").unwrap(), rows.join("\n") + "\n").unwrap();
    }
}
