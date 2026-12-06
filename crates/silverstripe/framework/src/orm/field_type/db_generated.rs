//! `SilverStripe\ORM\FieldType\DBGenerated` – a generated column (`GENERATED ALWAYS AS (expr)`,
//! STORED or VIRTUAL): a wrapper around a child field (its failover) that every value, format and
//! schema method goes to; it is never written.

use super::db_composite::DB_COMPOSITE;
use super::db_field::{create_field_object, DBFieldBase, DBFieldTrait, Record, DB_FIELD};
use crate::core::config::config::Config;
use crate::core::validation::validation_result::ValidationResult;
use crate::forms::form_field::FieldRc;
use crate::view::i18n::Translator;
use crate::orm::connect::db_schema_manager::{DBSchemaManager, FieldSpec, Parts};
use crate::orm::filters::search_filter::SearchFilter;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// DBGenerated::class
pub const DB_GENERATED: &str = "SilverStripe\\ORM\\FieldType\\DBGenerated";
/// DBGenerated::GENERATION_STORED
pub const GENERATION_STORED: &str = "STORED";
/// DBGenerated::GENERATION_VIRTUAL
pub const GENERATION_VIRTUAL: &str = "VIRTUAL";

/// `SilverStripe\ORM\FieldType\DBGenerated`: a generated column wrapping a child field.
pub struct DBGenerated {
    /// The DBField properties (name, value, options, …).
    pub base: DBFieldBase,
    /// private DBField $childField (unset in the singleton made without arguments)
    pub child_field: Option<Box<dyn DBFieldTrait>>,
    /// private string $sqlExpression
    pub sql_expression: String,
    /// private string $generationType
    pub generation_type: String,
}

impl DBGenerated {
    /// __construct($name = null, $fieldSpec = '', $sqlExpression = '', $generationType = VIRTUAL);
    /// Err is the InvalidArgumentException
    pub fn new(name: Option<&str>, field_spec: &str, sql_expression: &str, generation_type: &str) -> Result<DBGenerated, String> {
        if generation_type != GENERATION_STORED && generation_type != GENERATION_VIRTUAL {
            return Err("InvalidArgumentException: $generationType must be \"STORED\" or \"VIRTUAL\"".into());
        }
        let mut f = DBGenerated { base: DBFieldBase::new(None), child_field: None, sql_expression: String::new(), generation_type: String::new() };
        if name.is_none() && field_spec.is_empty() && sql_expression.is_empty() {
            // DataObjectSchema needs to be able to make a singleton with no args: skip the parent
            // constructor (it calls setValue() even though there is no value)
            return Ok(f);
        } else if field_spec.is_empty() || sql_expression.is_empty() {
            return Err("InvalidArgumentException: $fieldSpec and $sqlExpression must not be empty".into());
        }
        f.sql_expression = sql_expression.to_string();
        f.generation_type = generation_type.to_string();
        f.child_field = Some(create_field_object(field_spec, PhpValue::Null, name)?);
        f.validate_child_field_class()?;
        f.base.name = name.map(String::from);
        let value = f.get_default_value();
        f.try_set_value(value, None, false)?;
        Ok(f)
    }

    /// getChildField()
    pub fn get_child_field(&self) -> &dyn DBFieldTrait {
        self.child_field.as_deref().expect("DBGenerated::$childField must not be accessed before initialization")
    }

    fn child_mut(&mut self) -> &mut dyn DBFieldTrait {
        self.child_field.as_deref_mut().expect("DBGenerated::$childField must not be accessed before initialization")
    }

    /// validateChildFieldClass() (private): none of `invalid_child_field_types`, and a getFieldSpec()
    /// method (every ported class but the composites has one)
    fn validate_child_field_class(&self) -> Result<(), String> {
        let child = self.get_child_field();
        for invalid in Config::for_class(DB_GENERATED).get_strings("invalid_child_field_types") {
            if child.is_a(invalid.trim_start_matches('\\')) {
                return Err(format!("InvalidArgumentException: Cannot create a generated field based on class '{}'.", child.class()));
            }
        }
        if child.is_a(DB_COMPOSITE) {
            return Err(format!(
                "InvalidArgumentException: Cannot create a generated field based on class '{}' - it needs a 'getFieldSpec' method.",
                child.class()
            ));
        }
        Ok(())
    }
}

impl DBFieldTrait for DBGenerated {
    fn base(&self) -> &DBFieldBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut DBFieldBase {
        &mut self.base
    }
    fn class(&self) -> &'static str {
        DB_GENERATED
    }
    fn is_a(&self, class: &str) -> bool {
        [DB_GENERATED, DB_FIELD].contains(&class)
    }

    /// requireField(): the child's spec as a generated column
    fn require_field(&self, sm: &mut dyn DBSchemaManager) {
        let child = self.get_child_field();
        let spec = match child.get_field_spec(sm) {
            Some(FieldSpec::Str(s)) => {
                let parts = Parts { default: Some(child.get_default_value()).filter(|d| !d.is_null()), ..Default::default() };
                FieldSpec::Str(sm.make_generated(&s, &parts, &self.sql_expression, &self.generation_type))
            }
            Some(FieldSpec::Arr { ty, parts, .. }) => {
                FieldSpec::Arr { ty, parts, generated: Some((self.sql_expression.clone(), self.generation_type.clone())) }
            }
            None => panic!("Call to undefined method {}::getFieldSpec()", child.class()),
        };
        sm.require_field(&self.get_table().unwrap_or_default(), &self.get_name(), &spec);
    }

    /// scaffoldFormField(): the child's, read only
    fn scaffold_form_field(&self, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
        let field = self.get_child_field().scaffold_form_field(title, e).expect("DBGenerated::scaffoldFormField(): the child field has no form field");
        let readonly = field.borrow().perform_readonly_transformation();
        Some(readonly)
    }

    fn scaffold_search_field(&self, title: Option<PhpValue>, e: &Engine) -> Option<FieldRc> {
        self.get_child_field().scaffold_search_field(title, e)
    }

    fn default_search_filter(&self, name: Option<&str>) -> Option<Box<dyn SearchFilter>> {
        self.get_child_field().default_search_filter(name)
    }

    /// getIndexType() / getIndexSpecs() are the child's
    fn index_field(&self) -> Option<&dyn DBFieldTrait> {
        Some(self.get_child_field())
    }

    fn get_schema_value(&self) -> PhpValue {
        self.get_child_field().get_schema_value()
    }

    fn get_value(&self) -> PhpValue {
        self.get_child_field().get_value()
    }

    fn get_array_value(&self) -> PhpValue {
        self.get_child_field().get_array_value()
    }

    fn get_default_value(&self) -> PhpValue {
        self.get_child_field().get_default_value()
    }

    fn set_value(&mut self, value: PhpValue, record: Option<Record>, mark_changed: bool) {
        if let Err(e) = self.try_set_value(value, record, mark_changed) {
            panic!("{e}");
        }
    }

    /// setValue(): the child's, then the own value
    fn try_set_value(&mut self, value: PhpValue, record: Option<Record>, mark_changed: bool) -> Result<(), String> {
        self.child_mut().try_set_value(value.clone(), record, mark_changed)?;
        self.base.value = value;
        Ok(())
    }

    fn set_array_value(&mut self, value: PhpValue) {
        self.child_mut().set_array_value(value.clone());
        self.base.array_value = value;
    }

    fn set_default_value(&mut self, default_value: PhpValue) {
        self.child_mut().set_default_value(default_value.clone());
        self.base.default_value = default_value;
    }

    fn set_name(&mut self, name: &str) -> Result<(), String> {
        self.child_mut().set_name(name)?;
        super::db_field::parent::set_name(&mut self.base, name)
    }

    fn set_table(&mut self, table_name: &str) {
        self.child_mut().set_table(table_name);
        self.base.table_name = Some(table_name.to_string());
    }

    fn null_value(&self) -> PhpValue {
        self.get_child_field().null_value()
    }

    fn exists(&self) -> bool {
        self.get_child_field().exists()
    }

    fn to_string(&self) -> String {
        self.get_child_field().to_string()
    }

    fn for_template(&self) -> String {
        self.get_child_field().for_template()
    }

    fn htmlatt(&self) -> String {
        self.get_child_field().htmlatt()
    }

    fn urlatt(&self) -> String {
        self.get_child_field().urlatt()
    }

    fn rawurlatt(&self) -> String {
        self.get_child_field().rawurlatt()
    }

    fn att(&self) -> String {
        self.get_child_field().att()
    }

    fn raw(&self) -> PhpValue {
        self.get_child_field().raw()
    }

    fn js(&self) -> String {
        self.get_child_field().js()
    }

    fn json(&self) -> String {
        self.get_child_field().json()
    }

    fn html(&self) -> String {
        self.get_child_field().html()
    }

    fn xml(&self) -> String {
        self.get_child_field().xml()
    }

    fn cdata(&self) -> String {
        self.get_child_field().cdata()
    }

    fn debug(&self) -> String {
        self.get_child_field().debug()
    }

    fn scalar_value_only(&self) -> bool {
        self.get_child_field().scalar_value_only()
    }

    /// validate(): the child's
    fn validate_with(&self, t: &Translator) -> Result<ValidationResult, String> {
        self.get_child_field().validate_with(t)
    }

    /// writeToManipulation(): none (generated columns can't be updated manually)
    fn write_to_manipulation(&self, _fields: &mut Vec<(String, PhpValue)>) {}

    /// the child's methods (its failover)
    fn call(&self, method: &str, args: &[PhpValue]) -> Option<PhpValue> {
        match method {
            "getindextype" | "getindexspecs" | "getdefaultvalue" | "getname" | "gettable" | "getoptions" | "getminvalue" | "getmaxvalue" => super::db_field::parent::call(self, method, args),
            _ => self.get_child_field().call(method, args),
        }
    }
}
