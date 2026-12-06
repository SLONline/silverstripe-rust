//! `SilverStripe\TinyMCE\TinyMCEConfig` – the TinyMCE editor config of an HTMLEditorField: options, plugins,
//! toolbar buttons, the content CSS and the combined editor script (TinyMCEScriptGenerator).
//!
//! The values that depend on the request (absolute base URL, resource URLs, locale, translations, themes) come
//! from the current render (`framework::view::render::with_current`), PHP's global Director / i18n / SSViewer
//! state.
//!
//! Not ported: setFolderName() (Folder::find_or_make), provideI18nEntities().

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

use framework::control::{absolute_url, join_links, RequestContext};
use framework::forms::html_editor::html_editor_attribute_rule::{HTMLEditorAttributeRule, RuleValue, VALUE_DEFAULT, VALUE_FORCED, VALUE_VALID};
use framework::forms::html_editor::html_editor_config::{self, HTMLEditorConfig};
use framework::forms::html_editor::html_editor_element_rule::HTMLEditorElementRule;
use framework::forms::html_editor::html_editor_rule_set::HTMLEditorRuleSet;
use framework::php_serialize::PhpValue;
use framework::view::render::{with_current, Renderer};
use framework::view::Engine;

use crate::tiny_mce_combined_generator::TinyMCECombinedGenerator;
use crate::tiny_mce_script_generator::TinyMCEScriptGenerator;

/// The PHP class name of TinyMCEConfig.
pub const TINY_MCE_CONFIG: &str = "SilverStripe\\TinyMCE\\TinyMCEConfig";

/// `private static $tinymce_lang`: TinyMCE language of a locale
pub const TINYMCE_LANG: &[(&str, &str)] = &[
    ("ar_EG", "ar"), ("az_AZ", "az"), ("bg_BG", "bg_BG"), ("ca_AD", "ca"), ("ca_ES", "ca"), ("cs_CZ", "cs"),
    ("cy_GB", "cy"), ("da_DK", "da"), ("da_GL", "da"), ("de_AT", "de"), ("de_BE", "de"), ("de_CH", "de"),
    ("de_DE", "de"), ("de_LI", "de"), ("de_LU", "de"), ("de_BR", "de"), ("de_US", "de"), ("el_CY", "el"),
    ("el_GR", "el"), ("es_AR", "es"), ("es_BO", "es"), ("es_CL", "es"), ("es_CO", "es"), ("es_CR", "es"),
    ("es_CU", "es"), ("es_DO", "es"), ("es_EC", "es"), ("es_ES", "es"), ("es_GQ", "es"), ("es_GT", "es"),
    ("es_HN", "es"), ("es_MX", "es_MX"), ("es_NI", "es"), ("es_PA", "es"), ("es_PE", "es"), ("es_PH", "es"),
    ("es_PR", "es"), ("es_PY", "es"), ("es_SV", "es"), ("es_UY", "es"), ("es_VE", "es"), ("es_AD", "es"),
    ("es_BZ", "es"), ("es_US", "es"), ("et_EE", "et"), ("eo_XX", "eo"), ("fa_AF", "fa"), ("fa_IR", "fa"),
    ("fa_PK", "fa"), ("ff_FI", "fi"), ("fr_BE", "fr_FR"), ("fr_BF", "fr_FR"), ("fr_BI", "fr_FR"), ("fr_BJ", "fr_FR"),
    ("fr_CA", "fr_FR"), ("fr_CF", "fr_FR"), ("fr_CG", "fr_FR"), ("fr_CH", "fr_FR"), ("fr_CI", "fr_FR"), ("fr_CM", "fr_FR"),
    ("fr_DJ", "fr_FR"), ("fr_DZ", "fr_FR"), ("fr_FR", "fr_FR"), ("fr_GA", "fr_FR"), ("fr_GF", "fr_FR"), ("fr_GN", "fr_FR"),
    ("fr_GP", "fr_FR"), ("fr_HT", "fr_FR"), ("fr_KM", "fr_FR"), ("fr_LU", "fr_FR"), ("fr_MA", "fr_FR"), ("fr_MC", "fr_FR"),
    ("fr_MG", "fr_FR"), ("fr_ML", "fr_FR"), ("fr_MQ", "fr_FR"), ("fr_MU", "fr_FR"), ("fr_NC", "fr_FR"), ("fr_NE", "fr_FR"),
    ("fr_PF", "fr_FR"), ("fr_PM", "fr_FR"), ("fr_RE", "fr_FR"), ("fr_RW", "fr_FR"), ("fr_SC", "fr_FR"), ("fr_SN", "fr_FR"),
    ("fr_SY", "fr_FR"), ("fr_TD", "fr_FR"), ("fr_TG", "fr_FR"), ("fr_TN", "fr_FR"), ("fr_VU", "fr_FR"), ("fr_WF", "fr_FR"),
    ("fr_YT", "fr_FR"), ("fr_GB", "fr_FR"), ("fr_US", "fr_FR"), ("he_IL", "he_IL"), ("hi_IN", "hi"), ("hr_HR", "hr"),
    ("hu_HU", "hu_HU"), ("hu_AT", "hu_HU"), ("hu_RO", "hu_HU"), ("hu_RS", "hu_HU"), ("id_ID", "id"), ("is_IS", "is_IS"),
    ("it_CH", "it"), ("it_IT", "it"), ("it_SM", "it"), ("it_FR", "it"), ("it_HR", "it"), ("it_US", "it"),
    ("it_VA", "it"), ("ja_JP", "ja"), ("ko_KP", "ko_KR"), ("ko_KR", "ko_KR"), ("ko_CN", "ko_KR"), ("lt_LT", "lt"),
    ("lv_LV", "lv"), ("nb_NO", "nb_NO"), ("nb_SJ", "nb_NO"), ("ne_NP", "ne"), ("nl_AN", "nl"), ("nl_AW", "nl"),
    ("nl_BE", "nl_BE"), ("nl_NL", "nl"), ("nl_SR", "nl"), ("pl_PL", "pl"), ("pl_UA", "pl"), ("pt_AO", "pt_BR"),
    ("pt_BR", "pt_BR"), ("pt_CV", "pt_BR"), ("pt_GW", "pt_BR"), ("pt_MZ", "pt_BR"), ("pt_PT", "pt_BR"), ("pt_ST", "pt_BR"),
    ("pt_TL", "pt_BR"), ("ro_MD", "ro"), ("ro_RO", "ro"), ("ro_RS", "ro"), ("ru_BY", "ru"), ("ru_KG", "ru"),
    ("ru_KZ", "ru"), ("ru_RU", "ru"), ("ru_SJ", "ru"), ("ru_UA", "ru"), ("sk_SK", "sk"), ("sk_RS", "sk"),
    ("sl_SI", "sl_SI"), ("sr_RS", "sr"), ("sv_FI", "sv_SE"), ("sv_SE", "sv_SE"), ("th_TH", "th_TH"), ("tr_CY", "tr"),
    ("tr_TR", "tr"), ("tr_DE", "tr"), ("tr_MK", "tr"), ("uk_UA", "uk"), ("vi_VN", "vi"), ("vi_US", "vi"),
    ("zh_CN", "zh_Hans"), ("zh_HK", "zh_Hans"), ("zh_MO", "zh_Hans"), ("zh_SG", "zh_Hans"), ("zh_TW", "zh_Hans"), ("zh_ID", "zh_Hans"),
    ("zh_MY", "zh_Hans"), ("zh_TH", "zh_Hans"), ("zh_US", "zh_Hans"),
];

/// `private static $base_dir`
pub const BASE_DIR: &str = "silverstripe/htmleditor-tinymce:client/dist/tinymce";
/// `private static $lang_dir`
pub const LANG_DIR: &str = "silverstripe/htmleditor-tinymce:client/tinymce_lang";
/// `private static $editor_css`
pub const EDITOR_CSS: &[&str] = &["silverstripe/htmleditor-tinymce:client/dist/styles/editor.css"];
/// HTMLEditorConfig.fixed_row_height
pub fn fixed_row_height() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\TinyMCE\\TinyMCEConfig").get_int("fixed_row_height").unwrap_or(0)
}

/// `private static $image_size_presets`
fn image_size_presets() -> PhpValue {
    PhpValue::list(vec![
        PhpValue::assoc(vec![
            ("width", PhpValue::Int(600)),
            ("i18n", PhpValue::str(format!("{TINY_MCE_CONFIG}.BEST_FIT"))),
            ("text", PhpValue::str("Best fit")),
            ("name", PhpValue::str("bestfit")),
            ("default", PhpValue::Bool(true)),
        ]),
        PhpValue::assoc(vec![
            ("i18n", PhpValue::str(format!("{TINY_MCE_CONFIG}.ORIGINAL"))),
            ("text", PhpValue::str("Original")),
            ("name", PhpValue::str("originalsize")),
        ]),
    ])
}

/// `private static $default_options`
fn default_options() -> &'static PhpValue {
    static O: OnceLock<PhpValue> = OnceLock::new();
    O.get_or_init(|| {
        let align = |a: &str, b: &str| {
            format!(r#"[{{"selector":"p,h1,h2,h3,h4,h5,h6,td,th,li","classes":"{a}"}},{{"selector":"div,ul,ol,table,img,figure","classes":"{b}"}}]"#)
        };
        let json = format!(
            r#"{{"fix_list_elements":true,"formats":{{"alignleft":{},"aligncenter":{},"alignright":{},
            "alignjustify":[{{"selector":"p,h1,h2,h3,h4,h5,h6,td,th,li","classes":"text-justify"}}]}},
            "friendly_name":"(Please set a friendly name for this config)","priority":0,"browser_spellcheck":true,
            "body_class":"typography","statusbar":true,"elementpath":true,"relative_urls":true,"remove_script_host":true,
            "convert_urls":false,"menubar":false,"branding":false,"promotion":false,"upload_folder_id":null,
            "link_default_target":"_blank","convert_unsafe_embeds":true}}"#,
            align("text-left", "left"),
            align("text-center", "center"),
            align("text-right", "right")
        );
        PhpValue::json_decode(&json).expect("default_options")
    })
}

/// The path of an external plugin: a ModuleResource (`vendor/module:path`) or a URL
#[derive(Clone, Debug, PartialEq)]
pub enum PluginPath {
    /// A module resource (`vendor/module:path`).
    Resource(String),
    /// An absolute or site-relative URL.
    Url(String),
}

/// `SilverStripe\TinyMCE\TinyMCEConfig`: the options, plugins, theme, buttons and content CSS of one editor config.
#[derive(Clone)]
pub struct TinyMCEConfig {
    /// `$contentCSS`
    content_css: RefCell<Option<Vec<String>>>,
    options: RefCell<PhpValue>,
    /// `$plugins` (name => path; None = a core TinyMCE plugin)
    plugins: RefCell<Vec<(String, Option<PluginPath>)>>,
    theme: RefCell<String>,
    /// `$buttons` (line => buttons)
    buttons: RefCell<Vec<(i64, Vec<String>)>>,
    rows: Cell<Option<i64>>,
}

impl Default for TinyMCEConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// `$array[$key] = $value` on a list of pairs
fn upsert<K: PartialEq, V>(list: &mut Vec<(K, V)>, key: K, value: V) {
    match list.iter_mut().find(|(k, _)| *k == key) {
        Some(e) => e.1 = value,
        None => list.push((key, value)),
    }
}

impl TinyMCEConfig {
    /// TinyMCEConfig::__construct()
    pub fn new() -> TinyMCEConfig {
        let plugins = ["anchor", "table", "emoticons", "code", "image", "importcss", "lists", "autolink", "searchreplace", "visualblocks", "wordcount", "help"];
        let line = |b: &[&str]| b.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        TinyMCEConfig {
            content_css: RefCell::new(None),
            options: RefCell::new(default_options().clone()),
            plugins: RefCell::new(plugins.iter().map(|p| (p.to_string(), None)).collect()),
            theme: RefCell::new("silver".into()),
            buttons: RefCell::new(vec![
                (
                    1,
                    line(&["bold", "italic", "underline", "removeformat", "|", "alignleft", "aligncenter", "alignright", "alignjustify", "|", "bullist", "numlist", "outdent", "indent"]),
                ),
                (2, line(&["blocks", "|", "pastetext", "|", "table", "sslink", "unlink", "|", "code", "visualblocks"])),
                (3, vec![]),
            ]),
            rows: Cell::new(None),
        }
    }

    /// `$config instanceof TinyMCEConfig`
    pub fn downcast(config: &Rc<dyn HTMLEditorConfig>) -> Option<&TinyMCEConfig> {
        config.as_any().downcast_ref::<TinyMCEConfig>()
    }

    /// `TinyMCEConfig::getTheme()`.
    pub fn get_theme(&self) -> String {
        self.theme.borrow().clone()
    }

    /// `TinyMCEConfig::setTheme()`.
    pub fn set_theme(&self, theme: &str) {
        *self.theme.borrow_mut() = theme.to_string();
    }

    /// TinyMCEConfig::enablePlugins(): plugins not enabled yet
    pub fn enable_plugins(&self, plugins: &[(&str, Option<PluginPath>)]) {
        let mut list = self.plugins.borrow_mut();
        for (name, path) in plugins {
            if !list.iter().any(|(n, _)| n == name) {
                list.push((name.to_string(), path.clone()));
            }
        }
    }

    /// TinyMCEConfig::disablePlugins()
    pub fn disable_plugins(&self, plugins: &[&str]) {
        self.plugins.borrow_mut().retain(|(n, _)| !plugins.contains(&n.as_str()));
    }

    /// TinyMCEConfig::getPlugins()
    pub fn get_plugins(&self) -> Vec<(String, Option<PluginPath>)> {
        self.plugins.borrow().clone()
    }

    /// TinyMCEConfig::getInternalPlugins()
    pub fn get_internal_plugins(&self) -> Vec<String> {
        self.plugins.borrow().iter().filter(|(_, p)| p.is_none()).map(|(n, _)| n.clone()).collect()
    }

    /// TinyMCEConfig::getButtons(): the non-empty lines
    pub fn get_buttons(&self) -> Vec<(i64, Vec<String>)> {
        self.buttons.borrow().iter().filter(|(_, b)| !b.is_empty()).cloned().collect()
    }

    /// TinyMCEConfig::setButtonsForLine()
    pub fn set_buttons_for_line(&self, line: i64, buttons: &[&str]) {
        upsert(&mut self.buttons.borrow_mut(), line, buttons.iter().map(|b| b.to_string()).collect());
    }

    /// TinyMCEConfig::addButtonsToLine()
    pub fn add_buttons_to_line(&self, line: i64, buttons: &[&str]) {
        let mut lines = self.buttons.borrow_mut();
        if !lines.iter().any(|(l, _)| *l == line) {
            lines.push((line, vec![]));
        }
        if let Some((_, b)) = lines.iter_mut().find(|(l, _)| *l == line) {
            b.extend(buttons.iter().map(|b| b.to_string()));
        }
    }

    /// TinyMCEConfig::modifyButtons(): splice the first line that has `name`
    fn modify_buttons(&self, name: &str, offset: usize, del: usize, add: &[&str]) -> bool {
        for (_, buttons) in self.buttons.borrow_mut().iter_mut() {
            if let Some(idx) = buttons.iter().position(|b| b == name) {
                let start = (idx + offset).min(buttons.len());
                let end = (start + del).min(buttons.len());
                buttons.splice(start..end, add.iter().map(|b| b.to_string()));
                return true;
            }
        }
        false
    }

    /// TinyMCEConfig::insertButtonsBefore()
    pub fn insert_buttons_before(&self, before: &str, buttons: &[&str]) -> bool {
        self.modify_buttons(before, 0, 0, buttons)
    }

    /// TinyMCEConfig::insertButtonsAfter()
    pub fn insert_buttons_after(&self, after: &str, buttons: &[&str]) -> bool {
        self.modify_buttons(after, 1, 0, buttons)
    }

    /// TinyMCEConfig::removeButtons()
    pub fn remove_buttons(&self, buttons: &[&str]) {
        for b in buttons {
            self.modify_buttons(b, 0, 1, &[]);
        }
    }

    /// TinyMCEConfig::getConfig(): the options with the URLs, plugins, toolbar, CSS and language
    pub fn get_config(&self, engine: &Engine, req: &RequestContext) -> PhpValue {
        let mut settings = self.get_options();
        let absolute_base = req.absolute_base_url();
        settings.set("document_base_url", PhpValue::str(format!("{}/", absolute_base.trim_end_matches('/'))));
        // the base dir is a ModuleResource
        let tiny_mce_base_url = engine.module_resource_url(BASE_DIR);
        settings.set("baseURL", PhpValue::str(&tiny_mce_base_url));

        let mut plugins: Vec<(&str, PhpValue)> = vec![];
        let list = self.get_plugins();
        for (plugin, path) in &list {
            let path = match path {
                Some(PluginPath::Resource(res)) => absolute_url(&absolute_base, &engine.module_resource_url(res)),
                None => join_links(&[&tiny_mce_base_url, &format!("plugins/{plugin}/plugin.min.js")]),
                Some(PluginPath::Url(url)) if !is_absolute_url(url) => absolute_url(&absolute_base, url),
                Some(PluginPath::Url(url)) => url.clone(),
            };
            plugins.push((plugin.as_str(), PhpValue::Str(path)));
        }
        if !plugins.is_empty() {
            settings.set("external_plugins", PhpValue::assoc(plugins));
        }

        // Add buttons
        let buttons = self.get_buttons();
        let mut toolbar = PhpValue::arr();
        for (_, row_buttons) in &buttons {
            let row = row_buttons.join(" ");
            if buttons.len() > 1 {
                toolbar = toolbar.merge(&PhpValue::list(vec![PhpValue::Str(row)]));
            } else {
                toolbar = PhpValue::Str(row);
            }
        }
        settings.set("toolbar", toolbar);

        // Add editor css
        settings.set("content_css", PhpValue::list(self.get_editor_css(engine).into_iter().map(PhpValue::Str).collect()));

        // Set theme
        let mut theme = self.get_theme();
        if !is_absolute_url(&theme) {
            theme = join_links(&[&tiny_mce_base_url, &format!("themes/{theme}/theme.min.js")]);
        }
        settings.set("theme_url", PhpValue::Str(theme));

        init_image_size_presets(&mut settings, engine);

        // Set correct language for current locale
        if settings.get("language").is_none_or(PhpValue::is_null) {
            settings.set("language", PhpValue::str(get_tinymce_lang(engine)));
        }
        let lang_url = get_tinymce_lang_url(engine, &absolute_base);
        if !lang_url.is_empty() && settings.get("language_url").is_none_or(PhpValue::is_null) {
            settings.set("language_url", PhpValue::Str(lang_url));
        }
        settings
    }

    /// TinyMCEConfig::getEditorCSS(): the URLs of the content CSS
    fn get_editor_css(&self, engine: &Engine) -> Vec<String> {
        self.get_content_css(engine).iter().map(|css| engine.module_resource_url(css)).collect()
    }

    /// TinyMCEConfig::getContentCSS(): editor_css and the themed editor.css of the editor themes
    pub fn get_content_css(&self, engine: &Engine) -> Vec<String> {
        if let Some(css) = self.content_css.borrow().clone() {
            return css;
        }
        let mut editor: Vec<String> = EDITOR_CSS.iter().map(|c| c.to_string()).collect();
        // HTMLEditorConfig::getThemes() ?: SSViewer::get_themes()
        let themes = html_editor_config::get_themes();
        let themed = if themes.is_empty() {
            engine.loader.find_themed_css("editor")
        } else {
            engine.loader.find_themed_css_for("editor", &themes)
        };
        editor.extend(themed);
        editor
    }

    /// TinyMCEConfig::setContentCSS()
    pub fn set_content_css(&self, css: Vec<String>) {
        *self.content_css.borrow_mut() = Some(css);
    }

    /// TinyMCEConfig::getScriptURL()
    pub fn get_script_url(&self, engine: &Engine, req: &RequestContext) -> String {
        TinyMCECombinedGenerator::new(&engine.base_path).get_script_url(self, engine, req)
    }

    /// TinyMCEConfig::getTinyMCEResource(): the project path of base_dir
    pub fn get_tiny_mce_resource(&self) -> String {
        module_resource_path(BASE_DIR)
    }

    /// TinyMCEConfig::setFolderName(): the upload folder of the editor (Folder::find_or_make)
    pub fn set_folder_name(&self, ds: &framework::orm::DataStore, folder_name: &str) -> &Self {
        let folder = assets::upload::find_or_make_folder(ds, folder_name).ok().flatten();
        let folder_id = folder.map(|f| PhpValue::Int(f.id())).unwrap_or(PhpValue::Null);
        self.set_option("upload_folder_id", folder_id);
        self
    }

    /// TinyMCEConfig::provideI18nEntities() (i18nEntityProvider): PIXEL_WIDTH and the image size presets
    pub fn provide_i18n_entities() -> Vec<(String, String)> {
        let mut entities = vec![(format!("{TINY_MCE_CONFIG}.PIXEL_WIDTH"), "{width} pixels".to_string())];
        if let PhpValue::Array(presets) = image_size_presets() {
            for (_, preset) in presets.iter() {
                let (Some(i18n), Some(text)) = (preset.get("i18n"), preset.get("text")) else { continue };
                if !i18n.truthy() || !text.truthy() {
                    continue;
                }
                entities.push((i18n.to_php_string(), text.to_php_string()));
            }
        }
        entities
    }

    /// TinyMCEConfig::convertRuleSetToValidElements()
    fn convert_rule_set_to_valid_elements(ruleset: &HTMLEditorRuleSet) -> String {
        let mut valid_elements = vec![];
        let global_attributes = ruleset.get_global_rule().get_attribute_rules();
        if !global_attributes.is_empty() {
            valid_elements.push(format!("@{}", Self::convert_attribute_rules(&global_attributes)));
        }
        for (from, to) in ruleset.get_element_substitution_rules() {
            valid_elements.push(format!("{to}/{from}"));
        }
        for element_rule in ruleset.get_element_rules() {
            let mut rule = String::new();
            if element_rule.get_pad_empty() {
                rule.push('#');
            } else if element_rule.get_remove_if_empty() {
                rule.push('-');
            }
            let name = if element_rule.get_name_is_pattern() {
                HTMLEditorRuleSet::regex_to_pattern(element_rule.get_name())
            } else {
                element_rule.get_name().to_string()
            };
            rule.push_str(&name);
            if element_rule.get_remove_if_no_attributes() {
                rule.push('!');
            }
            rule.push_str(&Self::convert_attribute_rules(&element_rule.get_attribute_rules()));
            valid_elements.push(rule);
        }
        valid_elements.join(",")
    }

    /// TinyMCEConfig::convertAttributeRules()
    fn convert_attribute_rules(rules: &[&HTMLEditorAttributeRule]) -> String {
        if rules.is_empty() {
            return String::new();
        }
        let mut attrs = vec![];
        for rule in rules {
            let mut attr = if rule.get_is_required() { "!".to_string() } else { String::new() };
            let name = if rule.get_name_is_pattern() { HTMLEditorRuleSet::regex_to_pattern(rule.get_name()) } else { rule.get_name().to_string() };
            attr.push_str(&name);
            if let Some(default) = rule.get_default_value() {
                attr.push_str(&format!("={default}"));
            } else if let Some(forced) = rule.get_forced_value() {
                attr.push_str(&format!("~{forced}"));
            } else if !rule.get_valid_values().is_empty() {
                attr.push_str(&format!("<{}", rule.get_valid_values().join("?")));
            }
            attrs.push(attr);
        }
        format!("[{}]", attrs.join("|"))
    }

    /// TinyMCEConfig::parseElementRules(): TinyMCE valid_elements syntax into the rule set
    fn parse_element_rules(valid_elements: &str, ruleset: &mut HTMLEditorRuleSet) {
        static ELEMENT: OnceLock<regex::Regex> = OnceLock::new();
        static ATTR: OnceLock<regex::Regex> = OnceLock::new();
        let element_re = ELEMENT.get_or_init(|| regex::Regex::new(r"^([#+\-])?([^\[!/]+)(?:/([^\[!]+))?(?:(!?)\[([^\]]+)])?$").unwrap());
        let attr_re = ATTR.get_or_init(|| regex::Regex::new(r"^([!\-])?(\w+[\\:]:\w+|[^=~<]+)?(?:([=~<])(.*))?$").unwrap());
        for valid_element in valid_elements.split(',') {
            let Some(m) = element_re.captures(valid_element) else { continue };
            let group = |i: usize| m.get(i).map(|g| g.as_str());
            let prefix = group(1);
            let mut element_name = group(2).unwrap_or("").to_string();
            let alias = group(3).unwrap_or("");
            let attr_modifier = group(4);
            let attr_data = group(5);
            let element_name_is_pattern = HTMLEditorRuleSet::name_is_pattern(&element_name);
            if element_name_is_pattern {
                element_name = HTMLEditorRuleSet::pattern_to_regex(&element_name);
            }
            let is_global = element_name == "@";
            let mut element_rule = if is_global {
                ruleset.get_global_rule().clone()
            } else {
                HTMLEditorElementRule::new(&element_name, element_name_is_pattern, prefix == Some("#"), prefix == Some("-"), attr_modifier == Some("!"))
            };
            if let Some(attr_data) = attr_data.filter(|a| !a.is_empty()) {
                for attr in attr_data.split('|') {
                    let Some(am) = attr_re.captures(attr) else { continue };
                    let ag = |i: usize| am.get(i).map(|g| g.as_str());
                    let attr_type = ag(1);
                    let mut attr_name = ag(2).map(|n| regex::Regex::new(r"[\\:]:").unwrap().replace_all(n, ":").into_owned()).unwrap_or_default();
                    let attr_name_is_pattern = HTMLEditorRuleSet::name_is_pattern(&attr_name);
                    let value_prefix = ag(3);
                    if attr_name_is_pattern {
                        attr_name = HTMLEditorRuleSet::pattern_to_regex(&attr_name);
                    }
                    if attr_type == Some("-") {
                        element_rule.remove_attribute_rule(&attr_name);
                        continue;
                    }
                    let raw = ag(4);
                    let (value_type, value) = match value_prefix {
                        Some("=") => (VALUE_DEFAULT, raw.map(|v| RuleValue::One(v.into())).unwrap_or(RuleValue::List(vec![]))),
                        Some("~") => (VALUE_FORCED, raw.map(|v| RuleValue::One(v.into())).unwrap_or(RuleValue::List(vec![]))),
                        Some("<") => (VALUE_VALID, RuleValue::List(raw.unwrap_or("").split('?').map(str::to_string).collect())),
                        _ => (VALUE_VALID, raw.map(|v| RuleValue::One(v.into())).unwrap_or(RuleValue::List(vec![]))),
                    };
                    let Ok(mut attr_rule) = HTMLEditorAttributeRule::new(&attr_name, attr_name_is_pattern, value, value_type) else { continue };
                    if attr_type == Some("!") {
                        attr_rule.set_is_required(true);
                    }
                    element_rule.add_attribute_rule(attr_rule);
                }
            }
            if is_global {
                *ruleset.get_global_rule_mut() = element_rule;
                continue;
            }
            ruleset.add_element_rule(element_rule);
            if !alias.is_empty() {
                let _ = ruleset.add_element_substitution_rule(alias, &element_name);
            }
        }
    }
}

/// Director::is_absolute_url()
fn is_absolute_url(url: &str) -> bool {
    let url = url.trim_start();
    url.starts_with("//") || url.find("://").is_some_and(|i| url[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) && i > 0)
}

/// ModuleResourceLoader::resolveResource()->getRelativePath(): the project path of `vendor/module:path`
pub fn module_resource_path(res: &str) -> String {
    match res.split_once(':') {
        Some((module, path)) => format!("vendor/{}/{}", module.trim(), path.trim()),
        None => res.to_string(),
    }
}

/// TinyMCEConfig::initImageSizePresets()
fn init_image_size_presets(settings: &mut PhpValue, engine: &Engine) {
    if settings.get("image_size_presets").is_none_or(PhpValue::is_empty) {
        settings.set("image_size_presets", image_size_presets());
    }
    let mut presets = settings.get("image_size_presets").cloned().unwrap_or(PhpValue::arr());
    if let PhpValue::Array(list) = &mut presets {
        for (_, preset) in list.iter_mut() {
            if let Some(w) = preset.get("width").map(PhpValue::to_int) {
                preset.set("width", PhpValue::Int(w));
            }
            if let Some(key) = preset.get("i18n").map(PhpValue::to_php_string) {
                let default = preset.get("text").map(PhpValue::to_php_string).unwrap_or_default();
                preset.set("text", PhpValue::Str(engine.t(&key, &default, &[])));
            } else if preset.get("text").is_none_or(PhpValue::is_empty) && preset.get("width").is_some() {
                let injection: Vec<(String, String)> = preset.entries().iter().map(|(k, v)| (k.to_value().to_php_string(), v.to_php_string())).collect();
                let injection: Vec<(&str, String)> = injection.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                preset.set("text", PhpValue::Str(engine.t(&format!("{TINY_MCE_CONFIG}.PIXEL_WIDTH"), "{width} pixels", &injection)));
            }
        }
    }
    settings.set("image_size_presets", presets);
}

/// TinyMCEConfig::getTinymceLang()
pub fn get_tinymce_lang(engine: &Engine) -> &'static str {
    let locale = engine.locale();
    TINYMCE_LANG.iter().find(|(l, _)| *l == locale).map(|(_, t)| *t).unwrap_or("en")
}

/// TinyMCEConfig::getTinymceLangUrl()
pub fn get_tinymce_lang_url(engine: &Engine, absolute_base: &str) -> String {
    let lang = get_tinymce_lang(engine);
    if lang != "en" {
        return absolute_url(absolute_base, &engine.module_resource_url(&format!("{LANG_DIR}/{lang}.js")));
    }
    String::new()
}

impl HTMLEditorConfig for TinyMCEConfig {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn class_name(&self) -> &'static str {
        TINY_MCE_CONFIG
    }
    fn config_type(&self) -> &'static str {
        "tinyMCE"
    }
    fn get_schema_component(&self) -> &'static str {
        "TinyMceHtmlEditorField"
    }
    fn clone_config(&self) -> Rc<dyn HTMLEditorConfig> {
        Rc::new(self.clone())
    }
    /// TinyMCEConfig::getOption()
    fn get_option(&self, key: &str) -> PhpValue {
        self.options.borrow().get(key).cloned().unwrap_or(PhpValue::Null)
    }
    fn set_option(&self, key: &str, value: PhpValue) {
        self.options.borrow_mut().set(key, value);
    }
    fn get_options(&self) -> PhpValue {
        self.options.borrow().clone()
    }
    /// TinyMCEConfig::getAttributes(): data-config is the JSON of getConfig()
    fn get_attributes(&self) -> PhpValue {
        let config = with_current(|engine, req| self.get_config(engine, req)).expect("TinyMCEConfig needs a current render");
        html_editor_config::get_attributes(self).merge(&PhpValue::assoc(vec![("data-config", PhpValue::Str(config.json_encode()))]))
    }
    /// TinyMCEConfig::init(): the combined editor script
    fn init(&self, r: &Renderer) {
        let url = self.get_script_url(r.engine, r.req);
        r.requirements.borrow_mut().javascript(url);
    }
    /// TinyMCEConfig::getElementRuleSet()
    fn get_element_rule_set(&self) -> HTMLEditorRuleSet {
        let mut ruleset = HTMLEditorRuleSet::new();
        for key in ["valid_elements", "extended_valid_elements"] {
            let valid = self.get_option(key);
            if valid.truthy() {
                Self::parse_element_rules(&valid.to_php_string(), &mut ruleset);
            }
        }
        ruleset
    }
    /// TinyMCEConfig::setElementRuleSet()
    fn set_element_rule_set(&self, ruleset: HTMLEditorRuleSet) {
        self.set_option("valid_elements", PhpValue::Str(Self::convert_rule_set_to_valid_elements(&ruleset)));
        self.set_option("extended_valid_elements", PhpValue::str(""));
    }
    /// TinyMCEConfig::getConfigSchemaData(): editorjs is the combined script
    fn get_config_schema_data(&self) -> PhpValue {
        let mut data = html_editor_config::get_config_schema_data(self);
        let url = with_current(|engine, req| self.get_script_url(engine, req)).expect("TinyMCEConfig needs a current render");
        data.set("editorjs", PhpValue::Str(url));
        data
    }
    fn get_rows(&self) -> Option<i64> {
        self.rows.get()
    }
    /// TinyMCEConfig::setRows(): the editor height
    fn set_rows(&self, num_rows: i64) {
        self.rows.set(Some(num_rows));
        let height = num_rows * fixed_row_height();
        if height != 0 {
            self.set_option("height", PhpValue::str("auto"));
            self.set_option("row_height", PhpValue::Str(format!("{height}px")));
        }
    }
}
