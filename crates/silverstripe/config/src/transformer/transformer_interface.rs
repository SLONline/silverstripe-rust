//! `SilverStripe\Config\Transformer\TransformerInterface`

use crate::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;

/// `SilverStripe\Config\Transformer\TransformerInterface`: adds config from a source to a collection.
pub trait TransformerInterface {
    /// transform($collection): adds this transformer's config to the collection
    fn transform(&mut self, collection: &mut dyn MutableConfigCollectionInterface);
}
