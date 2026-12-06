//! `SilverStripe\ORM\FieldType\DBIp` – a DBVarchar validated by the IpFieldValidator (`field_validators`
//! config).

use super::db_field::{DBFieldBase, DBFieldTrait, DB_FIELD};
use super::db_string::{DBStringTrait, DB_STRING};
use super::db_varchar::{db_varchar_forward, DBVarchar, DBVarcharTrait, DB_VARCHAR};
use crate::php_serialize::PhpValue;

/// DBIp::class
pub const DB_IP: &str = "SilverStripe\\ORM\\FieldType\\DBIp";

/// `SilverStripe\ORM\FieldType\DBIp`: an IP address.
#[derive(Clone, Debug)]
pub struct DBIp {
    /// The DBVarchar properties (the PHP parent class).
    pub varchar: DBVarchar,
}

impl DBIp {
    /// __construct() (DBVarchar's)
    pub fn new(name: Option<&str>, size: i64, options: Vec<(String, PhpValue)>) -> DBIp {
        let mut f = DBIp { varchar: DBVarchar::alloc(name, size) };
        f.init(super::db_string::construct_options(options));
        f
    }
}

impl DBFieldTrait for DBIp {
    fn base(&self) -> &DBFieldBase {
        &self.varchar.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.varchar.base
    }
    fn class(&self) -> &'static str {
        DB_IP
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_IP, DB_VARCHAR, DB_STRING, DB_FIELD].contains(&class)
    }
    db_varchar_forward!(@all);
}

impl DBStringTrait for DBIp {}

impl DBVarcharTrait for DBIp {
    fn varchar(&self) -> &DBVarchar {
        &self.varchar
    }
}
