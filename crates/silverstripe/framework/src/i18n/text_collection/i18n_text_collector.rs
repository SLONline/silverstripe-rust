//! SilverStripe\i18n\TextCollection\i18nTextCollector – collects the translatable strings of every
//! module (`_t()` calls in PHP code and templates, `<%t %>` blocks, ORM field labels and
//! i18nEntityProvider classes) into each module's `lang/{locale}.yml` master table.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::parser::Parser;
use super::php_tokenizer::{token_get_all, Id, Token};
use super::source_config::{ancestry, is_a, modules, ModuleInfo, SourceConfig};
use crate::i18n::messages::reader::Reader;
use crate::i18n::messages::writer::Writer;
use crate::i18n::messages::yaml_reader::YamlReader;
use crate::i18n::messages::yaml_writer::YamlWriter;
use crate::manifest::class_manifest::{parse_classes, ClassManifest};

/// i18nTextCollector::THEME_PREFIX
pub const THEME_PREFIX: &str = "themes:";

/// i18n.default_plurals
pub const DEFAULT_PLURALS: &[&str] = &["one", "other"];

/// i18n.plurals
pub const PLURALS: &[&str] = &["zero", "one", "two", "few", "many", "other"];

/// i18n::parse_plurals()
pub fn parse_plurals(string: &str) -> Vec<(String, Value)> {
    if string.contains('|') && string.contains("{count}") {
        let values: Vec<&str> = string.split('|').collect();
        if values.len() == DEFAULT_PLURALS.len() {
            return DEFAULT_PLURALS.iter().zip(values).map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect();
        }
    }
    vec![]
}

/// ksort(): PHP 8 key order (numeric keys by value, otherwise byte order)
pub fn ksort(m: &mut Map<String, Value>) {
    let mut entries: Vec<(String, Value)> = std::mem::take(m).into_iter().collect();
    entries.sort_by(|a, b| php_key_cmp(&a.0, &b.0));
    m.extend(entries);
}

fn php_key_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let na = super::source_config::is_int_key(a).then(|| a.parse::<i64>().ok()).flatten();
    let nb = super::source_config::is_int_key(b).then(|| b.parse::<i64>().ok()).flatten();
    match (na, nb) {
        (Some(x), Some(y)) => x.cmp(&y),
        // int vs non-numeric string: the int is compared as a string
        _ => a.as_bytes().cmp(b.as_bytes()),
    }
}

/// array_merge() of string-keyed arrays: later keys overwrite in place, new keys are appended
pub fn array_merge(into: &mut Map<String, Value>, from: Map<String, Value>) {
    for (k, v) in from {
        into.insert(k, v);
    }
}

/// array_merge_recursive() of two entity tables
fn array_merge_recursive(a: Map<String, Value>, b: Map<String, Value>) -> Map<String, Value> {
    let mut out = a;
    for (k, v) in b {
        match out.get_mut(&k) {
            Some(existing) => {
                let mut list = match existing.take() {
                    Value::Object(m) => m,
                    other => {
                        let mut m = Map::new();
                        m.insert("0".into(), other);
                        m
                    }
                };
                match v {
                    Value::Object(m) => {
                        let merged = array_merge_recursive(list, m);
                        list = merged;
                    }
                    other => {
                        let n = super::source_config::next_index(&list);
                        list.insert(n.to_string(), other);
                    }
                }
                *existing = Value::Object(list);
            }
            None => {
                out.insert(k, v);
            }
        }
    }
    out
}

/// A module or theme the collector writes to
#[derive(Clone, Debug)]
pub struct Module {
    /// Composer name and directory of the module.
    pub info: ModuleInfo,
    /// Module::getRelativePath()
    pub relative_path: String,
}

impl Module {
    /// `Module::getName()`: the composer name (or directory name).
    pub fn get_name(&self) -> &str {
        &self.info.name
    }

    /// `Module::getShortName()`: the name after the vendor prefix (`vendor/name` => `name`).
    pub fn get_short_name(&self) -> String {
        self.info.short_name()
    }

    /// `Module::getPath()`: the module's directory.
    pub fn get_path(&self) -> &Path {
        &self.info.path
    }
}

/// `i18nTextCollector`: collects translatable strings from modules and writes their language files.
pub struct I18nTextCollector {
    /// `$defaultLocale`: the locale the master tables are written for.
    pub default_locale: String,
    /// `$basePath`: root directory the modules are searched from.
    pub base_path: PathBuf,
    /// `$baseSavePath`: root directory language files are saved under.
    pub base_save_path: PathBuf,
    warn_on_empty_default: bool,
    writer: Option<Box<dyn Writer>>,
    reader: Option<Box<dyn Reader>>,
    file_extensions: Vec<&'static str>,
    modules_and_themes: Option<Vec<(String, Module)>>,
    class_module_cache: HashMap<String, Option<String>>,
}

impl I18nTextCollector {
    /// __construct($locale = null): the default locale is the language of i18n.default_locale
    pub fn new(locale: Option<&str>) -> Self {
        let base = crate::default_base_path();
        let locale = locale.filter(|l| !l.is_empty()).map(|l| l.to_string()).unwrap_or_else(|| "en".to_string());
        I18nTextCollector {
            default_locale: locale,
            base_path: base.clone(),
            base_save_path: base,
            warn_on_empty_default: true,
            writer: None,
            reader: None,
            file_extensions: vec!["php", "ss"],
            modules_and_themes: None,
            class_module_cache: HashMap::new(),
        }
    }

    /// `setWriter($writer)`: overrides the writer; returns `self` for chaining.
    pub fn set_writer(&mut self, writer: Box<dyn Writer>) -> &mut Self {
        self.writer = Some(writer);
        self
    }

    /// `getWriter()`: the writer in use (`YamlWriter` unless set).
    pub fn get_writer(&self) -> &dyn Writer {
        self.writer.as_deref().unwrap_or(&YamlWriter)
    }

    /// `setReader($reader)`: overrides the reader; returns `self` for chaining.
    pub fn set_reader(&mut self, reader: Box<dyn Reader>) -> &mut Self {
        self.reader = Some(reader);
        self
    }

    /// `getReader()`: the reader in use (`YamlReader` unless set).
    pub fn get_reader(&self) -> &dyn Reader {
        self.reader.as_deref().unwrap_or(&YamlReader)
    }

    /// `getDefaultLocale()`
    pub fn get_default_locale(&self) -> &str {
        &self.default_locale
    }

    /// `setDefaultLocale($locale)`
    pub fn set_default_locale(&mut self, locale: &str) {
        self.default_locale = locale.to_string();
    }

    /// `getWarnOnEmptyDefault()`: whether a missing default string produces a warning.
    pub fn get_warn_on_empty_default(&self) -> bool {
        self.warn_on_empty_default
    }

    /// `setWarnOnEmptyDefault($warn)`: returns `self` for chaining.
    pub fn set_warn_on_empty_default(&mut self, warn: bool) -> &mut Self {
        self.warn_on_empty_default = warn;
        self
    }

    /// run(): collect and write each module's language file; returns the files written
    pub fn run(&mut self, restrict_to_modules: &[String], merge_with_existing: bool) -> Vec<PathBuf> {
        let entities_by_module = self.collect(restrict_to_modules, merge_with_existing);
        let mut written = vec![];
        if entities_by_module.is_empty() {
            return written;
        }
        let modules = self.get_modules_and_themes();
        for (module_name, entities) in entities_by_module {
            let Value::Object(mut entities) = entities else { continue };
            if entities.is_empty() {
                continue;
            }
            ksort(&mut entities);
            let Some(module) = modules.iter().find(|(k, _)| *k == module_name).map(|(_, m)| m.clone()) else { continue };
            if let Some(p) = self.write(&module, &entities) {
                written.push(p);
            }
        }
        written
    }

    /// collect()
    pub fn collect(&mut self, restrict_to_modules: &[String], merge_with_existing: bool) -> Map<String, Value> {
        let entities_by_module = self.get_entities_by_module();
        let mut entities_by_module = self.resolve_duplicate_conflicts(entities_by_module);
        if merge_with_existing {
            entities_by_module = self.merge_with_existing(entities_by_module);
        }
        if !restrict_to_modules.is_empty() {
            let all = self.get_modules_and_themes();
            let modules: Vec<String> = restrict_to_modules
                .iter()
                .filter_map(|name| all.iter().find(|(k, _)| k == name).map(|(k, m)| Self::get_module_name(k, m)))
                .collect();
            let remove: Vec<String> = entities_by_module.keys().filter(|k| !modules.contains(k)).cloned().collect();
            for m in remove {
                entities_by_module.shift_remove(&m);
            }
        }
        entities_by_module
    }

    /// resolveDuplicateConflicts()
    pub fn resolve_duplicate_conflicts(&mut self, mut entities_by_module: Map<String, Value>) -> Map<String, Value> {
        for conflict in Self::get_conflicts(&entities_by_module) {
            let Some(best) = self.get_best_module_for_key(&entities_by_module, &conflict) else { continue };
            if !entities_by_module.contains_key(&best) {
                continue;
            }
            for (module, entities) in entities_by_module.iter_mut() {
                if *module != best {
                    if let Value::Object(e) = entities {
                        e.shift_remove(&conflict);
                    }
                }
            }
        }
        entities_by_module
    }

    /// getConflicts()
    fn get_conflicts(entities_by_module: &Map<String, Value>) -> Vec<String> {
        let keys: Vec<Vec<String>> = entities_by_module.values().map(|v| v.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default()).collect();
        let mut all: Vec<String> = vec![];
        for i in 0..keys.len().saturating_sub(1) {
            for j in i + 1..keys.len() {
                for k in &keys[i] {
                    if keys[j].contains(k) {
                        all.push(k.clone());
                    }
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        all.retain(|k| seen.insert(k.clone()));
        all
    }

    /// getBestModuleForKey()
    fn get_best_module_for_key(&mut self, entities_by_module: &Map<String, Value>, key: &str) -> Option<String> {
        let class = key.split('.').next().unwrap_or("").to_string();
        if let Some(c) = self.class_module_cache.get(&class) {
            return c.clone();
        }
        if let Some(owner) = self.find_module_for_class(&class) {
            self.class_module_cache.insert(class, Some(owner.clone()));
            return Some(owner);
        }
        // Debug::message("Duplicate key … with no obvious owner")
        for module in ["framework", "cms"] {
            if entities_by_module.get(module).and_then(|m| m.get(key)).is_some() {
                self.class_module_cache.insert(class, Some(module.to_string()));
                return Some(module.to_string());
            }
        }
        self.class_module_cache.insert(class, None);
        None
    }

    /// findModuleForClass()
    fn find_module_for_class(&self, class: &str) -> Option<String> {
        let m = ClassManifest::inst();
        if m.has_class(class) {
            if let Some(module) = self.owner_module(class) {
                return Some(module.info.name.clone());
            }
        }
        if class.contains('\\') {
            return None;
        }
        let suffix = format!("\\{}", class.to_lowercase());
        let mut modules: Vec<Option<String>> = vec![];
        for (lower, name) in &m.class_names {
            if lower.ends_with(&suffix) {
                let owner = self.owner_module(name).map(|o| o.info.name.clone());
                if !modules.contains(&owner) {
                    modules.push(owner);
                }
            }
        }
        if modules.len() == 1 {
            return modules.pop().flatten();
        }
        None
    }

    /// ClassManifest::getOwnerModule(): the module whose directory holds the class file
    fn owner_module(&self, class: &str) -> Option<Module> {
        let path = ClassManifest::inst().get_item_path(class)?.to_path_buf();
        let mut best: Option<Module> = None;
        for m in modules(&self.base_path) {
            if path.starts_with(&m.path) && best.as_ref().map(|b| m.path.as_os_str().len() > b.info.path.as_os_str().len()).unwrap_or(true) {
                best = Some(self.module_for(m));
            }
        }
        best
    }

    fn module_for(&self, info: ModuleInfo) -> Module {
        let relative_path = info.path.strip_prefix(&self.base_path).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        Module { info, relative_path }
    }

    /// mergeWithExisting()
    fn merge_with_existing(&mut self, mut entities_by_module: Map<String, Value>) -> Map<String, Value> {
        let modules = self.get_modules_and_themes();
        for (module, messages) in entities_by_module.iter_mut() {
            let Some(m) = modules.iter().find(|(k, _)| k == module).map(|(_, m)| m) else { continue };
            let master = m.get_path().join("lang").join(format!("{}.yml", self.default_locale));
            let existing = self.get_reader().read(&self.default_locale, &master);
            if !existing.is_empty() {
                if let Value::Object(msgs) = messages {
                    array_merge(msgs, existing);
                }
            }
        }
        entities_by_module
    }

    /// getEntitiesByModule()
    pub fn get_entities_by_module(&mut self) -> Map<String, Value> {
        let mut by_module: Map<String, Value> = Map::new();
        let modules = self.get_modules_and_themes();
        for (key, module) in &modules {
            let processed = self.process_module(module);
            let module_name = Self::get_module_name(key, module);
            let merged = match by_module.shift_remove_entry(&module_name) {
                Some((_, Value::Object(existing))) => {
                    // keep the module's position
                    let m = array_merge_recursive(existing, processed);
                    m
                }
                _ => processed,
            };
            insert_keep_position(&mut by_module, &module_name, Value::Object(merged));

            let entries: Vec<(String, Value)> = by_module[&module_name].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (full_name, mut spec) in entries {
                let mut spec_module = module_name.clone();
                if let Value::Object(s) = &mut spec {
                    if let Some(target) = s.get("module").cloned() {
                        let target = target.as_str().unwrap_or("").to_string();
                        if let Some(found) = self.get_module(&target) {
                            spec_module = found;
                        }
                        s.shift_remove("module");
                        if s.len() == 1 {
                            if let Some(Value::String(d)) = s.get("default") {
                                if !d.is_empty() && d != "0" {
                                    spec = Value::String(d.clone());
                                }
                            }
                        }
                    }
                }
                if spec_module != module_name {
                    if let Some(Value::Object(m)) = by_module.get_mut(&module_name) {
                        m.shift_remove(&full_name);
                    }
                }
                if !by_module.contains_key(&spec_module) {
                    by_module.insert(spec_module.clone(), Value::Object(Map::new()));
                }
                if let Some(Value::Object(m)) = by_module.get_mut(&spec_module) {
                    m.insert(full_name, spec);
                }
            }
        }
        by_module
    }

    /// ModuleManifest::getModule(): by full name, then by short name
    fn get_module(&self, name: &str) -> Option<String> {
        let all = modules(&self.base_path);
        if let Some(m) = all.iter().find(|m| m.name == name) {
            return Some(m.name.clone());
        }
        all.iter().find(|m| m.short_name() == name).map(|m| m.name.clone())
    }

    /// getModulesAndThemes(): the manifest modules, then every theme directory as `themes:{name}`
    pub fn get_modules_and_themes(&mut self) -> Vec<(String, Module)> {
        if self.modules_and_themes.is_none() {
            let mut out: Vec<(String, Module)> = modules(&self.base_path).into_iter().map(|m| (m.name.clone(), self.module_for(m))).collect();
            let themes_path = self.base_path.join("themes");
            let mut themes: Vec<String> = std::fs::read_dir(&themes_path).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
            themes.sort();
            for theme in themes {
                let p = themes_path.join(&theme);
                if p.is_dir() {
                    out.push((format!("{THEME_PREFIX}{theme}"), self.module_for(ModuleInfo::new(p))));
                }
            }
            self.modules_and_themes = Some(out);
        }
        self.modules_and_themes.clone().unwrap()
    }

    /// getModuleName()
    fn get_module_name(orig: &str, module: &Module) -> String {
        if orig.starts_with(THEME_PREFIX) {
            orig.to_string()
        } else {
            module.get_name().to_string()
        }
    }

    /// write(): the writer saves `{baseSavePath}/{module relative path}/lang/{locale}.yml`
    pub fn write(&self, module: &Module, entities: &Map<String, Value>) -> Option<PathBuf> {
        let path = self.base_save_path.join(&module.relative_path);
        self.get_writer().write(entities, &self.default_locale, &path)
    }

    /// processModule()
    pub fn process_module(&self, module: &Module) -> Map<String, Value> {
        let mut entities = Map::new();
        for file in self.get_file_list_for_module(module) {
            let ext = file.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
            let content = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
            if ext == "php" {
                array_merge(&mut entities, self.collect_from_orm(&file));
                array_merge(&mut entities, self.collect_from_code(&content, Some(&file), module));
                array_merge(&mut entities, self.collect_from_entity_providers(&file, Some(module)));
            } else if ext == "ss" {
                array_merge(&mut entities, self.collect_from_template(&content, Some(&file), module));
            }
        }
        ksort(&mut entities);
        entities
    }

    /// getFileListForModule()
    pub fn get_file_list_for_module(&self, module: &Module) -> Vec<PathBuf> {
        let path = module.get_path();
        if module.relative_path.to_lowercase().starts_with(THEME_PREFIX) {
            return self.get_files_recursive(path, Some("ss"));
        }
        if !path.join("code").is_dir() && !path.join("src").is_dir() {
            return self.get_files_recursive(path, None);
        }
        let mut files = if path.join("src").is_dir() { self.get_files_recursive(&path.join("src"), Some("php")) } else { self.get_files_recursive(&path.join("code"), Some("php")) };
        let templates = if path.join("templates").is_dir() { self.get_files_recursive(&path.join("templates"), Some("ss")) } else { self.get_files_recursive(path, Some("ss")) };
        for t in templates {
            if !files.contains(&t) {
                files.push(t);
            }
        }
        files
    }

    /// getFilesRecursive(): glob() order, skipping `_manifest_exclude` folders and `tests`
    fn get_files_recursive(&self, folder: &Path, type_: Option<&str>) -> Vec<PathBuf> {
        let mut out = vec![];
        self.files_recursive_into(folder, type_, &mut out);
        out
    }

    fn files_recursive_into(&self, folder: &Path, type_: Option<&str>, out: &mut Vec<PathBuf>) {
        let s = folder.to_string_lossy();
        if folder.join("_manifest_exclude").is_file() || s.ends_with("/tests") {
            return;
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
            .map(|r| r.flatten().map(|e| e.path()).filter(|p| !p.file_name().map(|f| f.to_string_lossy().starts_with('.')).unwrap_or(true)).collect())
            .unwrap_or_default();
        entries.sort_by(|a, b| a.as_os_str().as_encoded_bytes().cmp(b.as_os_str().as_encoded_bytes()));
        for p in entries {
            if p.is_dir() {
                self.files_recursive_into(&p, type_, out);
                continue;
            }
            let ext = p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
            if self.file_extensions.contains(&ext.as_str()) && type_.map(|t| t == ext).unwrap_or(true) && !out.contains(&p) {
                out.push(p);
            }
        }
    }

    /// collectFromCode()
    pub fn collect_from_code(&self, content: &str, file_name: Option<&Path>, module: &Module) -> Map<String, Value> {
        let namespace = match file_name {
            Some(f) => f.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
            None => module.get_name().to_string(),
        };
        let mut used_fqcns: HashMap<String, String> = HashMap::new();
        let mut entities: Vec<(String, Value)> = vec![];
        let tokens = token_get_all(&format!("<?php\n{content}"));
        let normalized = content.replace("\r\n", "\n");
        let lines: Vec<&str> = normalized.split('\n').collect();
        let mut in_trans_fn = false;
        let mut in_concat = false;
        let mut in_namespace = false;
        let mut in_class = false;
        let mut in_use = false;
        let mut in_array_closed_by: Option<char> = None;
        let mut in_self = false;
        let mut current_entity: Vec<String> = vec![];
        let mut current_namespace: Vec<String> = vec![];
        let mut current_class: Vec<String> = vec![];
        let mut previous: Option<&Token>;
        let mut this: Option<&Token> = None;
        let mut potential_class_name: Option<String> = None;
        let mut current_use: Vec<String> = vec![];
        let mut current_use_alias: Option<String> = None;
        let mut in_var: Option<String> = None;
        let mut in_var_concat = false;
        let mut in_var_text = String::new();
        let mut string_variables: HashMap<String, String> = HashMap::new();
        let use_paren = regex::Regex::new(r"use *\(").unwrap();
        let prev_id = |p: Option<&Token>| p.and_then(|t| t.id());

        for token in &tokens {
            previous = this;
            this = Some(token);

            if *token == Token::Char(';') {
                if let Some(var) = in_var.take() {
                    if !in_var_text.is_empty() {
                        if in_var_concat && string_variables.contains_key(&var) {
                            string_variables.get_mut(&var).unwrap().push_str(&in_var_text);
                        } else {
                            string_variables.insert(var, in_var_text.clone());
                        }
                    }
                    in_var_concat = false;
                }
            }

            if let Token::Tok { id, text, line: line_no } = token {
                let mut id = *id;
                let mut text = text.clone();
                let line = if *line_no >= 2 { lines.get(line_no - 2).copied().unwrap_or("") } else { "" };
                if id == Id::Whitespace {
                    continue;
                }
                if !in_trans_fn {
                    if id == Id::ConcatEqual && in_var.is_some() {
                        in_var_concat = true;
                    }
                    if id == Id::Variable {
                        in_var = Some(text.clone());
                        in_var_text.clear();
                        continue;
                    }
                    if id == Id::ConstantEncapsedString && in_var.is_some() {
                        in_var_text.push_str(&process_string(&text));
                        continue;
                    }
                }
                if id == Id::Use && !use_paren.is_match(line) {
                    in_use = true;
                    current_use = vec![];
                    continue;
                }
                if in_use {
                    if id == Id::NameQualified {
                        current_use.push(text.clone());
                        current_use_alias = text.rsplit('\\').next().map(|s| s.to_string());
                        continue;
                    }
                    if id == Id::String {
                        if current_use.is_empty() || prev_id(previous) == Some(Id::NsSeparator) {
                            current_use.push(text.clone());
                        }
                        current_use_alias = Some(text.clone());
                        continue;
                    }
                }
                if id == Id::Namespace {
                    in_namespace = true;
                    current_class = vec![];
                    current_namespace = vec![];
                    continue;
                }
                if in_namespace && (id == Id::String || id == Id::NameQualified) {
                    current_class.push(text.clone());
                    current_namespace.push(text.clone());
                    continue;
                }
                if id == Id::DoubleColon && prev_id(previous) == Some(Id::String) {
                    if let Some(Token::Tok { text: prev, .. }) = previous {
                        if !["self", "static", "parent"].contains(&prev.as_str()) {
                            potential_class_name = Some(prev.clone());
                        }
                    }
                }
                if id == Id::Class || id == Id::Trait {
                    if prev_id(previous) == Some(Id::DoubleColon) {
                        if in_self {
                            id = if id == Id::Trait { Id::TraitC } else { Id::ClassC };
                            in_self = false;
                        } else if let Some(pcn) = potential_class_name.clone().filter(|p| !p.is_empty() && p != "0") {
                            id = Id::ConstantEncapsedString;
                            text = match used_fqcns.get(&pcn) {
                                Some(fq) => format!("'{fq}'"),
                                None => {
                                    let mut parts = current_namespace.clone();
                                    parts.push(pcn);
                                    format!("'{}'", parts.join("\\"))
                                }
                            };
                        } else {
                            continue;
                        }
                    } else {
                        in_class = true;
                        continue;
                    }
                } else if prev_id(previous) == Some(Id::DoubleColon) {
                    potential_class_name = None;
                }
                if in_class && id == Id::String {
                    current_class.push(text.clone());
                    in_class = false;
                    continue;
                }
                if in_trans_fn && in_array_closed_by.is_none() && id == Id::Array {
                    in_array_closed_by = Some(')');
                    continue;
                }
                if id == Id::String && text == "_t" {
                    in_trans_fn = true;
                    continue;
                }
                if !in_trans_fn || in_array_closed_by.is_some() {
                    continue;
                }
                if id == Id::Variable && !current_entity.is_empty() {
                    if current_entity.len() == 2 {
                        continue;
                    }
                    if let Some(v) = string_variables.get(&text) {
                        current_entity.push(v.clone());
                        continue;
                    }
                }
                if id == Id::Variable || id == Id::Static || (id == Id::String && (text == "static" || text == "parent")) {
                    in_trans_fn = false;
                    in_array_closed_by = None;
                    in_concat = false;
                    current_entity = vec![];
                    continue;
                }
                if id == Id::String && text == "self" {
                    in_self = true;
                    continue;
                }
                let value = if id == Id::ConstantEncapsedString {
                    process_string(&text)
                } else if id == Id::ClassC || id == Id::TraitC {
                    current_class.join("\\")
                } else {
                    continue;
                };
                if in_concat {
                    if let Some(last) = current_entity.last_mut() {
                        last.push_str(&value);
                    }
                    // else: user_error('Error concatenating localisation key', E_USER_WARNING)
                } else {
                    current_entity.push(value);
                }
                continue;
            }

            let Token::Char(c) = token else { continue };
            if in_trans_fn && in_array_closed_by == Some(*c) {
                in_array_closed_by = None;
                continue;
            }
            if *c == ';' {
                if in_namespace {
                    in_namespace = false;
                    continue;
                }
                if in_use {
                    in_use = false;
                    if let Some(alias) = current_use_alias.take() {
                        used_fqcns.insert(alias, current_use.join("\\"));
                    } else {
                        used_fqcns.insert(String::new(), current_use.join("\\"));
                    }
                    current_use = vec![];
                    continue;
                }
            }
            if !in_trans_fn || in_array_closed_by.is_some() {
                continue;
            }
            match c {
                '.' => in_concat = true,
                ',' => in_concat = false,
                '[' => in_array_closed_by = Some(']'),
                ')' => {
                    in_trans_fn = false;
                    in_concat = false;
                    if let Some(key) = current_entity.first().filter(|k| !k.is_empty() && *k != "0" && !k.ends_with('.')) {
                        let key = key.clone();
                        let default = current_entity.get(1).cloned().unwrap_or_default();
                        let comment = current_entity.get(2).cloned().unwrap_or_default();
                        let has_comment = !comment.is_empty() && comment != "0";
                        if !default.is_empty() {
                            let plurals = parse_plurals(&default);
                            let mut entity = if !plurals.is_empty() {
                                Value::Object(plurals.into_iter().collect())
                            } else if has_comment {
                                let mut m = Map::new();
                                m.insert("default".into(), Value::String(default.clone()));
                                Value::Object(m)
                            } else {
                                Value::String(default.clone())
                            };
                            if has_comment {
                                if let Value::Object(m) = &mut entity {
                                    m.insert("comment".into(), Value::String(comment));
                                }
                            }
                            set_entity(&mut entities, key, entity);
                        }
                        // else if warnOnEmptyDefault: trigger_error("Missing localisation default …", E_USER_NOTICE)
                    }
                    current_entity = vec![];
                    in_array_closed_by = None;
                }
                _ => {}
            }
        }

        let mut out = Map::new();
        for (key, entity) in entities {
            out.insert(normalize_entity(&key, &namespace), entity);
        }
        ksort(&mut out);
        out
    }

    /// collectFromTemplate()
    pub fn collect_from_template(&self, content: &str, file_name: Option<&Path>, module: &Module) -> Map<String, Value> {
        let namespace = match file_name {
            Some(f) => f.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(),
            None => module.get_name().to_string(),
        };
        let mut entities = Parser::get_translatables(content, self.warn_on_empty_default);
        let re = regex::Regex::new(r"(?s)(_t\([^\)]*?\))").unwrap();
        for m in re.find_iter(content) {
            array_merge(&mut entities, self.collect_from_code(m.as_str(), file_name, module));
        }
        let mut out = Map::new();
        for (entity, spec) in entities {
            out.insert(normalize_entity(&entity, &namespace), spec);
        }
        ksort(&mut out);
        out
    }

    /// ClassInfo::classes_for_file()
    fn classes_for_file(file: &Path) -> Vec<String> {
        let m = ClassManifest::inst();
        let src = std::fs::read(file).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
        parse_classes(&src).into_iter().map(|c| c.name).filter(|c| m.get_item_path(c) == Some(file)).collect()
    }

    /// collectFromEntityProviders()
    pub fn collect_from_entity_providers(&self, file: &Path, _module: Option<&Module>) -> Map<String, Value> {
        let mut entities = Map::new();
        let m = ClassManifest::inst();
        for class in Self::classes_for_file(file) {
            if !is_a(&class, "SilverStripe\\i18n\\i18nEntityProvider") || m.is_abstract(&class) {
                continue;
            }
            array_merge(&mut entities, self.provide_i18n_entities(&class));
        }
        ksort(&mut entities);
        entities
    }

    /// $class->provideI18nEntities() of the implementations in the project
    fn provide_i18n_entities(&self, class: &str) -> Map<String, Value> {
        let chain = ancestry(class);
        let implementor = chain
            .iter()
            .rev()
            .find(|c| {
                [
                    "SilverStripe\\Security\\Permission",
                    "SilverStripe\\Versioned\\ChangeSet",
                    "SilverStripe\\TinyMCE\\TinyMCEConfig",
                    "SilverStripe\\Admin\\AdminController",
                    "SilverStripe\\Admin\\CMSMenu",
                    "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalPageTrackStatus",
                    "SilverStripe\\ORM\\DataObject",
                ]
                .iter()
                .any(|i| i.eq_ignore_ascii_case(c))
            })
            .cloned()
            .unwrap_or_default();
        let s = |v: &str| Value::String(v.to_string());
        let mut e = Map::new();
        match implementor.as_str() {
            "SilverStripe\\Security\\Permission" => {
                e = data_object_entities(class);
                e.insert("SilverStripe\\Security\\Permission.AdminGroup".into(), s("Administrator"));
                e.insert("SilverStripe\\Security\\Permission.CONTENT_CATEGORY".into(), s("Content permissions"));
                e.insert("SilverStripe\\Security\\Permission.PERMISSIONS_CATEGORY".into(), s("Roles and access permissions"));
            }
            "SilverStripe\\Versioned\\ChangeSet" => {
                e = data_object_entities(class);
                e.insert("SilverStripe\\Versioned\\ChangeSet.ITEMS_TOTAL".into(), serde_json::json!({"one": "1 total", "other": "{count} total"}));
                e.insert("SilverStripe\\Versioned\\ChangeSet.ITEMS_CHANGES".into(), serde_json::json!({"one": "{total} (1 change)", "other": "{total} ({count} changes)"}));
            }
            "SilverStripe\\TinyMCE\\TinyMCEConfig" => {
                e.insert("SilverStripe\\TinyMCE\\TinyMCEConfig.PIXEL_WIDTH".into(), s("{width} pixels"));
                if let Some(Value::Object(presets)) = SourceConfig::inst().get(class, "image_size_presets") {
                    for preset in presets.values() {
                        let i18n = preset.get("i18n").map(super::source_config::php_string).unwrap_or_default();
                        let text = preset.get("text").cloned().unwrap_or(Value::Null);
                        let text_s = super::source_config::php_string(&text);
                        if i18n.is_empty() || i18n == "0" || text_s.is_empty() || text_s == "0" {
                            continue;
                        }
                        e.insert(i18n, text);
                    }
                }
            }
            "SilverStripe\\Admin\\AdminController" => {
                for (code, msg) in [
                    (400, "Sorry, it seems there was something wrong with the request."),
                    (401, "Sorry, it seems you are not authorised to access this section or object."),
                    (403, "Sorry, it seems the action you were trying to perform is forbidden."),
                    (404, "Sorry, it seems you were trying to access a section or object that doesn't exist."),
                    (500, "Sorry, it seems there was an internal server error."),
                    (503, "Sorry, it seems the service is temporarily unavailable."),
                ] {
                    e.insert(format!("SilverStripe\\Admin\\AdminController.ErrorMessage{code}"), s(msg));
                }
            }
            "SilverStripe\\Admin\\CMSMenu" => {
                for cms_class in get_cms_classes() {
                    let title = SourceConfig::inst()
                        .get(&cms_class, "menu_title")
                        .map(|v| super::source_config::php_string(&v))
                        .filter(|t| !t.is_empty() && t != "0")
                        .unwrap_or_else(|| cms_class.strip_suffix("Admin").unwrap_or(&cms_class).to_string());
                    let owner = self.owner_module(&cms_class).map(|m| m.get_short_name()).unwrap_or_default();
                    e.insert(format!("{cms_class}.MENUTITLE"), serde_json::json!({"default": title, "module": owner}));
                }
            }
            "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalPageTrackStatus" => {
                let c = "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalPageTrackStatus";
                e.insert(format!("{c}.SINGULARNAME"), s("Broken External Page Track Status"));
                e.insert(format!("{c}.PLURALNAME"), s("Broken External Page Track Statuses"));
                e.insert(format!("{c}.PLURALS"), serde_json::json!({"one": "A Broken External Page Track Status", "other": "{count} Broken External Page Track Statuses"}));
            }
            "SilverStripe\\ORM\\DataObject" => e = data_object_entities(class),
            _ => {}
        }
        e
    }

    /// collectFromORM()
    pub fn collect_from_orm(&self, file: &Path) -> Map<String, Value> {
        let mut entities = Map::new();
        let m = ClassManifest::inst();
        for class in Self::classes_for_file(file) {
            if m.is_abstract(&class) {
                continue;
            }
            if !(is_a(&class, "SilverStripe\\ORM\\DataObject") || is_a(&class, "SilverStripe\\Core\\Extension")) {
                continue;
            }
            let config = SourceConfig::inst().uninherited(&class);
            for type_ in ["db", "has_one", "has_many", "belongs_to", "many_many", "belongs_many_many"] {
                let Some(Value::Object(fields)) = config.get(type_) else { continue };
                for name in fields.keys() {
                    entities.insert(format!("{class}.{type_}_{name}"), Value::String(crate::forms::form_field::name_to_label(name)));
                }
            }
        }
        ksort(&mut entities);
        entities
    }
}

/// $entities[$key] = $entity (an existing key keeps its position)
fn set_entity(entities: &mut Vec<(String, Value)>, key: String, entity: Value) {
    if let Some(e) = entities.iter_mut().find(|(k, _)| *k == key) {
        e.1 = entity;
    } else {
        entities.push((key, entity));
    }
}

fn insert_keep_position(m: &mut Map<String, Value>, key: &str, value: Value) {
    m.insert(key.to_string(), value);
}

/// processString(): strip quotes and resolve escapes ('…': only \\ and \'; "…": stripcslashes set)
pub fn process_string(text: &str) -> String {
    let b = text.as_bytes();
    if b.len() >= 2 && b[0] == b'\'' && b[b.len() - 1] == b'\'' {
        super::source_config::unquote(text)
    } else if b.len() >= 2 && b[0] == b'"' && b[b.len() - 1] == b'"' {
        let inner = &text[1..text.len() - 1];
        // stripcslashes of \[nrtvf\\$"], octal and hex escapes
        let re = regex::Regex::new(r#"\\([nrtvf\\$"]|[0-7]{1,3}|x[0-9A-Fa-f]{1,2})"#).unwrap();
        let mut out: Vec<u8> = vec![];
        let mut last = 0;
        for m in re.find_iter(inner) {
            out.extend_from_slice(inner[last..m.start()].as_bytes());
            out.extend(stripcslashes(m.as_str()));
            last = m.end();
        }
        out.extend_from_slice(inner[last..].as_bytes());
        String::from_utf8_lossy(&out).to_string()
    } else {
        text.to_string()
    }
}

/// stripcslashes() of one escape sequence
fn stripcslashes(s: &str) -> Vec<u8> {
    let b = &s.as_bytes()[1..];
    match b[0] {
        b'n' => vec![b'\n'],
        b't' => vec![b'\t'],
        b'r' => vec![b'\r'],
        b'v' => vec![0x0b],
        b'f' => vec![0x0c],
        b'a' => vec![0x07],
        b'b' => vec![0x08],
        b'x' => vec![u8::from_str_radix(std::str::from_utf8(&b[1..]).unwrap_or("0"), 16).unwrap_or(0)],
        b'0'..=b'7' => vec![(u32::from_str_radix(std::str::from_utf8(b).unwrap_or("0"), 8).unwrap_or(0) & 0xff) as u8],
        c => vec![c],
    }
}

/// normalizeEntity()
pub fn normalize_entity(full_name: &str, namespace: &str) -> String {
    let parts: Vec<&str> = full_name.split('.').collect();
    let (ns, entity) = if parts.len() > 1 { (parts[..parts.len() - 1].join("."), parts[parts.len() - 1]) } else { (namespace.to_string(), parts[0]) };
    if entity == "$" {
        return String::new();
    }
    format!("{ns}.{entity}")
}

/// DataObject::provideI18nEntities() (with SiteTree's base_* names for Page and SiteTree)
fn data_object_entities(class: &str) -> Map<String, Value> {
    let config = SourceConfig::inst();
    let short = class.rsplit('\\').next().unwrap_or(class);
    let value = |name: &str| config.get(class, name).map(|v| super::source_config::php_string(&v)).filter(|s| !s.is_empty() && s != "0");
    let base = class == "Page" || class == "SilverStripe\\CMS\\Model\\SiteTree";
    let singular = if base { value("base_singular_name") } else { None }.or_else(|| value("singular_name")).unwrap_or_else(|| {
        let re = regex::Regex::new(r"_?([A-Z])").unwrap();
        ucwords(re.replace_all(short, " $1").to_lowercase().trim())
    });
    let plural = if base { value("base_plural_name") } else { None }.or_else(|| value("plural_name")).unwrap_or_else(|| {
        let mut name = singular.clone();
        if regex::Regex::new(r"(?i)[^aeiou]y$").unwrap().is_match(&name) {
            name.pop();
            name.push_str("ie");
        }
        ucfirst(&format!("{name}s"))
    });
    let conjunction = if regex::Regex::new(r"(?i)^[aeiou]").unwrap().is_match(&singular) { "An " } else { "A " };
    let mut e = Map::new();
    e.insert(format!("{class}.SINGULARNAME"), Value::String(singular.clone()));
    e.insert(format!("{class}.PLURALNAME"), Value::String(plural.clone()));
    e.insert(format!("{class}.PLURALS"), serde_json::json!({"one": format!("{conjunction}{singular}"), "other": format!("{{count}} {plural}")}));
    let own = config.get_uninherited(class, "class_description").map(|v| super::source_config::php_string(&v)).filter(|s| !s.is_empty() && s != "0");
    let desc = if base && own.is_none() { value("base_class_description") } else { own };
    if let Some(desc) = desc {
        e.insert(format!("{class}.CLASS_DESCRIPTION"), Value::String(desc));
    }
    e
}

/// CMSMenu::get_cms_classes(): instantiable LeftAndMain subclasses
fn get_cms_classes() -> Vec<String> {
    let m = ClassManifest::inst();
    m.get_descendants_of("SilverStripe\\Admin\\LeftAndMain")
        .into_iter()
        .filter(|c| !m.is_abstract(c) && !is_a(c, "SilverStripe\\Dev\\TestOnly"))
        .collect()
}

fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// ucwords(): uppercase the first letter after whitespace
fn ucwords(s: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for ch in s.chars() {
        out.push(if up { ch.to_ascii_uppercase() } else { ch });
        up = matches!(ch, ' ' | '\t' | '\r' | '\n' | '\x0b' | '\x0c');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module() -> Module {
        Module { info: ModuleInfo { name: "test/mod".into(), path: "/x".into() }, relative_path: "x".into() }
    }

    #[test]
    fn code() {
        let c = I18nTextCollector::new(Some("en"));
        let src = "<?php\nnamespace Foo;\nuse Bar\\Baz;\nclass Thing {\n function f() {\n  _t(__CLASS__ . '.A', 'Alpha');\n  _t('Thing.B', 'One {count}|{count} many');\n  _t(Baz::class . '.C', \"C\\n\", 'comm');\n  _t(self::class . '.D', 'D');\n  _t('NOKEY', 'x');\n  $s = 'Str';\n  _t('Thing.E', $s);\n  _t(static::class . '.F', 'no');\n }\n}\n";
        let e = c.collect_from_code(src, Some(Path::new("/x/Thing.php")), &module());
        assert_eq!(e["Foo\\Thing.A"], "Alpha");
        assert_eq!(e["Thing.B"]["other"], "{count} many");
        assert_eq!(e["Bar\\Baz.C"]["default"], "C\n");
        assert_eq!(e["Bar\\Baz.C"]["comment"], "comm");
        assert_eq!(e["Foo\\Thing.D"], "D");
        assert_eq!(e["Thing.php.NOKEY"], "x");
        assert_eq!(e["Thing.E"], "Str");
        assert!(!e.contains_key("Foo\\Thing.F"));
    }
}
