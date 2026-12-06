//! `SilverStripe\View\SSViewer`: the themes of the request, the template candidates of a class, the hash link
//! rewriting and the base tag, and a viewer that renders its templates through the TemplateEngine of the
//! Engine (`process()`: render, Requirements::includeInHTML(), rewriteHashLinks()).
//!
//! PHP keeps `$current_themes` and `$current_rewrite_hash_links` in static properties for the request; here
//! they are thread-local state of the request's thread (reset by SSViewerTestState / at request start).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use crate::control::director::Director;
use crate::control::RequestContext;
use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::view::missing_template_exception::MissingTemplateException;
use crate::view::render::Renderer;
use crate::view::value::Value;
use crate::view::Template;

/// The PHP class name `SilverStripe\View\SSViewer`.
pub const CLASS: &str = "SilverStripe\\View\\SSViewer";
/// SSViewer::DEFAULT_THEME: the templates of the modules
pub const DEFAULT_THEME: &str = "$default";
/// SSViewer::PUBLIC_THEME: the templates of the public folder
pub const PUBLIC_THEME: &str = "$public";

/// A template candidate as SSViewer takes it: the name and the type (`['type' => 'Includes', $name]`)
pub type TemplateCandidate = (String, Option<&'static str>);

/// `null|bool|string` of rewrite_hash_links: on, off, or 'php' (a PHP echo of the request URI)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteHashLinks {
    /// links are not rewritten (false / empty)
    Off,
    /// `href="#…"` links get the current URL in front (true)
    On,
    /// `'php'`: the rewritten links use a PHP echo of the request URI
    Php,
}

impl RewriteHashLinks {
    fn from_config(v: Option<::config::value::ConfigValue>) -> Option<RewriteHashLinks> {
        match v {
            None => None,
            Some(v) if v.is_null() => None,
            Some(v) if v.to_php_string() == "php" => Some(RewriteHashLinks::Php),
            Some(v) if v.is_empty() => Some(RewriteHashLinks::Off),
            Some(_) => Some(RewriteHashLinks::On),
        }
    }
    fn truthy(r: Option<RewriteHashLinks>) -> bool {
        matches!(r, Some(RewriteHashLinks::On | RewriteHashLinks::Php))
    }
}

thread_local! {
    /// `static::$current_themes`
    static CURRENT_THEMES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// `static::$current_rewrite_hash_links`
    static CURRENT_REWRITE_HASH_LINKS: RefCell<Option<RewriteHashLinks>> = const { RefCell::new(None) };
}

/// SSViewer::set_themes()
pub fn set_themes(themes: Vec<String>) {
    CURRENT_THEMES.with(|t| *t.borrow_mut() = themes);
}

/// SSViewer::add_themes(): the themes before the current ones, without duplicates
pub fn add_themes(themes: &[String]) {
    let mut final_themes: Vec<String> = vec![];
    for t in themes.iter().cloned().chain(get_themes()) {
        if !final_themes.contains(&t) {
            final_themes.push(t);
        }
    }
    set_themes(final_themes);
}

/// SSViewer::get_themes(): the set themes, else the `themes` config, else `$public`, `$default`
pub fn get_themes() -> Vec<String> {
    let default = vec![PUBLIC_THEME.to_string(), DEFAULT_THEME.to_string()];
    let config = Config::for_class(CLASS);
    if !config.uninherited("theme_enabled").is_some_and(|v| !v.is_empty()) {
        return default;
    }
    // Explicit list is assigned
    let mut themes = CURRENT_THEMES.with(|t| t.borrow().clone());
    if themes.is_empty() {
        themes = match config.uninherited("themes") {
            Some(::config::value::ConfigValue::Array(a)) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
            _ => vec![],
        };
    }
    if !themes.is_empty() {
        return themes;
    }
    default
}

/// SSViewer::get_templates_by_class(): for the class and each parent (up to `base_class`) the template, its
/// `Includes` template, and for a controller the template without `Controller`
pub fn get_templates_by_class(class: &str, suffix: &str, base_class: Option<&str>) -> Result<Vec<TemplateCandidate>, String> {
    static CONTROLLER: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    // Figure out the class name from the supplied context.
    if !ClassInfo::exists(class) {
        return Err("SSViewer::get_templates_by_class() expects a valid class name or instantiated object as its first parameter.".into());
    }
    // '/^(?<name>.+[^\\\\])_?Controller$/iU': ungreedy name, so `Page_Controller` gives `Page`
    let re = CONTROLLER.get_or_init(|| regex::Regex::new(r"(?is)^(?P<name>.+?[^\\])_?Controller$").unwrap());
    let mut templates = vec![];
    for (_, class) in ClassInfo::ancestry(class).into_iter().rev() {
        let template = format!("{class}{suffix}");
        templates.push((template.clone(), None));
        templates.push((template, Some("Includes")));
        // If the class is "PageController" (PSR-2 compatibility) or "Page_Controller" (legacy), look for Page template
        if let Some(c) = re.captures(&class) {
            templates.push((format!("{}{suffix}", &c["name"]), None));
        }
        if base_class == Some(class.as_str()) {
            break;
        }
    }
    Ok(templates)
}

/// SSViewer::getRewriteHashLinksDefault(): the request's value, else the `rewrite_hash_links` config
pub fn get_rewrite_hash_links_default() -> Option<RewriteHashLinks> {
    if let Some(r) = CURRENT_REWRITE_HASH_LINKS.with(|c| *c.borrow()) {
        return Some(r);
    }
    RewriteHashLinks::from_config(Config::for_class(CLASS).get("rewrite_hash_links", ::config::collections::config_collection_interface::Exclude::NONE))
}

/// SSViewer::setRewriteHashLinksDefault()
pub fn set_rewrite_hash_links_default(rewrite: Option<RewriteHashLinks>) {
    CURRENT_REWRITE_HASH_LINKS.with(|c| *c.borrow_mut() = rewrite);
}

/// SSViewer::getBaseTag(): `<base href="…/">` of the absolute base URL, unless `enable_base_tag` is off
pub fn get_base_tag(is_xhtml: bool) -> String {
    if !Config::for_class(CLASS).get_bool("enable_base_tag") {
        return String::new();
    }
    // Base href should always have a trailing slash
    let base = format!("{}/", Director::absolute_base_url().trim_end_matches('/'));
    if is_xhtml {
        format!("<base href=\"{base}\" />")
    } else {
        format!("<base href=\"{base}\">")
    }
}

/// rewriteHashLinks(): `<a href="#…">` links point to the current URL when the output has a base tag
pub fn rewrite_hash_links(output: String, req: &RequestContext, rewrite_php: bool) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    if !output.contains("<base") {
        return output;
    }
    let url = format!("/{}", req.url_with_query());
    let this_url = if rewrite_php {
        format!(
            "<?php echo \\SilverStripe\\Core\\Convert::raw2att(\\SilverStripe\\Control\\Controller::normaliseTrailingSlash(preg_replace(\n    \"/^(\\\\/)+/\",\n    \"/\",\n    $_SERVER['REQUEST_URI'] ?? SilverStripe\\Control\\Controller::curr()?->getRequest()?->getURL(true) ?? '{url}'\n))); ?>"
        )
    } else {
        crate::view::value::raw2xml(&crate::control::normalise_trailing_slash(&url))
    };
    let re = RE.get_or_init(|| regex::Regex::new(r##"(?i)(<a[^>]+href *= *)"#"##).unwrap());
    re.replace_all(&output, |c: &regex::Captures| format!("{}\"{this_url}#", &c[1])).into_owned()
}

/// SSTemplateEngine::setTemplate(): the MissingTemplateException of candidates none of which exists
pub fn missing_template(templates: &[TemplateCandidate]) -> MissingTemplateException {
    use crate::php_serialize::{Key, PhpValue};
    let candidates = PhpValue::list(
        templates
            .iter()
            .map(|(n, t)| match t {
                Some(t) => PhpValue::Array(vec![(Key::Str("type".into()), PhpValue::str(*t)), (Key::Int(0), PhpValue::str(n))]),
                None => PhpValue::str(n),
            })
            .collect(),
    );
    let mut message = format!("None of the following templates could be found: {}", crate::dev::debug::print_r(&candidates));
    let themes = get_themes();
    if themes.is_empty() {
        message.push_str(" (no theme in use)");
    } else {
        message.push_str(&format!(" in themes \"{}\"", crate::dev::debug::print_r(&PhpValue::list(themes.into_iter().map(PhpValue::Str).collect()))));
    }
    MissingTemplateException(message)
}

/// An SSViewer of template candidates
pub struct SSViewer {
    templates: Vec<TemplateCandidate>,
    /// the chosen template (`SSTemplateEngine::$chosen`)
    template: Option<Arc<Template>>,
    /// `$rewriteHashlinks`
    rewrite_hash_links: Option<RewriteHashLinks>,
    /// `$includeRequirements`
    include_requirements: bool,
}

impl SSViewer {
    /// new SSViewer($templates): the first candidate that exists is chosen (process() throws the
    /// MissingTemplateException when none does)
    pub fn new(engine: &crate::view::Engine, templates: Vec<TemplateCandidate>) -> SSViewer {
        let typed: Vec<(String, Option<&str>)> = templates.iter().map(|(n, t)| (n.clone(), *t)).collect();
        let template = if templates.is_empty() { None } else { engine.find_template_typed(&typed, None) };
        SSViewer { templates, template, rewrite_hash_links: None, include_requirements: true }
    }

    /// the candidates the viewer was created with
    pub fn templates(&self) -> &[TemplateCandidate] {
        &self.templates
    }

    /// the template the engine found
    pub fn template(&self) -> Option<&Arc<Template>> {
        self.template.as_ref()
    }

    /// getRewriteHashLinks()
    pub fn get_rewrite_hash_links(&self) -> Option<RewriteHashLinks> {
        self.rewrite_hash_links.or_else(get_rewrite_hash_links_default)
    }

    /// setRewriteHashLinks()
    pub fn set_rewrite_hash_links(&mut self, rewrite: Option<RewriteHashLinks>) -> &mut Self {
        self.rewrite_hash_links = rewrite;
        self
    }

    /// dontRewriteHashlinks()
    pub fn dont_rewrite_hashlinks(&mut self) -> &mut Self {
        self.set_rewrite_hash_links(Some(RewriteHashLinks::Off))
    }

    /// includeRequirements()
    pub fn include_requirements(&mut self, incl: bool) {
        self.include_requirements = incl;
    }

    /// process($item, $overlay): the rendered template with the requirements and the rewritten hash links
    pub fn process(&self, r: &Renderer, item: Value, overlay: HashMap<String, Value>) -> Result<String, MissingTemplateException> {
        // If there's no template, throw an exception
        let Some(template) = &self.template else {
            if self.templates.is_empty() {
                return Err(MissingTemplateException(
                    "No template to render. Try calling setTemplate() or passing template candidates into the constructor.".into(),
                ));
            }
            return Err(missing_template(&self.templates));
        };
        // Set hashlinks and temporarily modify global state
        let rewrite = self.get_rewrite_hash_links();
        let orig_rewrite_default = get_rewrite_hash_links_default();
        set_rewrite_hash_links_default(rewrite);
        // Actually render the template
        let mut output = r.render_template(template, item, overlay);
        if self.include_requirements {
            output = r.requirements.borrow_mut().include_in_html(output);
        }
        // If we have our crazy base tag, then fix # links referencing the current page.
        if RewriteHashLinks::truthy(rewrite) {
            output = rewrite_hash_links(output, r.req, rewrite == Some(RewriteHashLinks::Php));
        }
        // Reset global state
        set_rewrite_hash_links_default(orig_rewrite_default);
        Ok(output)
    }
}
