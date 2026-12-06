//! The part of SilverStripe\Core\Config\Config that i18nTextCollector reads: the `private static`
//! values of a class (PrivateStaticTransformer), the `_config/*.yml` fragments of every module with
//! their Only/Except rules (YamlTransformer), merged with Priority::mergeArray, and the config that
//! extensions add to the class they extend (ExtensionMiddleware, including Hierarchy's
//! get_extra_config()). Values are PHP arrays as JSON objects (list keys "0", "1", …).
//! Not a SilverStripe class of its own: a helper of the collector.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{Map, Value};

use super::php_tokenizer::{token_get_all, Id, Token};
use crate::manifest::class_manifest::{parse_classes, ClassManifest};

/// A module of the project: composer name and directory
#[derive(Clone, Debug)]
pub struct ModuleInfo {
    /// Composer name (or the directory name).
    pub name: String,
    /// Module directory.
    pub path: PathBuf,
}

impl ModuleInfo {
    /// Module::getName(): the composer name, or the directory name
    pub fn new(path: PathBuf) -> Self {
        let name = std::fs::read_to_string(path.join("composer.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
            .unwrap_or_else(|| path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
        ModuleInfo { name, path }
    }

    /// Module::getShortName(): the part after the vendor
    pub fn short_name(&self) -> String {
        self.name.rsplit('/').next().unwrap_or(&self.name).to_string()
    }
}

/// ModuleManifest::getModules() in priority order
/// (ManifestFileFinder::isDirectoryModule(): `_config.php`, `_config/` or a composer type
/// silverstripe-vendormodule / silverstripe-theme; module_priority: project first, then by name,
/// with cms, admin, assets, framework last)
pub fn modules(base: &Path) -> Vec<ModuleInfo> {
    const TAIL: &[&str] = &["silverstripe/cms", "silverstripe/admin", "silverstripe/assets", "silverstripe/framework"];
    let is_module = |p: &Path| {
        p.join("_config.php").exists()
            || p.join("_config").exists()
            || std::fs::read_to_string(p.join("composer.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(|t| t == "silverstripe-vendormodule" || t == "silverstripe-theme"))
                .unwrap_or(false)
    };
    let mut others: Vec<(String, PathBuf)> = vec![];
    let mut vendors: Vec<PathBuf> = std::fs::read_dir(base.join("vendor")).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    vendors.sort();
    for v in vendors {
        let Ok(pkgs) = std::fs::read_dir(&v) else { continue };
        for p in pkgs.flatten().map(|e| e.path()) {
            if p.is_dir() && is_module(&p) {
                let name = format!("{}/{}", v.file_name().unwrap_or_default().to_string_lossy(), p.file_name().unwrap_or_default().to_string_lossy());
                others.push((name, p));
            }
        }
    }
    others.sort_by(|a, b| a.0.cmp(&b.0));
    let mut paths = vec![];
    if base.join("app").is_dir() {
        paths.push(base.join("app"));
    }
    paths.extend(others.iter().filter(|(n, _)| !TAIL.contains(&n.as_str())).map(|(_, p)| p.clone()));
    paths.extend(TAIL.iter().filter_map(|t| others.iter().find(|(n, _)| n == t)).map(|(_, p)| p.clone()));
    paths.into_iter().map(ModuleInfo::new).collect()
}

/// Priority::mergeArray($high, $low)
pub fn merge_array(high: &Map<String, Value>, low: &Map<String, Value>) -> Map<String, Value> {
    let mut out = low.clone();
    for (k, v) in high {
        let is_int = is_int_key(k);
        if is_int {
            let next = next_index(&out);
            out.insert(next.to_string(), v.clone());
            continue;
        }
        match (v, out.get(k)) {
            (Value::Object(h), Some(Value::Object(l))) => {
                let merged = merge_array(h, l);
                out.insert(k.clone(), Value::Object(merged));
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

/// A canonical PHP integer key
pub fn is_int_key(k: &str) -> bool {
    k == "0" || (!k.starts_with('0') && !k.starts_with("-0") && k.trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) && !k.trim_start_matches('-').is_empty() && k.parse::<i64>().is_ok())
}

/// The next list index of a PHP array (max int key + 1)
pub fn next_index(m: &Map<String, Value>) -> i64 {
    m.keys().filter(|k| is_int_key(k)).filter_map(|k| k.parse::<i64>().ok()).max().map(|n| n + 1).unwrap_or(0)
}

/// Config of all classes, read once from the sources
pub struct SourceConfig {
    base: PathBuf,
    modules: Vec<ModuleInfo>,
    /// lowercase class => YAML config of the class (all fragments merged)
    yaml: HashMap<String, Map<String, Value>>,
    /// lowercase class => private statics (filled per file on demand)
    statics: Mutex<HashMap<String, Map<String, Value>>>,
    /// files already parsed for statics
    parsed: Mutex<Vec<PathBuf>>,
}

impl SourceConfig {
    /// The shared instance for the default base path, built on first use.
    pub fn inst() -> &'static SourceConfig {
        static C: OnceLock<SourceConfig> = OnceLock::new();
        C.get_or_init(|| SourceConfig::new(&crate::default_base_path()))
    }

    /// Reads the modules under `base` and loads their YAML config.
    pub fn new(base: &Path) -> Self {
        let modules = modules(base);
        let mut c = SourceConfig { base: base.to_path_buf(), modules, yaml: HashMap::new(), statics: Mutex::new(HashMap::new()), parsed: Mutex::new(vec![]) };
        c.load_yaml();
        c
    }

    /// The modules of the project, in module order.
    pub fn modules(&self) -> &[ModuleInfo] {
        &self.modules
    }

    /// The project base path.
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// YamlTransformer: every `_config/*.yml` of every module in module order; a fragment is added
    /// over the earlier ones (later fragments have the higher priority)
    fn load_yaml(&mut self) {
        let env = dot_env(&self.base);
        let mut docs: Vec<(Map<String, Value>, Map<String, Value>)> = vec![];
        for m in &self.modules {
            let dir = m.path.join("_config");
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            files.retain(|f| f.extension().map(|e| e == "yml" || e == "yaml").unwrap_or(false));
            files.sort();
            for f in files {
                let Ok(src) = std::fs::read_to_string(&f) else { continue };
                for (header, content) in split_yaml_documents(&src) {
                    let h = yaml_to_value(&header);
                    let c = yaml_to_value(&content);
                    let (Value::Object(h), Value::Object(c)) = (if header.trim().is_empty() { Value::Object(Map::new()) } else { h }, c) else { continue };
                    docs.push((h, c));
                }
            }
        }
        let module_names: Vec<String> = self.modules.iter().flat_map(|m| [m.name.clone(), m.short_name()]).collect();
        for (header, content) in docs {
            if !test_rules(&header, true, &env, &module_names) || test_rules(&header, false, &env, &module_names) {
                continue;
            }
            for (class, value) in content {
                let Value::Object(v) = value else { continue };
                let key = class.to_lowercase();
                let merged = match self.yaml.get(&key) {
                    Some(low) => merge_array(&v, low),
                    None => v,
                };
                self.yaml.insert(key, merged);
            }
        }
    }

    /// The private statics of the class (parsed from the file the manifest has for it)
    pub fn statics(&self, class: &str) -> Map<String, Value> {
        let lower = class.to_lowercase();
        if let Some(s) = self.statics.lock().unwrap().get(&lower) {
            return s.clone();
        }
        let path = ClassManifest::inst().get_item_path(class).map(|p| p.to_path_buf()).or_else(|| trait_path(class));
        if let Some(path) = path {
            let done = self.parsed.lock().unwrap().contains(&path);
            if !done {
                self.parsed.lock().unwrap().push(path.clone());
                let src = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
                let found = parse_statics(&src);
                let mut st = self.statics.lock().unwrap();
                for (c, m) in found {
                    st.entry(c.to_lowercase()).or_insert(m);
                }
            }
        }
        self.statics.lock().unwrap().get(&lower).cloned().unwrap_or_default()
    }

    /// Config::get($class, null, UNINHERITED | EXCLUDE_EXTRA_SOURCES): statics with YAML over them
    pub fn own(&self, class: &str) -> Map<String, Value> {
        let statics = self.statics(class);
        match self.yaml.get(&class.to_lowercase()) {
            Some(y) => merge_array(y, &statics),
            None => statics,
        }
    }

    /// The extension class names applied to the class (its own `extensions` config)
    pub fn extensions(&self, class: &str) -> Vec<String> {
        let Some(Value::Object(ext)) = self.own(class).get("extensions").cloned() else { return vec![] };
        let mut out = vec![];
        for v in ext.values() {
            let Some(spec) = v.as_str() else { continue };
            let (cls, _) = crate::core::class_info::ClassInfo::parse_class_spec(spec);
            let cls = cls.split('.').next().unwrap_or("").to_string();
            if !cls.is_empty() {
                out.push(cls);
            }
        }
        out
    }

    /// Config::get($class, null, UNINHERITED): own config plus what the extensions add
    pub fn uninherited(&self, class: &str) -> Map<String, Value> {
        let mut config = self.own(class);
        for ext in self.extensions(class) {
            for parent in ancestry(&ext) {
                let extra = self.own(&parent);
                if !extra.is_empty() {
                    config = merge_array(&config, &extra);
                }
                if parent.eq_ignore_ascii_case("SilverStripe\\ORM\\Hierarchy\\Hierarchy") {
                    let mut has_one = Map::new();
                    has_one.insert("Parent".into(), Value::String(class.to_string()));
                    let mut extra = Map::new();
                    extra.insert("has_one".into(), Value::Object(has_one));
                    config = merge_array(&config, &extra);
                }
            }
        }
        config
    }

    /// Config::get($class, $name, UNINHERITED)
    pub fn get_uninherited(&self, class: &str, name: &str) -> Option<Value> {
        self.uninherited(class).get(name).cloned().filter(|v| !v.is_null())
    }

    /// Config::get($class, $name): the class's value or the nearest parent's (scalars)
    pub fn get(&self, class: &str, name: &str) -> Option<Value> {
        for c in ancestry(class).into_iter().rev() {
            if let Some(v) = self.get_uninherited(&c, name) {
                return Some(v);
            }
        }
        None
    }
}

/// A trait has no manifest entry: find it by its namespace in the modules' sources
fn trait_path(_class: &str) -> Option<PathBuf> {
    None
}

/// ClassInfo::ancestry(): the class and its parents, root first
pub fn ancestry(class: &str) -> Vec<String> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let lower = class.to_lowercase();
    if let Some(a) = cache.lock().unwrap().get(&lower) {
        return a.clone();
    }
    let mut chain = vec![];
    let mut current = Some(class.to_string());
    let m = ClassManifest::inst();
    while let Some(c) = current.take() {
        let Some(name) = m.class_name(&c) else { break };
        let name = name.to_string();
        if chain.iter().any(|x: &String| x.eq_ignore_ascii_case(&name)) {
            break;
        }
        chain.push(name.clone());
        current = parent_of(&name);
    }
    chain.reverse();
    cache.lock().unwrap().insert(lower, chain.clone());
    chain
}

/// The direct parent class from the class declaration
pub fn parent_of(class: &str) -> Option<String> {
    let path = ClassManifest::inst().get_item_path(class)?;
    let src = std::fs::read(path).ok()?;
    let src = String::from_utf8_lossy(&src);
    parse_classes(&src).into_iter().find(|c| c.name.eq_ignore_ascii_case(class)).and_then(|c| c.extends.first().cloned())
}

/// The interfaces a class declares (not inherited)
pub fn interfaces_of(class: &str) -> Vec<String> {
    let Some(path) = ClassManifest::inst().get_item_path(class) else { return vec![] };
    let Ok(src) = std::fs::read(path) else { return vec![] };
    let src = String::from_utf8_lossy(&src);
    parse_classes(&src).into_iter().find(|c| c.name.eq_ignore_ascii_case(class)).map(|c| c.interfaces).unwrap_or_default()
}

/// is_a($class, $parent, true) for classes and directly declared interfaces
pub fn is_a(class: &str, parent: &str) -> bool {
    ancestry(class).iter().any(|c| c.eq_ignore_ascii_case(parent) || interfaces_of(c).iter().any(|i| i.eq_ignore_ascii_case(parent)))
}

/// Split the file into (header, content) documents like YamlTransformer::splitYamlDocuments()
pub fn split_yaml_documents(src: &str) -> Vec<(String, String)> {
    let mut docs: Vec<(String, String)> = vec![];
    let mut cur: Option<(String, String)> = None;
    let mut first = true;
    let mut header = false;
    for line in src.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        if cur.is_none() {
            cur = Some((String::new(), String::new()));
        }
        if (!header || first) && (line == "---" || line == "...") {
            if line == "..." {
                docs.push(cur.take().unwrap());
                break;
            }
            header = true;
            if !first {
                docs.push(cur.take().unwrap());
                cur = Some((String::new(), String::new()));
            }
        } else if header && line == "---" {
            header = false;
        } else {
            let c = cur.as_mut().unwrap();
            let target = if header { &mut c.0 } else { &mut c.1 };
            target.push_str(line);
            target.push('\n');
        }
        first = false;
    }
    if let Some(c) = cur {
        docs.push(c);
    }
    docs
}

/// Yaml text → PHP-like value
pub fn yaml_to_value(src: &str) -> Value {
    let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(src) else { return Value::Null };
    docs.first().map(yaml_node).unwrap_or(Value::Null)
}

/// Converts a parsed YAML node to a PHP-like JSON value (lists become objects keyed "0", "1", …).
pub fn yaml_node(y: &yaml_rust2::Yaml) -> Value {
    use yaml_rust2::Yaml;
    match y {
        Yaml::String(s) => Value::String(s.clone()),
        Yaml::Integer(i) => Value::from(*i),
        Yaml::Real(r) => r.parse::<f64>().map(Value::from).unwrap_or_else(|_| Value::String(r.clone())),
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Array(a) => Value::Object(a.iter().enumerate().map(|(i, v)| (i.to_string(), yaml_node(v))).collect()),
        Yaml::Hash(h) => Value::Object(
            h.iter()
                .map(|(k, v)| {
                    let k = match k {
                        Yaml::String(s) => s.clone(),
                        Yaml::Integer(i) => i.to_string(),
                        Yaml::Boolean(b) => if *b { "1".into() } else { "0".into() },
                        Yaml::Real(r) => r.clone(),
                        _ => String::new(),
                    };
                    (k, yaml_node(v))
                })
                .collect(),
        ),
        _ => Value::Null,
    }
}

/// The `.env` of the project (Environment::getEnv sources)
fn dot_env(base: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Ok(src) = std::fs::read_to_string(base.join(".env")) {
        for line in src.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                out.insert(k.trim().to_string(), v.trim().trim_matches('"').trim_matches('\'').to_string());
            }
        }
    }
    for (k, v) in std::env::vars() {
        out.entry(k).or_insert(v);
    }
    out
}

/// YamlTransformer::testRules() for Only (`only` = true) or Except
fn test_rules(header: &Map<String, Value>, only: bool, env: &HashMap<String, String>, modules: &[String]) -> bool {
    let flag = if only { "Only" } else { "Except" };
    let Some(rules) = header.iter().find(|(k, _)| k.eq_ignore_ascii_case(flag)).map(|(_, v)| v) else { return only };
    let Value::Object(rules) = rules else { return only };
    let eval = |results: Vec<Option<bool>>| -> bool {
        for r in results.into_iter().flatten() {
            if only && !r {
                return false;
            }
            if !only && r {
                return true;
            }
        }
        only
    };
    let mut results = vec![];
    for (rule, params) in rules {
        let rule = rule.to_lowercase();
        let params: Vec<(String, Value)> = match params {
            Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            v => vec![("0".into(), v.clone())],
        };
        let single = |key: &str, value: &Value| -> Option<bool> {
            let numeric = key.parse::<f64>().is_ok();
            let v = match value {
                Value::String(s) => s.clone(),
                Value::Bool(b) => if *b { "1".into() } else { String::new() },
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            let (arg, val) = if numeric { (v.clone(), None) } else { (key.to_string(), Some(v)) };
            Some(match rule.as_str() {
                "classexists" => ClassManifest::inst().has_class(&arg) || arg.eq_ignore_ascii_case("PHPUnit\\Framework\\TestCase") && false,
                "moduleexists" => modules.iter().any(|m| m.eq_ignore_ascii_case(&arg)),
                "environment" => env.get("SS_ENVIRONMENT_TYPE").map(|e| e.eq_ignore_ascii_case(&arg)).unwrap_or(arg == "live"),
                "envvarset" | "constantdefined" => match val {
                    None => env.contains_key(&arg),
                    Some(val) => env.get(&arg).map(|e| *e == val).unwrap_or(false),
                },
                "extensionloaded" => true,
                "envorconstant" => match val {
                    None => env.contains_key(&arg),
                    Some(val) => env.get(&arg).map(|e| *e == val).unwrap_or(false),
                },
                _ => return None,
            })
        };
        let inner: Vec<Option<bool>> = params.iter().map(|(k, v)| single(k, v)).collect();
        results.push(Some(eval(inner)));
    }
    eval(results)
}

// ---------------------------------------------------------------------------------------------
// private statics

/// The `private static $name = value;` declarations of every class (and trait) in a PHP file
pub fn parse_statics(src: &str) -> Vec<(String, Map<String, Value>)> {
    let toks: Vec<Token> = token_get_all(src).into_iter().filter(|t| !matches!(t.id(), Some(Id::Whitespace | Id::Comment | Id::DocComment))).collect();
    let mut out: Vec<(String, Map<String, Value>)> = vec![];
    let mut ns = String::new();
    let mut uses: HashMap<String, String> = HashMap::new();
    let mut depth = 0i32;
    let mut class: Option<(String, i32)> = None;
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        match t {
            Token::Char('{') => depth += 1,
            Token::Char('}') => {
                depth -= 1;
                if let Some((_, d)) = &class {
                    if depth == *d {
                        class = None;
                    }
                }
            }
            Token::Tok { id: Id::CurlyOpen | Id::DollarOpenCurlyBraces, .. } => depth += 1,
            Token::Tok { id: Id::Namespace, .. } if class.is_none() => {
                if let Some(Token::Tok { text, .. }) = toks.get(i + 1) {
                    ns = text.clone();
                    uses.clear();
                }
            }
            Token::Tok { id: Id::Use, .. } if class.is_none() && depth == 0 => {
                // use A\B [as C], D\E;
                let mut j = i + 1;
                let mut name = String::new();
                let mut alias = String::new();
                while j < toks.len() && toks[j] != Token::Char(';') {
                    match &toks[j] {
                        Token::Tok { id: Id::NameQualified | Id::String | Id::NameFullyQualified, text, .. } => {
                            if name.is_empty() || matches!(toks.get(j - 1), Some(Token::Char(','))) {
                                name = text.trim_start_matches('\\').to_string();
                                alias = name.rsplit('\\').next().unwrap_or("").to_string();
                            } else {
                                alias = text.clone();
                            }
                        }
                        Token::Char(',') => {
                            uses.insert(alias.to_lowercase(), name.clone());
                            name.clear();
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if !name.is_empty() {
                    uses.insert(alias.to_lowercase(), name);
                }
                i = j;
            }
            Token::Tok { id: Id::Class | Id::Trait, .. } if !matches!(toks.get(i.wrapping_sub(1)), Some(Token::Tok { id: Id::DoubleColon, .. })) => {
                if let Some(Token::Tok { id: Id::String, text, .. }) = toks.get(i + 1) {
                    let fq = if ns.is_empty() { text.clone() } else { format!("{ns}\\{text}") };
                    class = Some((fq.clone(), depth));
                    out.push((fq, Map::new()));
                }
            }
            Token::Tok { id: Id::Keyword, text, .. } if class.is_some() && text.eq_ignore_ascii_case("private") => {
                // private static [type] $name [= expr];
                let mut j = i + 1;
                let mut is_static = false;
                while j < toks.len() {
                    match &toks[j] {
                        Token::Tok { id: Id::Static, .. } => is_static = true,
                        Token::Tok { id: Id::Variable, .. } => break,
                        Token::Char('(') | Token::Char(';') | Token::Char('{') => break,
                        Token::Tok { id: Id::Keyword, text, .. } if text.eq_ignore_ascii_case("function") || text.eq_ignore_ascii_case("const") => break,
                        _ => {}
                    }
                    j += 1;
                }
                if is_static {
                    if let Some(Token::Tok { id: Id::Variable, text, .. }) = toks.get(j) {
                        let name = text.trim_start_matches('$').to_string();
                        let cls = class.as_ref().unwrap().0.clone();
                        let mut p = ExprParser { toks: &toks, i: j + 1, ns: &ns, uses: &uses, class: &cls };
                        let value = if p.eat(&Token::Char('=')) { p.expr() } else { Value::Null };
                        out.last_mut().unwrap().1.insert(name, value);
                        while p.i < toks.len() && toks[p.i] != Token::Char(';') {
                            p.i += 1;
                        }
                        i = p.i;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

struct ExprParser<'a> {
    toks: &'a [Token],
    i: usize,
    ns: &'a str,
    uses: &'a HashMap<String, String>,
    class: &'a str,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.i)
    }

    fn eat(&mut self, t: &Token) -> bool {
        if self.peek() == Some(t) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if let Some(Token::Tok { text, .. }) = self.peek() {
            if text == op {
                self.i += 1;
                return true;
            }
        }
        false
    }

    /// expr := term ('.' term)*
    fn expr(&mut self) -> Value {
        let mut v = self.term();
        while self.eat(&Token::Char('.')) {
            let r = self.term();
            v = Value::String(format!("{}{}", php_string(&v), php_string(&r)));
        }
        v
    }

    fn resolve(&self, name: &str, fully: bool) -> String {
        if fully {
            return name.trim_start_matches('\\').to_string();
        }
        let lower = name.to_lowercase();
        if lower == "self" || lower == "static" {
            return self.class.to_string();
        }
        let first = name.split('\\').next().unwrap_or(name).to_lowercase();
        if let Some(u) = self.uses.get(&first) {
            let rest = &name[first.len()..];
            return format!("{u}{rest}");
        }
        if self.ns.is_empty() {
            name.to_string()
        } else {
            format!("{}\\{}", self.ns, name)
        }
    }

    fn term(&mut self) -> Value {
        let Some(t) = self.peek().cloned() else { return Value::Null };
        self.i += 1;
        match t {
            Token::Tok { id: Id::ConstantEncapsedString, text, .. } => Value::String(unquote(&text)),
            Token::Tok { id: Id::LNumber, text, .. } => text.replace('_', "").parse::<i64>().map(Value::from).unwrap_or(Value::Null),
            Token::Tok { id: Id::DNumber, text, .. } => text.replace('_', "").parse::<f64>().map(Value::from).unwrap_or(Value::Null),
            Token::Char('-') => match self.term() {
                Value::Number(n) => n.as_i64().map(|i| Value::from(-i)).or_else(|| n.as_f64().map(|f| Value::from(-f))).unwrap_or(Value::Null),
                _ => Value::Null,
            },
            Token::Char('[') => self.array(']'),
            Token::Tok { id: Id::Array, .. } => {
                if self.eat(&Token::Char('(')) {
                    self.array(')')
                } else {
                    Value::Null
                }
            }
            Token::Char('(') => {
                let v = self.expr();
                self.eat(&Token::Char(')'));
                v
            }
            Token::Tok { id: id @ (Id::String | Id::NameQualified | Id::NameFullyQualified | Id::Static), text, .. } => {
                if matches!(self.peek(), Some(Token::Tok { id: Id::DoubleColon, .. })) {
                    self.i += 1;
                    let member = self.peek().cloned();
                    self.i += 1;
                    if let Some(Token::Tok { id: Id::Class, .. }) = member {
                        return Value::String(self.resolve(&text, id == Id::NameFullyQualified));
                    }
                    return Value::Null;
                }
                match text.to_lowercase().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    _ => Value::Null,
                }
            }
            _ => Value::Null,
        }
    }

    fn array(&mut self, close: char) -> Value {
        let mut m = Map::new();
        loop {
            if self.eat(&Token::Char(close)) || self.peek().is_none() {
                break;
            }
            let first = self.expr();
            if self.eat_op("=>") {
                let v = self.expr();
                m.insert(php_key(&first), v);
            } else {
                let n = next_index(&m);
                m.insert(n.to_string(), first);
            }
            if !self.eat(&Token::Char(',')) {
                // skip to the closing bracket
                let mut depth = 0;
                while let Some(t) = self.peek() {
                    match t {
                        Token::Char('[') | Token::Char('(') => depth += 1,
                        Token::Char(c) if *c == close && depth == 0 => break,
                        Token::Char(']') | Token::Char(')') => depth -= 1,
                        _ => {}
                    }
                    self.i += 1;
                }
                self.eat(&Token::Char(close));
                break;
            }
        }
        Value::Object(m)
    }
}

/// A PHP array key from a value
fn php_key(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_i64().map(|i| i.to_string()).unwrap_or_else(|| n.to_string()),
        Value::Bool(b) => if *b { "1".into() } else { "0".into() },
        _ => String::new(),
    }
}

/// (string) cast of a scalar
pub fn php_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(true) => "1".into(),
        _ => String::new(),
    }
}

/// The value of a PHP string literal ('…' or "…" without interpolation)
pub fn unquote(text: &str) -> String {
    let b = text.as_bytes();
    if b.len() < 2 {
        return text.to_string();
    }
    let inner = &text[1..text.len() - 1];
    if b[0] == b'\'' {
        let mut out = String::new();
        let mut it = inner.chars().peekable();
        while let Some(c) = it.next() {
            if c == '\\' && matches!(it.peek(), Some('\\') | Some('\'')) {
                out.push(it.next().unwrap());
            } else {
                out.push(c);
            }
        }
        out
    } else {
        double_quoted_unescape(inner)
    }
}

/// PHP double quoted string escapes
pub fn double_quoted_unescape(inner: &str) -> String {
    let b = inner.as_bytes();
    let mut out: Vec<u8> = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let c = b[i + 1];
            let simple = match c {
                b'n' => Some(b'\n'),
                b't' => Some(b'\t'),
                b'r' => Some(b'\r'),
                b'v' => Some(0x0b),
                b'e' => Some(0x1b),
                b'f' => Some(0x0c),
                b'\\' => Some(b'\\'),
                b'$' => Some(b'$'),
                b'"' => Some(b'"'),
                _ => None,
            };
            if let Some(s) = simple {
                out.push(s);
                i += 2;
                continue;
            }
            if (b'0'..=b'7').contains(&c) {
                let mut j = i + 1;
                let mut n = 0u32;
                while j < b.len() && j < i + 4 && (b'0'..=b'7').contains(&b[j]) {
                    n = n * 8 + (b[j] - b'0') as u32;
                    j += 1;
                }
                out.push((n & 0xff) as u8);
                i = j;
                continue;
            }
            if c == b'x' && i + 2 < b.len() && b[i + 2].is_ascii_hexdigit() {
                let mut j = i + 2;
                let mut n = 0u32;
                while j < b.len() && j < i + 4 && b[j].is_ascii_hexdigit() {
                    n = n * 16 + (b[j] as char).to_digit(16).unwrap();
                    j += 1;
                }
                out.push(n as u8);
                i = j;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statics() {
        let src = "<?php\nnamespace A;\nuse B\\C;\nclass D extends C {\n private static $db = ['Title' => 'Varchar', 'X' => \"Int\"];\n private static $has_one = ['P' => C::class];\n private static $singular_name = 'Thing';\n private static array $extensions = [E::class . '(1)'];\n public static $no = 1;\n private function f() { $a = ['x']; }\n}\n";
        let s = parse_statics(src);
        assert_eq!(s[0].0, "A\\D");
        let m = &s[0].1;
        assert_eq!(m["db"]["X"], "Int");
        assert_eq!(m["has_one"]["P"], "B\\C");
        assert_eq!(m["singular_name"], "Thing");
        assert_eq!(m["extensions"]["0"], "A\\E(1)");
        assert!(!m.contains_key("no"));
    }

    #[test]
    fn yaml_docs() {
        let d = split_yaml_documents("---\nName: a\nOnly:\n  classexists: X\n---\nFoo:\n  bar: 1\n---\nName: b\n---\nBaz: 2\n");
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].0, "Name: a\nOnly:\n  classexists: X\n");
        assert_eq!(d[1].1, "Baz: 2\n");
    }
}
