//! `SilverStripe\ORM\FieldType\DBVarchar` – a variable-length string of up to `size` characters
//! (255 by default), a `varchar` column. Its subclasses (DBEmail, DBUrl, …) embed it and take its
//! methods through [`DBVarcharTrait`] and `db_varchar_forward!`.

use super::db_field::{DBFieldBase, DBFieldTrait};
use super::db_string::{self, DBStringTrait};
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::nullable_field::NullableField;
use crate::forms::text_field::TextField;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBVarchar::class
pub const DB_VARCHAR: &str = "SilverStripe\\ORM\\FieldType\\DBVarchar";

/// `SilverStripe\ORM\FieldType\DBVarchar`: a string of up to `size` characters.
#[derive(Clone, Debug)]
pub struct DBVarchar {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// protected int $size
    pub size: i64,
}

impl DBVarchar {
    /// __construct($name = null, $size = 255, $options = [])
    pub fn new(name: Option<&str>, size: i64, options: Vec<(String, PhpValue)>) -> DBVarchar {
        let mut f = DBVarchar::alloc(name, size);
        f.init(db_string::construct_options(options));
        f
    }

    /// the properties DBVarchar::__construct() sets before DBString::__construct()
    pub fn alloc(name: Option<&str>, size: i64) -> DBVarchar {
        DBVarchar { base: DBFieldBase::new(name), size: if size != 0 { size } else { 255 } }
    }
}

/// DBVarchar's own methods
pub trait DBVarcharTrait: DBStringTrait {
    /// The embedded DBVarchar properties.
    fn varchar(&self) -> &DBVarchar;

    /// getSize()
    fn get_size(&self) -> i64 {
        self.varchar().size
    }

    /// Initial(): the first byte and a dot (a multibyte first character is cut like PHP's `$value[0]`)
    fn initial(&self) -> String {
        if self.exists() {
            let value = self.raw().to_php_string();
            return String::from_utf8_lossy(&value.as_bytes()[..1]).into_owned() + ".";
        }
        String::new()
    }

    /// URL()
    fn url(&self) -> String {
        let value = self.raw().to_php_string();
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        if RE.get_or_init(|| regex::Regex::new(r"^[a-zA-Z]+://").unwrap()).is_match(&value) {
            return value;
        }
        format!("http://{value}")
    }

    /// RTF()
    fn rtf(&self) -> String {
        self.raw().to_php_string().replace('\n', "\\par ")
    }
}

/// DBVarchar::getFieldSpec() (`character set` / `collate` are the MySQLDatabase defaults the schema
/// manager adds)
pub fn get_field_spec<T: DBVarcharTrait + ?Sized>(this: &T) -> FieldSpec {
    let default = Some(this.get_default_value()).filter(|d| !d.is_null());
    FieldSpec::Arr {
        ty: "varchar".into(),
        parts: Parts { datatype: "varchar".into(), precision: Some(this.get_size().to_string()), default, ..Default::default() },
        generated: None,
    }
}

/// DBVarchar::requireField()
pub fn require_field<T: DBVarcharTrait + ?Sized>(this: &T, sm: &mut dyn DBSchemaManager) {
    let spec = this.get_field_spec(sm).unwrap_or_else(|| get_field_spec(this));
    sm.require_field(&this.get_table().unwrap_or_default(), &this.get_name(), &spec);
}

/// DBVarchar::scaffoldFormField(): a TextField of the field's size, in a NullableField without nullifyEmpty
pub fn scaffold_form_field<T: DBVarcharTrait + ?Sized>(this: &T, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
    // Set field with appropriate size
    let field = rc(TextField::new(&this.get_name(), title, PhpValue::str(""), Some(this.get_size())));
    // Allow the user to select if it's null instead of automatically assuming empty string is
    if !this.get_nullify_empty() {
        return Some(rc(NullableField::new(field, None, &e.i18n)));
    }
    Some(field)
}

/// DBVarchar's public methods by name (then DBString's)
pub fn call<T: DBVarcharTrait + ?Sized>(this: &T, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
    Some(match method {
        "getsize" => PhpValue::Int(this.get_size()),
        "initial" => PhpValue::Str(this.initial()),
        "url" => PhpValue::Str(this.url()),
        "rtf" => PhpValue::Str(this.rtf()),
        _ => return db_string::call(this, method, args),
    })
}

/// DBVarchar's arg calls (`getSize`) and DBField's
pub fn validator_arg<T: DBVarcharTrait + ?Sized>(this: &T, method: &str) -> Option<PhpValue> {
    match method {
        "getsize" => Some(PhpValue::Int(this.get_size())),
        "getnullifyempty" => Some(PhpValue::Bool(this.get_nullify_empty())),
        _ => super::db_field::parent::validator_arg(this, method),
    }
}

/// DBVarchar's overrides of DBField methods (with DBString's), for its subclasses
macro_rules! db_varchar_forward {
    ($($m:ident),* $(,)?) => { $( $crate::orm::field_type::db_varchar::db_varchar_forward!(@ $m); )* };
    (@require_field) => {
        fn require_field(&self, sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) {
            $crate::orm::field_type::db_varchar::require_field(self, sm)
        }
    };
    (@get_field_spec) => {
        fn get_field_spec(&self, _sm: &mut dyn $crate::orm::connect::db_schema_manager::DBSchemaManager) -> Option<$crate::orm::connect::db_schema_manager::FieldSpec> {
            Some($crate::orm::field_type::db_varchar::get_field_spec(self))
        }
    };
    (@scaffold_form_field) => {
        fn scaffold_form_field(&self, title: Option<$crate::php_serialize::PhpValue>, e: &$crate::view::Engine) -> Option<$crate::forms::form_field::FieldRc> {
            $crate::orm::field_type::db_varchar::scaffold_form_field(self, title, e)
        }
    };
    (@validator_arg) => {
        fn validator_arg(&self, method: &str) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_varchar::validator_arg(self, method)
        }
    };
    (@call) => {
        fn call(&self, method: &str, args: &[$crate::php_serialize::PhpValue]) -> Option<$crate::php_serialize::PhpValue> {
            $crate::orm::field_type::db_varchar::call(self, method, args)
        }
    };
    (@all) => {
        $crate::orm::field_type::db_string::db_string_forward!(set_options, exists, prep_value_for_db, write_to_manipulation, for_template);
        $crate::orm::field_type::db_varchar::db_varchar_forward!(require_field, get_field_spec, scaffold_form_field, validator_arg, call);
    };
}
pub(crate) use db_varchar_forward;

impl DBFieldTrait for DBVarchar {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_VARCHAR
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_VARCHAR, db_string::DB_STRING, super::db_field::DB_FIELD].contains(&class)
    }
    db_varchar_forward!(@all);
}

impl DBStringTrait for DBVarchar {}

impl DBVarcharTrait for DBVarchar {
    fn varchar(&self) -> &DBVarchar {
        self
    }
}
