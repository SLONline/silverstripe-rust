//! `SilverStripe\Config\Transformer\YamlTransformer` – loads YAML config files: splits them into
//! documents (header + content), drops documents whose Only/Except rules don't pass, sorts them by
//! their Before/After headers (ArraySort) and merges each document into the collection (Priority).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader};

use super::transformer_interface::TransformerInterface;
use crate::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;
use crate::merge_strategy::priority::Priority;
use crate::top_sort::ArraySort;
use crate::value::{ConfigValue, Key, PhpArray};

/// `YamlTransformer::BEFORE_FLAG`.
pub const BEFORE_FLAG: &str = "before";
/// `YamlTransformer::AFTER_FLAG`.
pub const AFTER_FLAG: &str = "after";
/// `YamlTransformer::ONLY_FLAG`.
pub const ONLY_FLAG: &str = "only";
/// `YamlTransformer::EXCEPT_FLAG`.
pub const EXCEPT_FLAG: &str = "except";

/// A rule of Only/Except: called with the value, or with the key and the value of a named parameter
pub type Rule = Box<dyn Fn(&ConfigValue, Option<&ConfigValue>) -> bool>;

/// One named YAML document
#[derive(Clone, Debug)]
pub struct YamlDocument {
    /// The file the document is in.
    pub filename: String,
    /// the header with lower-cased keys (`name` always set)
    pub header: PhpArray,
    /// The parsed document content.
    pub content: ConfigValue,
}

impl YamlDocument {
    /// The document name (the `name` header).
    pub fn name(&self) -> String {
        self.header.get_str("name").map(|v| v.to_php_string()).unwrap_or_default()
    }
}

/// `YamlTransformer`: loads YAML config files into a collection.
pub struct YamlTransformer {
    files: Vec<String>,
    base_directory: String,
    rules: HashMap<String, Rule>,
    ignore_rules: Vec<String>,
}

impl YamlTransformer {
    /// __construct($baseDir, $finder): the files of the finder, in its order
    pub fn new(base_dir: &str, files: Vec<String>) -> YamlTransformer {
        let mut seen = std::collections::HashSet::new();
        let files = files.into_iter().filter(|f| seen.insert(f.clone())).collect();
        YamlTransformer { files, base_directory: base_dir.to_string(), rules: HashMap::new(), ignore_rules: vec![] }
    }

    /// `Finder::create()->in($dirs)->files()->name('/\.(yml|yaml)$/')`: each directory recursively,
    /// entries in the order the file system lists them (RecursiveDirectoryIterator, SELF_FIRST)
    pub fn find_files(dirs: &[PathBuf]) -> Vec<String> {
        fn walk(dir: &Path, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.filter_map(|e| e.ok()) {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".yml") || name.ends_with(".yaml") {
                        out.push(p.to_string_lossy().into_owned());
                    }
                }
            }
        }
        let mut out = vec![];
        for d in dirs {
            walk(d, &mut out);
        }
        out
    }

    /// addRule($rule, $func)
    pub fn add_rule(&mut self, rule: &str, func: Rule) -> &mut Self {
        self.rules.insert(rule.to_lowercase(), func);
        self
    }

    fn has_rule(&self, rule: &str) -> bool {
        self.rules.contains_key(&rule.to_lowercase())
    }

    /// ignoreRule($rule)
    pub fn ignore_rule(&mut self, rule: &str) {
        let r = rule.to_lowercase();
        if !self.ignore_rules.contains(&r) {
            self.ignore_rules.push(r);
        }
    }

    fn is_rule_ignored(&self, rule: &str) -> bool {
        self.ignore_rules.contains(&rule.to_lowercase())
    }

    /// getNamedYamlDocuments()
    pub fn get_named_yaml_documents(&self) -> Result<Vec<YamlDocument>, String> {
        let mut documents: Vec<YamlDocument> = vec![];
        for (unique_key, filename, header, content) in self.split_yaml_documents_keyed() {
            let header = match parse_yaml(&header)? {
                ConfigValue::Array(a) => a.iter().map(|(k, v)| (lower_key(k), v.clone())).collect::<PhpArray>(),
                _ => PhpArray::new(),
            };
            let mut header = header;
            if !header.contains_key(&Key::Str("name".into())) {
                header.insert(Key::Str("name".into()), ConfigValue::Str(format!("anonymous-{unique_key}")));
            }
            let content = parse_yaml(&content)?;
            let doc = YamlDocument { filename, header, content };
            let name = doc.name();
            if let Some(other) = documents.iter().find(|d| d.name() == name) {
                return Err(format!("More than one YAML document exists named '{name}' in '{}' and '{}'", doc.filename, other.filename));
            }
            documents.push(doc);
        }
        Ok(documents)
    }

    /// splitYamlDocuments() keeps the key of the document a line was written to
    fn split_yaml_documents_keyed(&self) -> Vec<(usize, String, String, String)> {
        let mut documents: Vec<(usize, String, String, String)> = vec![];
        let mut key = 0usize;
        for file in &self.files {
            let src = std::fs::read_to_string(file).unwrap_or_default();
            let mut first_line = true;
            let mut header_ctx = false;
            for line in src.split('\n') {
                if line.is_empty() || line == "0" {
                    continue;
                }
                // `if (!isset($documents[$key]))` before the line is classified
                if !documents.iter().any(|d| d.0 == key) {
                    documents.push((key, file.clone(), String::new(), String::new()));
                }
                if (!header_ctx || first_line) && (line == "---" || line == "...") {
                    if line == "..." {
                        key += 1;
                        break;
                    }
                    header_ctx = true;
                    if !first_line {
                        key += 1;
                    }
                } else if header_ctx && line == "---" {
                    header_ctx = false;
                } else {
                    let doc = documents.iter_mut().find(|d| d.0 == key).expect("document");
                    let target = if header_ctx { &mut doc.2 } else { &mut doc.3 };
                    target.push_str(line);
                    target.push('\n');
                }
                first_line = false;
            }
            key += 1;
        }
        documents
    }

    /// calculateDependencies(): name => the names that must come first
    fn calculate_dependencies(&self, documents: &[YamlDocument]) -> Vec<(String, Vec<String>)> {
        let mut deps: Vec<(String, Vec<String>)> = vec![];
        fn entry<'a>(deps: &'a mut Vec<(String, Vec<String>)>, name: &str) -> &'a mut Vec<String> {
            let i = match deps.iter().position(|(n, _)| n == name) {
                Some(i) => i,
                None => {
                    deps.push((name.to_string(), vec![]));
                    deps.len() - 1
                }
            };
            &mut deps[i].1
        }
        for doc in documents {
            entry(&mut deps, &doc.name());
            for flag in [AFTER_FLAG, BEFORE_FLAG] {
                let Some(patterns) = doc.header.get_str(flag) else { continue };
                let patterns: Vec<String> = match patterns {
                    ConfigValue::Array(a) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
                    v => vec![v.to_php_string()],
                };
                for pattern in patterns {
                    for m in self.get_matching_documents(&pattern, documents, flag) {
                        let dep_name = m.name();
                        entry(&mut deps, &dep_name);
                        if flag == AFTER_FLAG {
                            entry(&mut deps, &doc.name()).push(dep_name);
                        } else {
                            entry(&mut deps, &dep_name).push(doc.name());
                        }
                    }
                }
            }
        }
        deps
    }

    /// getMatchingDocuments($pattern, $documents, $flag)
    fn get_matching_documents<'a>(&self, pattern: &str, documents: &'a [YamlDocument], flag: &str) -> Vec<&'a YamlDocument> {
        if let Some(d) = documents.iter().find(|d| d.name() == pattern) {
            return vec![d];
        }
        if let Some(name) = pattern.strip_prefix('#') {
            return documents.iter().filter(|d| d.name() == name).take(1).collect();
        }
        if pattern == "*" {
            return documents
                .iter()
                .filter(|d| match d.header.get_str(flag) {
                    None => true,
                    Some(v) if v.is_empty() => true,
                    Some(ConfigValue::Array(a)) => !a.iter().any(|(_, p)| p.to_php_string() == "*"),
                    Some(v) => v.to_php_string() != "*",
                })
                .collect();
        }
        let (pattern, document_name) = match pattern.find('#') {
            Some(i) => (&pattern[..i], Some(&pattern[i + 1..])),
            None => (pattern, None),
        };
        let parts: Vec<String> = pattern.trim_matches(['/', '\\']).split('*').map(regex::escape).collect();
        let re = format!(r"(^|[/\\]){}([./\\]|$)", parts.join(r"[^\.][a-zA-Z0-9\-_/\.]+"));
        let Ok(re) = regex::Regex::new(&re) else { return vec![] };
        documents
            .iter()
            .filter(|d| re.is_match(&self.make_relative(&d.filename)))
            .filter(|d| document_name.filter(|n| !n.is_empty()).is_none_or(|n| d.name() == n))
            .collect()
    }

    /// makeRelative($filename)
    fn make_relative(&self, filename: &str) -> String {
        match filename.strip_prefix(&self.base_directory) {
            Some(rest) => rest.trim_matches('/').to_string(),
            None => filename.trim_matches('/').to_string(),
        }
    }

    /// getSortedYamlDocuments()
    pub fn get_sorted_yaml_documents(&self) -> Result<Vec<YamlDocument>, String> {
        let documents = self.filter_by_only_and_except()?;
        let mut sorter = ArraySort::new();
        sorter.set(self.calculate_dependencies(&documents));
        let sorted = sorter.sort()?;
        Ok(sorted.iter().filter_map(|n| documents.iter().find(|d| d.name() == *n)).cloned().collect())
    }

    /// filterByOnlyAndExcept()
    fn filter_by_only_and_except(&self) -> Result<Vec<YamlDocument>, String> {
        let mut out = vec![];
        for doc in self.get_named_yaml_documents()? {
            if !self.test_rules(&doc.header, ONLY_FLAG)? {
                continue;
            }
            if self.test_rules(&doc.header, EXCEPT_FLAG)? {
                continue;
            }
            out.push(doc);
        }
        Ok(out)
    }

    /// testRules($header, $flag)
    fn test_rules(&self, header: &PhpArray, flag: &str) -> Result<bool, String> {
        let Some(rules) = header.get_str(flag) else { return Ok(flag == ONLY_FLAG) };
        let Some(rules) = rules.as_array() else { return Err(format!("'{flag}' statements must be an array")) };
        let mut err = None;
        let r = evaluate_conditions(rules, flag, &mut |rule, params| {
            let rule = rule.as_string();
            if self.is_rule_ignored(&rule) {
                return None;
            }
            match self.test_single_rule(&rule, params, flag) {
                Ok(b) => Some(b),
                Err(e) => {
                    err = Some(e);
                    Some(false)
                }
            }
        });
        match err {
            Some(e) => Err(e),
            None => Ok(r),
        }
    }

    /// testSingleRule($rule, $params, $flag)
    fn test_single_rule(&self, rule: &str, params: &ConfigValue, flag: &str) -> Result<bool, String> {
        let rule = rule.to_lowercase();
        if !self.has_rule(&rule) {
            return Err(format!("Rule '{rule}' doesn't exist."));
        }
        let callback = &self.rules[&rule];
        let params = match params {
            ConfigValue::Array(a) => a.clone(),
            v => [(Key::Int(0), v.clone())].into_iter().collect(),
        };
        Ok(evaluate_conditions(&params, flag, &mut |key, value| {
            Some(match key {
                // is_numeric($key)
                Key::Int(_) => callback(value, None),
                Key::Str(s) if s.trim_start().parse::<f64>().is_ok() => callback(value, None),
                Key::Str(s) => callback(&ConfigValue::Str(s.clone()), Some(value)),
            })
        }))
    }
}

/// evaluateConditions($source, $flag, $condition): None results are skipped
fn evaluate_conditions(source: &PhpArray, flag: &str, condition: &mut dyn FnMut(&Key, &ConfigValue) -> Option<bool>) -> bool {
    for (key, value) in source.iter() {
        let Some(result) = condition(key, value) else { continue };
        if flag == ONLY_FLAG && !result {
            return false;
        }
        if flag == EXCEPT_FLAG && result {
            return true;
        }
    }
    flag == ONLY_FLAG
}

/// array_change_key_case(CASE_LOWER)
fn lower_key(k: &Key) -> Key {
    match k {
        Key::Str(s) => Key::Str(s.to_lowercase()),
        k => k.clone(),
    }
}

impl TransformerInterface for YamlTransformer {
    /// transform(): each sorted document's content merged with its header as metadata
    fn transform(&mut self, collection: &mut dyn MutableConfigCollectionInterface) {
        let documents = match self.get_sorted_yaml_documents() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("YamlTransformer: {e}");
                return;
            }
        };
        for doc in documents {
            if doc.content.is_empty() {
                continue;
            }
            let mut metadata = doc.header.clone();
            metadata.insert(Key::Str("transformer".into()), ConfigValue::Str("SilverStripe\\Config\\Transformer\\YamlTransformer".into()));
            metadata.insert(Key::Str("filename".into()), ConfigValue::Str(doc.filename.clone()));
            let items = match &doc.content {
                ConfigValue::Array(a) => a.iter().map(|(k, v)| (k.clone(), v.clone(), metadata.clone())).collect(),
                // a scalar document (`foreach` over a non-array does nothing)
                _ => vec![],
            };
            Priority::merge(items, collection);
        }
    }
}

/// Symfony Yaml::parse(): the document as a PHP value (an empty document is null)
pub fn parse_yaml(src: &str) -> Result<ConfigValue, String> {
    if src.trim().is_empty() {
        return Ok(ConfigValue::Null);
    }
    let docs = YamlLoader::load_from_str(src).map_err(|e| e.to_string())?;
    Ok(docs.first().map(yaml_value).unwrap_or(ConfigValue::Null))
}

fn yaml_value(y: &Yaml) -> ConfigValue {
    match y {
        Yaml::Real(s) => s.parse::<f64>().map(ConfigValue::Float).unwrap_or_else(|_| ConfigValue::Str(s.clone())),
        Yaml::Integer(i) => ConfigValue::Int(*i),
        Yaml::String(s) => ConfigValue::Str(s.clone()),
        Yaml::Boolean(b) => ConfigValue::Bool(*b),
        Yaml::Array(a) => ConfigValue::Array(a.iter().enumerate().map(|(i, v)| (Key::Int(i as i64), yaml_value(v))).collect()),
        Yaml::Hash(h) => ConfigValue::Array(h.iter().map(|(k, v)| (yaml_key(k), yaml_value(v))).collect()),
        Yaml::Alias(_) | Yaml::Null | Yaml::BadValue => ConfigValue::Null,
    }
}

/// a mapping key as PHP stores it
fn yaml_key(k: &Yaml) -> Key {
    match k {
        Yaml::Integer(i) => Key::Int(*i),
        Yaml::Boolean(b) => Key::Int(*b as i64),
        Yaml::Real(s) => s.parse::<f64>().map(|f| Key::Int(f as i64)).unwrap_or_else(|_| Key::from_str_key(s)),
        Yaml::String(s) => Key::from_str_key(s),
        _ => Key::Str(String::new()),
    }
}
