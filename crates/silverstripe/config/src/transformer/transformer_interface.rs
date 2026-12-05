//! `SilverStripe\Config\Transformer\TransformerInterface`

use crate::collections::mutable_config_collection_interface::MutableConfigCollectionInterface;

pub trait TransformerInterface {
    /// transform($collection): adds this transformer's config to the collection
    fn transform(&mut self, collection: &mut dyn MutableConfigCollectionInterface);
}
