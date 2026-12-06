//! `SilverStripe\View\Embed\Embeddable`: the media of a URL that can be embedded

use crate::view::simple_resource_url_generator::SimpleResourceURLGenerator;

use super::embed_container::EmbedError;

/// `SilverStripe\View\Embed\Embeddable` (interface): embeddable media of a URL.
pub trait Embeddable {
    /// Get width of this Embeddable
    fn get_width(&self) -> Result<i64, EmbedError>;
    /// Get height of this Embeddable
    fn get_height(&self) -> Result<i64, EmbedError>;
    /// Get preview url
    fn get_preview_url(&self, generator: &SimpleResourceURLGenerator) -> Result<String, EmbedError>;
    /// Get the name of the media
    fn get_name(&self) -> Result<String, EmbedError>;
    /// Get Embeddable type: 'rich', 'video', 'photo' or 'link'
    fn get_type(&self) -> Result<&'static str, EmbedError>;
    /// Validate the Embeddable
    fn validate(&self) -> Result<bool, EmbedError>;
}
