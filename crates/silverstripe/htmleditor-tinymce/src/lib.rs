//! silverstripe/htmleditor-tinymce – TinyMCE as the HTML editor of HTMLEditorField.
//!
//! `register()` is the module's config: `_config/config.yml` (the 'cms' config is a TinyMCEConfig), the Injector
//! (`HTMLEditorConfig` is TinyMCEConfig) and `_config.php` (the customised 'cms' config). The LeftAndMain
//! requirements of config.yml are added by the application (admin is not a dependency of this module).

pub mod tiny_mce_combined_generator;
pub mod tiny_mce_config;
pub mod tiny_mce_script_generator;

use std::rc::Rc;

use framework::forms::html_editor::html_editor_config::{self, HTMLEditorConfig};
use framework::php_serialize::PhpValue;

use tiny_mce_config::{PluginPath, TinyMCEConfig, TINY_MCE_CONFIG};

/// Register TinyMCEConfig with the HTMLEditorConfig registry (config.yml, injector.yml, _config.php)
pub fn register() {
    html_editor_config::register_config_class(TINY_MCE_CONFIG, || Rc::new(TinyMCEConfig::new()) as Rc<dyn HTMLEditorConfig>);
    html_editor_config::set_injector_class(TINY_MCE_CONFIG);
    html_editor_config::merge_default_config_definitions(&PhpValue::assoc(vec![(
        "cms",
        PhpValue::assoc(vec![("configClass", PhpValue::str(TINY_MCE_CONFIG))]),
    )]));
    html_editor_config::register_boot(config_php);
}

/// ModuleManifest::moduleExists()
fn module_exists(module: &str) -> bool {
    framework::default_base_path().join("vendor").join(module).join("composer.json").is_file()
}

/// `_config.php`: the default 'cms' config
fn config_php() {
    let editor_config = html_editor_config::get(Some("cms"));
    let Some(editor_config) = TinyMCEConfig::downcast(&editor_config) else { return };
    editor_config.set_options(&PhpValue::assoc(vec![
        ("friendly_name", PhpValue::str("Default CMS")),
        ("priority", PhpValue::str("50")),
        ("skin", PhpValue::str("silverstripe")),
        ("contextmenu", PhpValue::str("searchreplace | sslink anchor ssmedia ssembed inserttable | cell row column deletetable")),
        ("use_native_selects", PhpValue::Bool(false)),
    ]));
    editor_config.insert_buttons_after("table", &["anchor"]);

    // $module->getResource(...)
    let resource = |path: &str| Some(PluginPath::Resource(format!("silverstripe/htmleditor-tinymce:{path}")));
    let mut plugins: Vec<(&str, Option<PluginPath>)> = vec![];
    if module_exists("silverstripe/admin") {
        plugins.push(("sslink", resource("client/dist/js/TinyMCE_sslink.js")));
        plugins.push(("sslinkexternal", resource("client/dist/js/TinyMCE_sslink-external.js")));
        plugins.push(("sslinkemail", resource("client/dist/js/TinyMCE_sslink-email.js")));
        plugins.push(("sslinkphone", resource("client/dist/js/TinyMCE_sslink-phone.js")));
        editor_config.remove_buttons(&["anchor"]);
        editor_config.insert_buttons_after("sslink", &["anchor"]);
    }
    if module_exists("silverstripe/asset-admin") {
        plugins.push(("ssmedia", resource("client/dist/js/TinyMCE_ssmedia.js")));
        plugins.push(("ssembed", resource("client/dist/js/TinyMCE_ssembed.js")));
        plugins.push(("sslinkfile", resource("client/dist/js/TinyMCE_sslink-file.js")));
        editor_config.insert_buttons_after("table", &["ssmedia"]);
        editor_config.insert_buttons_after("ssmedia", &["ssembed"]);
    }
    if module_exists("silverstripe/cms") {
        plugins.push(("sslinkinternal", resource("client/dist/js/TinyMCE_sslink-internal.js")));
        plugins.push(("sslinkanchor", resource("client/dist/js/TinyMCE_sslink-anchor.js")));
    }
    if !plugins.is_empty() {
        editor_config.enable_plugins(&plugins);
    }
}
