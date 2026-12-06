//! `SilverStripe\ORM\FieldType\DBIndexable` – a field that can be indexed: the index types and the index
//! type and specs of the field. Every DBField implements it (through [`DBFieldTrait`]).
//!
//! [`DBFieldTrait`]: super::db_field::DBFieldTrait

use crate::orm::connect::db_schema_manager::IndexSpec;
use crate::php_serialize::PhpValue;

/// DBIndexable::TYPE_INDEX
pub const TYPE_INDEX: &str = "index";
/// DBIndexable::TYPE_UNIQUE
pub const TYPE_UNIQUE: &str = "unique";
/// DBIndexable::TYPE_FULLTEXT
pub const TYPE_FULLTEXT: &str = "fulltext";
/// DBIndexable::TYPE_DEFAULT
pub const TYPE_DEFAULT: &str = "index";

/// `SilverStripe\ORM\FieldType\DBIndexable`: a field that can be indexed.
pub trait DBIndexable {
    /// setIndexType($type): a boolean or one of the TYPE_* constants (InvalidArgumentException otherwise);
    /// DBField returns `$this` through its `string|bool` return type, i.e. `(string)$this`
    fn set_index_type(&mut self, type_: PhpValue) -> Result<String, String>;

    /// getIndexType(): the type, None for `false` (not indexed)
    fn get_index_type(&self) -> Option<String>;

    /// getIndexSpecs(): `['type' => …, 'columns' => […]]`, None when not indexed
    fn get_index_specs(&self) -> Option<IndexSpec>;
}
