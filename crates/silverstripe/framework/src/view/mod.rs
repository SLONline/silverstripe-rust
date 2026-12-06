//! framework View: SSViewer (Engine, render), ThemeResourceLoader, Requirements, i18n, DBField casting, shortcodes.

pub mod attributes_html;
pub mod cache;
pub mod casting_service;
pub mod dev;
pub mod dbfield;
pub mod embed;
pub mod entities401;
pub mod field_type;
pub mod generic_template_global_provider;
pub mod globals;
pub mod html;
pub mod i18n;
pub mod intl_locales;
pub mod intl_names;
pub mod missing_template_exception;
pub(crate) mod locale_data;
pub mod parsers;
pub mod public_themes;
pub mod render;
pub mod requirements;
pub mod requirements_backend;
pub mod shortcodes;
pub mod simple_resource_url_generator;
pub mod ss_viewer;
pub mod theme_list;
pub mod theme_manifest;
pub mod theme_resource_loader;
pub mod template_engine;
pub mod template_global_provider;
pub mod value;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::view::requirements::Requirements;
use crate::view::simple_resource_url_generator::SimpleResourceURLGenerator;
use crate::view::theme_resource_loader::ThemeResourceLoader;

/// A template file compiled by the TemplateEngine
pub struct Template {
    /// the template file
    pub path: PathBuf,
    /// the template compiled by the TemplateEngine (its own type)
    pub compiled: Box<dyn std::any::Any + Send + Sync>,
}

/// SSViewer configuration shared by all renders: the ThemeResourceLoader, the compiled template
/// cache of the TemplateEngine, SimpleResourceURLGenerator, i18n and the partial cache.
pub struct Engine {
    /// project root (directory with composer.json)
    pub base_path: PathBuf,
    /// ThemeResourceLoader::inst()
    pub loader: ThemeResourceLoader,
    /// SimpleResourceURLGenerator (Injector ResourceURLGenerator)
    pub url_generator: SimpleResourceURLGenerator,
    /// compiled templates by file (SSTemplateEngine template cache)
    cache: RwLock<HashMap<PathBuf, Option<Arc<Template>>>>,
    /// matches `<a … href="#` (case-insensitive), the links SSViewer's `rewrite_hash_links` rewrites
    pub hash_link_re: regex::Regex,
    /// i18n message provider for the configured locale
    pub i18n: i18n::Translator,
    /// `<% cached %>` partial cache (SSTemplateEngine::getPartialCacheStore)
    pub partial_cache: cache::PartialCache,
    /// SSViewer.template_engine
    pub template_engine: Arc<dyn template_engine::TemplateEngine>,
}

impl Engine {
    /// An Engine with a ThemeResourceLoader over `themes` and `module_dirs`, and an empty translator.
    pub fn new(base_path: PathBuf, themes: Vec<String>, module_dirs: Vec<PathBuf>, template_engine: Arc<dyn template_engine::TemplateEngine>) -> Self {
        Engine {
            loader: ThemeResourceLoader::new(base_path.clone(), themes, module_dirs),
            url_generator: SimpleResourceURLGenerator::new(base_path.clone()),
            base_path,
            cache: RwLock::new(HashMap::new()),
            i18n: i18n::Translator::default(),
            partial_cache: Default::default(),
            template_engine,
            hash_link_re: regex::Regex::new(r##"(?i)(<a[^>]+href *= *)"#"##).unwrap(),
        }
    }

    /// an Engine over SSViewer themes (`$public`, `$default`, `vendor/module:theme`, names in `themes/`)
    pub fn with_themes(base_path: PathBuf, themes: &[&str], template_engine: Arc<dyn template_engine::TemplateEngine>) -> Self {
        let mut e = Self::new(base_path.clone(), vec![], vec![], template_engine);
        e.loader = ThemeResourceLoader::with_themes(base_path, themes);
        e
    }

    /// Compiled template of a file (SSTemplateEngine: parse once, keep in memory)
    fn load(&self, file: &Path) -> Option<Arc<Template>> {
        if let Some(t) = self.cache.read().unwrap().get(file) {
            return t.clone();
        }
        let t = std::fs::read_to_string(file).ok().map(|src| {
            let compiled = self.template_engine.compile(file, &src).unwrap_or_else(|e| panic!("{e}"));
            Arc::new(Template { path: file.to_path_buf(), compiled })
        });
        self.cache.write().unwrap().insert(file.to_path_buf(), t.clone());
        t
    }

    /// SSTemplateEngine::flushTemplateCache(): compile the templates again on their next use
    pub fn flush_template_cache(&self) {
        self.cache.write().unwrap().clear();
    }

    /// ThemeResourceLoader::findTemplate() + compile – `kind` is e.g. `Some("Layout")` / `Some("Includes")`.
    pub fn find_template(&self, candidates: &[&str], kind: Option<&str>) -> Option<Arc<Template>> {
        self.loader.find_template(candidates, kind).and_then(|f| self.load(&f))
    }

    /// SSTemplateEngine::findTemplate() for a candidate list where entries may carry their own
    /// type (`['type' => 'Includes', $name]`); untyped entries use `kind`.
    pub fn find_template_typed(&self, candidates: &[(String, Option<&str>)], kind: Option<&str>) -> Option<Arc<Template>> {
        for (name, own) in candidates {
            if let Some(t) = self.find_template(&[name.as_str()], own.or(kind)) {
                return Some(t);
            }
        }
        None
    }

    /// An `Includes` template of `name`, else the plain template of that name.
    pub fn find_include(&self, name: &str) -> Option<Arc<Template>> {
        self.find_template(&[name], Some("Includes")).or_else(|| self.find_template(&[name], None))
    }

    /// SimpleResourceURLGenerator::urlForResource() for a project-relative path
    pub fn resource_url(&self, rel: &str) -> String {
        self.url_generator.url_for_resource(&crate::control::simple_resource_url_generator::Resource::Path(rel.to_string()))
    }

    /// ThemeResourceLoader::findThemedResource()
    pub fn find_themed_resource(&self, file: &str) -> Option<String> {
        self.loader.find_themed_resource(file)
    }

    /// The URL of `ThemeResourceLoader::findThemedResource($file)`, if the resource exists.
    pub fn themed_resource_url(&self, file: &str) -> Option<String> {
        self.find_themed_resource(file).map(|r| self.resource_url(&r))
    }

    /// `<% require ... %>`
    pub fn require(&self, kind: &str, args: &[String], req: &mut Requirements) {
        let a0 = args.first().cloned().unwrap_or_default();
        let a1 = args.get(1).map(String::as_str);
        // Requirements::themedCSS() / themedJavascript() throw an InvalidArgumentException for a missing file
        let result = match kind {
            "themedcss" => match self.loader.find_themed_css(&a0) {
                Some(rel) => Ok(req.css_with(&rel, a1, vec![])),
                None => req.themed_css(&a0, a1),
            },
            "themedjavascript" => match self.loader.find_themed_javascript(&a0) {
                Some(rel) => {
                    let opts = a1.filter(|t| !t.is_empty()).map(|t| vec![("type".to_string(), crate::php_serialize::PhpValue::str(t))]).unwrap_or_default();
                    Ok(req.javascript_with(&rel, opts))
                }
                None => req.themed_javascript(&a0, a1),
            },
            "css" => Ok(req.css_with(&a0, a1, vec![])),
            "javascript" => Ok(req.javascript_with(&a0, vec![])),
            _ => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("[Requirements] {e}");
        }
    }

    /// GenericTemplateGlobalProvider::ModulePath(): `ModuleLoader::getModule($name)->getRelativePath()` (the
    /// legacy names `framework` / `frameworkadmin` mapped); a module is found by its composer name or its short
    /// name (the part after the vendor); None when there is no such module
    pub fn module_path(&self, name: &str) -> Option<String> {
        crate::view::generic_template_global_provider::GenericTemplateGlobalProvider::module_path(name).ok()
    }

    /// `ModuleResourceLoader::resourceURL()`: the URL of a `vendor/module: path` resource or a plain path.
    pub fn module_resource_url(&self, res: &str) -> String {
        self.url_generator.module_resource_url(res)
    }

    /// Load the message catalogues for `i18n.default_locale` (project config, else en_US).
    /// `dirs` are module/theme roots where later entries win.
    pub fn load_translations(&mut self, dirs: &[PathBuf]) {
        let locale = i18n::default_locale(&self.base_path);
        self.load_translations_for(&locale, dirs);
    }

    /// Load the message catalogues for `locale` (i18n::set_locale).
    pub fn load_translations_for(&mut self, locale: &str, dirs: &[PathBuf]) {
        // dirs are in Sources::getLangDirs() order: already-loaded messages win
        self.i18n = i18n::Translator::load(locale, dirs);
    }

    /// Current locale (i18n::get_locale)
    pub fn locale(&self) -> &str {
        &self.i18n.locale
    }

    /// `<%t Key 'Default' %>` without injection – i18n::_t().
    pub fn translate(&self, key: &str, default: &str) -> String {
        self.i18n.t(key, default, &[])
    }

    /// i18n::_t() with injection (`{name}` placeholders, `count` selects plural forms)
    pub fn t(&self, key: &str, default: &str, injection: &[(&str, String)]) -> String {
        self.i18n.t(key, default, injection)
    }
}
