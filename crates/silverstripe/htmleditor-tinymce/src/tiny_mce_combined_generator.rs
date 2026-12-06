//! `SilverStripe\TinyMCE\TinyMCECombinedGenerator` – the TinyMCE script of a config combined into one file
//! (`_tinymce/tinymce-{name}-{hash}.js`) in the public asset store, generated on first use (GeneratedAssets);
//! flush() removes them.

use framework::control::{make_relative, RequestContext};
use framework::forms::html_editor::html_editor_config;
use framework::view::dbfield::raw2js;
use framework::view::Engine;
use sha1::{Digest, Sha1};

use assets::flysystem::generated_assets::GeneratedAssets;
use framework::forms::html_editor::html_editor_config::HTMLEditorConfig;

use crate::tiny_mce_config::{module_resource_path, PluginPath, TinyMCEConfig};
use crate::tiny_mce_script_generator::TinyMCEScriptGenerator;

/// `private static $filename_base`
pub const FILENAME_BASE: &str = "_tinymce/tinymce-{name}-{hash}.js";

/// `TinyMCECombinedGenerator`: writes the combined TinyMCE script of a config to the generated assets.
pub struct TinyMCECombinedGenerator {
    /// Injector dependency AssetHandler (%$SilverStripe\Assets\Storage\GeneratedAssetHandler)
    asset_handler: GeneratedAssets,
}

/// A file to embed: a ModuleResource or a path relative to the base folder (both project-relative here)
#[derive(Clone)]
enum Resource {
    Module(String),
    Path(String),
}

impl TinyMCEScriptGenerator for TinyMCECombinedGenerator {
    /// TinyMCECombinedGenerator::getScriptURL(): the URL of the generated file of this config
    fn get_script_url(&self, config: &TinyMCEConfig, engine: &Engine, req: &RequestContext) -> String {
        // Build URL for this config based on named config and hash of settings
        let url = self.generate_filename(config);
        // Pass content generator
        self.get_asset_handler().get_content_url(&url, Some(&|| self.generate_content(config, engine, req))).unwrap_or_default()
    }
}

impl TinyMCECombinedGenerator {
    /// The generator with its injected GeneratedAssetHandler (the public asset store of `base`)
    pub fn new(base: &std::path::Path) -> TinyMCECombinedGenerator {
        TinyMCECombinedGenerator { asset_handler: GeneratedAssets::new(base) }
    }

    /// TinyMCECombinedGenerator::setAssetHandler(): assign backend store for generated assets
    pub fn set_asset_handler(&mut self, asset_handler: GeneratedAssets) -> &mut Self {
        self.asset_handler = asset_handler;
        self
    }

    /// TinyMCECombinedGenerator::getAssetHandler(): backend for assets
    pub fn get_asset_handler(&self) -> &GeneratedAssets {
        &self.asset_handler
    }

    /// TinyMCECombinedGenerator::flush() (Flushable): removes the folder of all generated scripts
    pub fn flush(base: &std::path::Path) {
        let dir = std::path::Path::new(FILENAME_BASE).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        TinyMCECombinedGenerator::new(base).get_asset_handler().remove_content(&dir);
    }

    /// TinyMCECombinedGenerator::generateContent(): TinyMCE, the language, plugins and theme in one script
    pub fn generate_content(&self, config: &TinyMCEConfig, engine: &Engine, req: &RequestContext) -> String {
        let base = &engine.base_path;
        let tinymce_dir = config.get_tiny_mce_resource();
        let mut files: Vec<Option<Resource>> = vec![];

        // Add core languages
        let language = config.get_option("language").to_php_string();
        if !language.is_empty() && language != "0" {
            files.push(resolve_relative_resource(base, &tinymce_dir, &format!("langs/{language}")));
        }

        // Add plugins, along with any plugin specific lang files
        for (plugin, path) in config.get_plugins() {
            match path {
                // Add external plugin
                Some(path) => {
                    let res = match path {
                        // Skip external urls; convert URLs to relative paths
                        PluginPath::Url(url) if !framework::control::is_site_url(&url, &req.host) => continue,
                        PluginPath::Url(url) => Resource::Path(make_relative(&url)),
                        PluginPath::Resource(r) => Resource::Module(module_resource_path(&r)),
                    };
                    // Ensure file exists
                    if resource_exists(base, &res) {
                        files.push(Some(res));
                    }
                }
                // Core tinymce plugin
                None => {
                    files.push(resolve_relative_resource(base, &tinymce_dir, &format!("plugins/{plugin}/plugin")));
                    if !language.is_empty() && language != "0" {
                        files.push(resolve_relative_resource(base, &tinymce_dir, &format!("plugins/{plugin}/langs/{language}")));
                    }
                }
            }
        }

        // Add themes
        let theme = config.get_theme();
        if !theme.is_empty() {
            files.push(resolve_relative_resource(base, &tinymce_dir, &format!("themes/{theme}/theme")));
            if !language.is_empty() && language != "0" {
                files.push(resolve_relative_resource(base, &tinymce_dir, &format!("themes/{theme}/langs/{language}")));
            }
        }

        // Process source files
        let files: Vec<Resource> = files.into_iter().flatten().collect();
        let lib_content = resolve_relative_resource(base, &tinymce_dir, "tinymce").and_then(|r| file_contents(base, &r)).unwrap_or_default();

        // Register vars for config
        let base_dir_js = raw2js(&req.absolute_base_url());
        let name = raw2js(&check_name(config));
        let mut buffer: Vec<String> = vec![];
        buffer.push(format!(
            "(function() {{\n  var baseTag = window.document.getElementsByTagName('base');\n  var baseURL = baseTag.length ? baseTag[0].baseURI : '{base_dir_js}';\n  var editorIdentifier = '{name}';"
        ));
        buffer.push(format!(
            "(function() {{\n  // Avoid double-registration\n  if (window.tinymce) {{\n    return;\n  }}\n\n  var tinyMCEPreInit = {{\n    base: baseURL,\n    suffix: '.min',\n  }};\n  {lib_content}\n}})();"
        ));

        // Load all tinymce script files into buffer
        for path in &files {
            buffer.push(file_contents(base, path).unwrap_or_default());
        }

        // Generate urls for all files (relative to base_dir)
        let file_urls: Vec<String> = files
            .iter()
            .map(|path| match path {
                Resource::Module(rel) => make_relative(&engine.resource_url(rel)),
                Resource::Path(p) => p.clone(),
            })
            .collect();

        // Mark all themes, plugins and languages as done
        let files_list = raw2js(&file_urls.join(","));
        buffer.push(format!("window.tinymce.each('{files_list}'.split(','),function(f){{tinymce.ScriptLoader.markDone(baseURL+f);}});"));
        buffer.push("})();".into());
        buffer.join("\n") + "\n"
    }

    /// TinyMCECombinedGenerator::generateFilename(): the config name and a hash of its attributes
    pub fn generate_filename(&self, config: &TinyMCEConfig) -> String {
        let mut hasher = Sha1::new();
        hasher.update(config.get_attributes().json_encode().as_bytes());
        let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        FILENAME_BASE.replace("{name}", &check_name(config)).replace("{hash}", &hash[..10])
    }
}

/// TinyMCECombinedGenerator::checkName(): the identifier the config is registered under, else 'custom'
fn check_name(config: &TinyMCEConfig) -> String {
    let this = config as *const TinyMCEConfig as *const ();
    for (id, _) in html_editor_config::get_available_configs_map() {
        let c = html_editor_config::get(Some(&id));
        if std::rc::Rc::as_ptr(&c) as *const () == this {
            return id;
        }
    }
    "custom".into()
}

/// TinyMCECombinedGenerator::resolveRelativeResource(): the first of `$resource`, `.min.js`, `.js` that exists
fn resolve_relative_resource(base: &std::path::Path, dir: &str, resource: &str) -> Option<Resource> {
    for ext in ["", ".min.js", ".js"] {
        let next = Resource::Module(format!("{}/{resource}{ext}", dir.trim_end_matches('/')));
        if resource_exists(base, &next) {
            return Some(next);
        }
    }
    None
}

/// TinyMCECombinedGenerator::resourceExists()
fn resource_exists(base: &std::path::Path, res: &Resource) -> bool {
    let (Resource::Module(p) | Resource::Path(p)) = res;
    !p.is_empty() && base.join(p).exists()
}

/// TinyMCECombinedGenerator::getFileContents(): the file without a UTF-8 BOM
fn file_contents(base: &std::path::Path, res: &Resource) -> Option<String> {
    let (Resource::Module(p) | Resource::Path(p)) = res;
    let bytes = std::fs::read(base.join(p)).ok()?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}
