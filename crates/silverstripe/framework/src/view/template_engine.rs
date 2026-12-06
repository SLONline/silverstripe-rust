//! TemplateEngine (framework/src/View/TemplateEngine.php): the interface SSViewer renders through.
//! The `.ss` implementation lives in silverstripe/template-engine.

use std::any::Any;
use std::collections::HashMap;
use std::path::Path;

use super::render::Renderer;
use super::value::Value;
use super::Template;

/// `SilverStripe\View\TemplateEngine` (interface): compiles and renders templates for SSViewer.
pub trait TemplateEngine: Send + Sync {
    /// Compile template source (cached by the Engine per file)
    fn compile(&self, path: &Path, src: &str) -> Result<Box<dyn Any + Send + Sync>, String>;
    /// Render a compiled template with `item` as the top scope and `overlay` values
    fn render(&self, r: &Renderer, tpl: &Template, item: Value, overlay: HashMap<String, Value>) -> String;
}
