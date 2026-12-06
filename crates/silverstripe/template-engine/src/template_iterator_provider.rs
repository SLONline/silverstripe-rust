//! `SilverStripe\TemplateEngine\TemplateIteratorProvider` (interface)

/// Provides `<% loop %>` iterator variables to templates.
pub trait TemplateIteratorProvider {
    /// Names of the template variables this provider answers
    fn get_template_iterator_variables() -> &'static [&'static str]
    where
        Self: Sized;

    /// Set the current position in the loop
    fn iterator_properties(&mut self, pos: usize, total_items: usize);
}
