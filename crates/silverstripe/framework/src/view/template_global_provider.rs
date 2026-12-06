//! `SilverStripe\View\TemplateGlobalProvider` (interface) – a class that adds variables (`$Name`) to
//! every template

/// `TemplateGlobalProvider` (PHP interface): provides global template variables.
pub trait TemplateGlobalProvider {
    /// get_template_global_variables(): the names (`'Name'`, or `'Name' => 'method'`) of the globals
    fn get_template_global_variables() -> Vec<(&'static str, &'static str)>;
}
