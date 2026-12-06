//! `SilverStripe\ORM\FieldType\DBUrl` – a DBVarchar validated by the UrlFieldValidator
//! (`field_validators` config), scaffolded as an UrlField.

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{DBStringTrait, DB_STRING};
use super::db_varchar::{db_varchar_forward, DBVarchar, DBVarcharTrait, DB_VARCHAR};
use crate::forms::url_field::UrlField;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::text_field::TextField;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBUrl::class
pub const DB_URL: &str = "SilverStripe\\ORM\\FieldType\\DBUrl";

/// `SilverStripe\ORM\FieldType\DBUrl`: a URL.
#[derive(Clone, Debug)]
pub struct DBUrl {
    /// The DBVarchar properties (the PHP parent class).
    pub varchar: DBVarchar,
}

impl DBUrl {
    /// __construct() (DBVarchar's)
    pub fn new(name: Option<&str>, size: i64, options: Vec<(String, PhpValue)>) -> DBUrl {
        let mut f = DBUrl { varchar: DBVarchar::alloc(name, size) };
        f.init(super::db_string::construct_options(options));
        f
    }
}

impl DBFieldTrait for DBUrl {
    fn base(&self) -> &DBFieldBase {
        &self.varchar.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.varchar.base
    }
    fn class(&self) -> &'static str {
        DB_URL
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_URL, DB_VARCHAR, DB_STRING, DB_FIELD].contains(&class)
    }
    super::db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
    db_varchar_forward!(require_field, get_field_spec, validator_arg, call);

    /// scaffoldFormField(): an UrlField of the field's size
    fn scaffold_form_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(UrlField::new(&self.get_name(), title, PhpValue::str(""), Some(self.get_size()))))
    }

    /// scaffoldSearchField(): a TextField
    fn scaffold_search_field(&self, title: Option<PhpValue>, _e: &Engine) -> Option<FieldRc> {
        Some(rc(TextField::new(&self.get_name(), title, PhpValue::str(""), None)))
    }
}

impl DBStringTrait for DBUrl {}

impl DBVarcharTrait for DBUrl {
    fn varchar(&self) -> &DBVarchar {
        &self.varchar
    }
}

