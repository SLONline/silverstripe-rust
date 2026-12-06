//! SilverStripe\ORM\UniqueKey\UniqueKeyService: `{ShortClass}-{ID}-{md5}`; an unsaved object gets
//! a random ID part.

use md5::{Digest, Md5};

use super::unique_key_interface::UniqueKeyInterface;
use crate::control::session::random_hex;
use crate::core::class_info::ClassInfo;
use crate::orm::data_object::DataObject;
use crate::php_serialize::PhpValue;

/// `SilverStripe\ORM\UniqueKey\UniqueKeyService`: the default UniqueKeyInterface.
#[derive(Clone, Copy, Debug, Default)]
pub struct UniqueKeyService;

impl UniqueKeyService {
    /// The key for a given ID part (generateKey() after the ID was chosen)
    pub fn key_for(class: &str, class_name_field: &str, id: &str, key_components: &PhpValue) -> String {
        let short = ClassInfo::short_name(class);
        let components = key_components.json_encode();
        let hash: String = Md5::digest(format!("{components}{class_name_field}{id}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        format!("{short}-{id}-{hash}")
    }
}

impl UniqueKeyInterface for UniqueKeyService {
    fn generate_key(&self, object: &DataObject, key_components: &PhpValue) -> String {
        let id = if object.is_in_db() { object.id().to_string() } else { random_hex(16) };
        let class_name = object.get_field("ClassName").to_php_string();
        Self::key_for(object.class(), &class_name, &id, key_components)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_matches_php() {
        let k = UniqueKeyService::key_for("SilverStripe\\Security\\Member", "SilverStripe\\Security\\Member", "1", &PhpValue::list(vec![]));
        assert_eq!(k, "Member-1-7fed7aeb50d0c0fc823528859c3a562d");
        let c = PhpValue::assoc(vec![("a", PhpValue::str("Stage.Live"))]);
        let k = UniqueKeyService::key_for("SilverStripe\\Security\\Member", "SilverStripe\\Security\\Member", "1", &c);
        assert_eq!(k, "Member-1-bd15b3949088581405b5d382892bd2c8");
    }
}
