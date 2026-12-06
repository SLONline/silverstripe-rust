//! `SilverStripe\TinyMCE\TinyMCEScriptGenerator` – generates the script that loads TinyMCE for a config.

use framework::control::RequestContext;
use framework::view::Engine;

use crate::tiny_mce_config::TinyMCEConfig;

/// `SilverStripe\TinyMCE\TinyMCEScriptGenerator`: produces the URL of the script that loads TinyMCE for a config.
pub trait TinyMCEScriptGenerator {
    /// TinyMCEScriptGenerator::getScriptURL()
    fn get_script_url(&self, config: &TinyMCEConfig, engine: &Engine, req: &RequestContext) -> String;
}
