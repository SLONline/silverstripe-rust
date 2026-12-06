//! `SilverStripe\ORM\FieldType\DBPolymorphicRelationAwareForeignKey` – a DBPolymorphicForeignKey that
//! also stores the name of the has_many relation (`Relation`, Varchar) it belongs to.

use super::db_composite::{DBCompositeBase, DBCompositeTrait, DB_COMPOSITE};
use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_polymorphic_foreign_key::{self, db_polymorphic_foreign_key_forward, DBPolymorphicForeignKey, DBPolymorphicForeignKeyTrait, DB_POLYMORPHIC_FOREIGN_KEY};
use crate::php_serialize::PhpValue;

/// DBPolymorphicRelationAwareForeignKey::class
pub const DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY: &str = "SilverStripe\\ORM\\FieldType\\DBPolymorphicRelationAwareForeignKey";

/// `SilverStripe\ORM\FieldType\DBPolymorphicRelationAwareForeignKey`: a polymorphic has_one with its relation name.
#[derive(Clone, Debug)]
pub struct DBPolymorphicRelationAwareForeignKey {
    /// The DBPolymorphicForeignKey properties (the PHP parent class).
    pub key: DBPolymorphicForeignKey,
}

impl DBPolymorphicRelationAwareForeignKey {
    /// __construct($name = null, $options = []) (DBField's)
    pub fn new(name: Option<&str>, options: Vec<(String, PhpValue)>) -> DBPolymorphicRelationAwareForeignKey {
        let mut f = DBPolymorphicRelationAwareForeignKey { key: DBPolymorphicForeignKey::alloc(name) };
        f.init(options);
        f
    }

    /// getRelationValue(): `string` (null is the TypeError, Err)
    pub fn get_relation_value(&self) -> Result<String, String> {
        match self.get_field("Relation") {
            PhpValue::Null | PhpValue::Array(_) | PhpValue::Object(..) => Err(format!(
                "TypeError: {DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY}::getRelationValue(): Return value must be of type string, {} returned",
                if self.get_field("Relation").is_null() { "null" } else { "array" }
            )),
            v => Ok(v.to_php_string()),
        }
    }

    /// setRelationValue($value, $markChanged = true)
    pub fn set_relation_value(&mut self, value: &str, mark_changed: bool) {
        self.set_field("Relation", PhpValue::str(value), mark_changed).expect("Relation is a composite field");
    }
}

impl DBFieldTrait for DBPolymorphicRelationAwareForeignKey {
    fn base(&self) -> &DBFieldBase {
        &self.key.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.key.base
    }
    fn class(&self) -> &'static str {
        DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_POLYMORPHIC_RELATION_AWARE_FOREIGN_KEY, DB_POLYMORPHIC_FOREIGN_KEY, DB_COMPOSITE, DB_FIELD].contains(&class)
    }
    db_polymorphic_foreign_key_forward!();

    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        match method {
            "getrelationvalue" => Some(match self.get_relation_value() {
                Ok(v) => PhpValue::Str(v),
                Err(e) => panic!("{e}"),
            }),
            "setrelationvalue" => None,
            _ => db_polymorphic_foreign_key::call(self, method, args),
        }
    }
}

impl DBCompositeTrait for DBPolymorphicRelationAwareForeignKey {
    fn composite(&self) -> &DBCompositeBase {
        &self.key.composite
    }
    fn composite_mut(&mut self) -> &mut DBCompositeBase {
        &mut self.key.composite
    }
}

impl DBPolymorphicForeignKeyTrait for DBPolymorphicRelationAwareForeignKey {}

