//! `SilverStripe\Forms\FormField` – base of all form fields.
//!
//! PHP inheritance is modelled with one data struct per class (each subclass embeds its parent) and the
//! [`FormFieldTrait`] for the virtual methods. Every overridable PHP method has a free function in the file of the
//! class that defines it (`form_field::get_attributes(this)`, `text_field::get_attributes(this)` …); the trait
//! default calls the FormField version and a subclass's impl calls its own or its parent's function, so
//! `parent::getAttributes()` is a call of the parent's free function with the same `this`.
//!
//! Fields are shared like PHP objects: [`FieldRc`] = `Rc<RefCell<dyn FormFieldTrait>>`; a field knows its own
//! handle (`self_ref`, for rendering with itself as the template scope and for `setTabSet($this)`), its form
//! (`Weak<Form>`) and the FieldList that contains it.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::composite_field::CompositeField;
use super::field_list::{FieldList, FieldListWeak};
use super::form::Form;
use super::form_message::FormMessage;
use super::form_template_helper::FormTemplateHelper;
use super::validation::ValidationResult;
use crate::core::convert::raw2att;
use crate::core::validation::field_validation::field_validator::FieldValidator;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `$record->$relation()->setByIDList($ids)` of a relation field (TreeMultiselectField, SearchableDropdownTrait):
/// the ORM has no ManyManyList, so the code that builds the field gives the relation's writer
pub type SaveRelation = std::rc::Rc<dyn Fn(&crate::orm::DataStore, &mut crate::orm::data_object::DataObject, &[i64]) -> Result<(), crate::orm::data_object::OrmError>>;

/// A shared handle to a field (PHP object reference).
pub type FieldRc = Rc<RefCell<dyn FormFieldTrait>>;
/// A weak handle to a field.
pub type FieldWeak = Weak<RefCell<dyn FormFieldTrait>>;
/// `customise($properties)` values for Field() / FieldHolder()
pub type Props = HashMap<String, Value>;

/// `FormField::class`.
pub const FORM_FIELD: &str = "SilverStripe\\Forms\\FormField";

/// FormField::SCHEMA_DATA_TYPE_*
pub const SCHEMA_DATA_TYPE_STRING: &str = "String";
/// `FormField::SCHEMA_DATA_TYPE_HIDDEN`.
pub const SCHEMA_DATA_TYPE_HIDDEN: &str = "Hidden";
/// `FormField::SCHEMA_DATA_TYPE_TEXT`.
pub const SCHEMA_DATA_TYPE_TEXT: &str = "Text";
/// `FormField::SCHEMA_DATA_TYPE_HTML`.
pub const SCHEMA_DATA_TYPE_HTML: &str = "HTML";
/// `FormField::SCHEMA_DATA_TYPE_INTEGER`.
pub const SCHEMA_DATA_TYPE_INTEGER: &str = "Integer";
/// `FormField::SCHEMA_DATA_TYPE_DECIMAL`.
pub const SCHEMA_DATA_TYPE_DECIMAL: &str = "Decimal";
/// `FormField::SCHEMA_DATA_TYPE_MULTISELECT`.
pub const SCHEMA_DATA_TYPE_MULTISELECT: &str = "MultiSelect";
/// `FormField::SCHEMA_DATA_TYPE_SINGLESELECT`.
pub const SCHEMA_DATA_TYPE_SINGLESELECT: &str = "SingleSelect";
/// `FormField::SCHEMA_DATA_TYPE_DATE`.
pub const SCHEMA_DATA_TYPE_DATE: &str = "Date";
/// `FormField::SCHEMA_DATA_TYPE_DATETIME`.
pub const SCHEMA_DATA_TYPE_DATETIME: &str = "Datetime";
/// `FormField::SCHEMA_DATA_TYPE_TIME`.
pub const SCHEMA_DATA_TYPE_TIME: &str = "Time";
/// `FormField::SCHEMA_DATA_TYPE_BOOLEAN`.
pub const SCHEMA_DATA_TYPE_BOOLEAN: &str = "Boolean";
/// `FormField::SCHEMA_DATA_TYPE_CUSTOM`.
pub const SCHEMA_DATA_TYPE_CUSTOM: &str = "Custom";
/// `FormField::SCHEMA_DATA_TYPE_STRUCTURAL`.
pub const SCHEMA_DATA_TYPE_STRUCTURAL: &str = "Structural";
/// `FormField::SCHEMA_DATA_TYPE_STRUCTURAL_CUSTOM`.
pub const SCHEMA_DATA_TYPE_STRUCTURAL_CUSTOM: &str = "StructuralCustom";

/// FormField properties
#[derive(Clone)]
pub struct FormField {
    /// The field's own shared handle (set by `rc()`).
    pub self_ref: Option<FieldWeak>,
    /// `$form`: the form the field belongs to.
    pub form: Option<Weak<Form>>,
    /// `$inputType`: the `type` attribute of the input.
    pub input_type: String,
    /// `$name`.
    pub name: String,
    /// `$title`.
    pub title: PhpValue,
    /// `$value`.
    pub value: PhpValue,
    /// `$description`.
    pub description: Option<String>,
    /// `$extraClasses` (keyed by class, insertion order)
    pub extra_classes: Vec<String>,
    /// `$rightTitle`.
    pub right_title: Option<String>,
    /// `$leftTitle`.
    pub left_title: Option<String>,
    /// `$containerFieldList`: the FieldList that contains the field.
    pub container_field_list: Option<FieldListWeak>,
    /// `$readonly`.
    pub readonly: bool,
    /// `$disabled`.
    pub disabled: bool,
    /// `$autofocus`.
    pub autofocus: bool,
    /// `$customValidationMessage`.
    pub custom_validation_message: String,
    /// `$template`: custom template for Field().
    pub template: Option<String>,
    /// `$fieldHolderTemplate`: custom template for FieldHolder().
    pub field_holder_template: Option<String>,
    /// `$smallFieldHolderTemplate`: custom template for SmallFieldHolder().
    pub small_field_holder_template: Option<String>,
    /// `$schemaDataType`.
    pub schema_data_type: Option<String>,
    /// `$schemaComponent`: the React component of the field.
    pub schema_component: Option<String>,
    /// `$schemaData`: custom schema data merged over the defaults.
    pub schema_data: PhpValue,
    /// `$schemaState`: custom schema state merged over the defaults.
    pub schema_state: PhpValue,
    /// AttributesHTML::$attributes
    pub attributes: PhpValue,
    /// The field message (FormMessage trait state).
    pub message: FormMessage,
    /// `$titleTip`
    pub title_tip: Option<super::tip::Tip>,
}

impl FormField {
    /// FormField::__construct($name, $title = null, $value = null) – `value` is applied by the caller through
    /// the (virtual) setValue()
    pub fn new(name: &str, title: Option<PhpValue>) -> FormField {
        FormField {
            self_ref: None,
            form: None,
            input_type: "text".into(),
            name: name.into(),
            title: title.unwrap_or_else(|| PhpValue::Str(name_to_label(name))),
            value: PhpValue::Null,
            description: None,
            extra_classes: vec![],
            right_title: None,
            left_title: None,
            container_field_list: None,
            readonly: false,
            disabled: false,
            autofocus: false,
            custom_validation_message: String::new(),
            template: None,
            field_holder_template: None,
            small_field_holder_template: None,
            schema_data_type: None,
            schema_component: None,
            schema_data: PhpValue::arr(),
            schema_state: PhpValue::arr(),
            attributes: PhpValue::arr(),
            message: FormMessage::default(),
            title_tip: None,
        }
    }

    /// the field's own shared handle
    pub fn this(&self) -> FieldRc {
        self.self_ref.as_ref().and_then(Weak::upgrade).expect("form field is not wrapped with form_field::rc()")
    }

    /// `FormField::getForm()`.
    pub fn get_form(&self) -> Option<Rc<Form>> {
        self.form.as_ref().and_then(Weak::upgrade)
    }

    /// FormField::addExtraClass()
    pub fn add_extra_class(&mut self, class: &str) {
        for c in split_ws(class) {
            if !self.extra_classes.iter().any(|x| *x == c) {
                self.extra_classes.push(c);
            }
        }
    }

    /// FormField::removeExtraClass()
    pub fn remove_extra_class(&mut self, class: &str) {
        for c in split_ws(class) {
            self.extra_classes.retain(|x| *x != c);
        }
    }

    /// FormField::hasExtraClass()
    pub fn has_extra_class(&self, class: &str) -> bool {
        split_ws(class).iter().all(|c| self.extra_classes.contains(c))
    }

    /// AttributesHTML::setAttribute()
    pub fn set_attribute(&mut self, name: &str, value: impl Into<PhpValue>) {
        self.attributes.set(name, value.into());
    }
}

/// `preg_split('/\s+/', $class)`
pub fn split_ws(s: &str) -> Vec<String> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\s+").unwrap()).split(s).map(str::to_string).collect()
}

/// FormField::name_to_label()
pub fn name_to_label(field_name: &str) -> String {
    let label = if field_name.contains('.') {
        field_name.split('.').map(ucfirst).collect::<String>()
    } else {
        field_name.to_string()
    };
    static RE1: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE2: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re1 = RE1.get_or_init(|| regex::Regex::new(r"([A-Z])([a-z]+)").unwrap());
    let re2 = RE2.get_or_init(|| regex::Regex::new(r"([a-z])([A-Z]+)$").unwrap());
    let with_spaces = re1.replace_all(&label, |c: &regex::Captures| format!(" {}{}", c[1].to_lowercase(), &c[2]));
    let with_spaces = re2.replace_all(&with_spaces, "$1 $2");
    ucfirst(crate::view::dbfield::php_trim(&with_spaces))
}

/// PHP `ucfirst()` (ASCII only).
pub fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// Wrap a new field into its shared handle (the end of PHP `Field::create()`): sets `self_ref` and runs the
/// constructor steps that need `$this` as an object (CompositeField::setChildren, TabSet::setTabSet).
pub fn rc<T: FormFieldTrait + 'static>(field: T) -> FieldRc {
    let rc: FieldRc = Rc::new(RefCell::new(field));
    let weak = Rc::downgrade(&rc);
    rc.borrow_mut().base_mut().self_ref = Some(weak);
    let after = rc.borrow().after_construct();
    after(&rc);
    rc
}

/// `clone $field`: a shallow copy in a new handle (children lists stay shared, no after_construct)
pub fn rc_clone<T: FormFieldTrait + 'static>(field: T) -> FieldRc {
    let rc: FieldRc = Rc::new(RefCell::new(field));
    let weak = Rc::downgrade(&rc);
    rc.borrow_mut().base_mut().self_ref = Some(weak);
    rc
}

/// The virtual methods of FormField. Defaults are the FormField implementations (free functions below).
#[allow(unused_variables)]
pub trait FormFieldTrait: Any {
    /// The FormField data of the field.
    fn base(&self) -> &FormField;
    /// The FormField data of the field, mutable.
    fn base_mut(&mut self) -> &mut FormField;
    /// The field as a trait object.
    fn as_dyn(&self) -> &dyn FormFieldTrait;
    /// The field as `Any` (for downcasts).
    fn as_any(&self) -> &dyn Any;
    /// The field as mutable `Any` (for downcasts).
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// `clone $this` (see [`form_field_clone!`](crate::form_field_clone))
    fn clone_field(&self) -> FieldRc {
        panic!("clone of {} is not ported", self.class_ancestry()[0])
    }

    /// `ClassInfo::ancestry(static::class)` reversed, from the field's class up to FormField
    fn class_ancestry(&self) -> &'static [&'static str];

    /// constructor steps that need the shared handle (see [`rc`])
    fn after_construct(&self) -> fn(&FieldRc) {
        |_| {}
    }

    /// hook of CompositeField::push/unshift/insertBefore/insertAfter (TabSet sets the child's TabSet)
    fn before_insert_child(&self, child: &FieldRc) {}

    /// `instanceof CompositeField`
    fn as_composite(&self) -> Option<&CompositeField> {
        None
    }
    /// `instanceof CompositeField`, mutable.
    fn as_composite_mut(&mut self) -> Option<&mut CompositeField> {
        None
    }
    /// `instanceof ChildFieldManager`
    fn as_child_field_manager(&self) -> Option<&dyn super::child_field_manager::ChildFieldManager> {
        None
    }

    /// `FormField::getName()`.
    fn get_name(&self) -> String {
        self.base().name.clone()
    }
    /// `FormField::setName()`.
    fn set_name(&mut self, name: &str) {
        self.base_mut().name = name.into();
    }
    /// `FormField::getInputType()`.
    fn get_input_type(&self) -> String {
        self.base().input_type.clone()
    }
    /// `FormField::Value()` / `getValue()`.
    fn get_value(&self) -> PhpValue {
        self.base().value.clone()
    }
    /// `FormField::getFormattedValue()`.
    fn get_formatted_value(&self) -> PhpValue {
        self.get_value()
    }
    /// `FormField::dataValue()`: the value saved into a record.
    fn data_value(&self) -> PhpValue {
        self.base().value.clone()
    }
    /// FormField::saveInto($record): `$record->setCastedField($name, $this->dataValue())`
    /// (the dot syntax for relation fields is not ported)
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        record.set_casted_field(ds, &self.get_name(), self.data_value());
        Ok(())
    }
    /// the files of the request (`$_FILES` merged into the submitted data) that loadDataFrom() gives the
    /// field (`loaded`: the field is one of the saveable fields loadDataFrom() sets): FileField::$_FILES,
    /// FileUploadReceiver::extractUploadedFileData()
    fn receive_uploaded_files(&mut self, _files: &[(String, crate::control::request::UploadedFile)], _loaded: bool) {}
    /// whether saveInto() of the field saves a relation of the record (an UnsavedRelationList of a new record
    /// is written after the record: GridFieldDetailForm_ItemRequest saves these fields after write())
    fn saves_relation(&self, _record: &crate::orm::data_object::DataObject) -> bool {
        false
    }
    /// `FormField::setValue()`.
    fn set_value(&mut self, value: PhpValue) {
        self.base_mut().value = value;
    }
    /// `FormField::setSubmittedValue()`.
    fn set_submitted_value(&mut self, value: PhpValue) {
        set_submitted_value(self.as_dyn_mut(), value)
    }
    /// setValue($value, $data): the form data of Form::loadDataFrom() (only NullableField reads it)
    fn set_value_with_data(&mut self, value: PhpValue, _data: &PhpValue) {
        self.set_value(value)
    }
    /// setSubmittedValue($value, $data)
    fn set_submitted_value_with_data(&mut self, value: PhpValue, _data: &PhpValue) {
        self.set_submitted_value(value)
    }
    /// The field as a mutable trait object.
    fn as_dyn_mut(&mut self) -> &mut dyn FormFieldTrait;
    /// `FormField::Title()`.
    fn title(&self) -> PhpValue {
        self.base().title.clone()
    }
    /// `FormField::setTitle()`.
    fn set_title(&mut self, title: PhpValue) {
        self.base_mut().title = title;
    }
    /// `FormField::Type()`: the field type used as a CSS class (short class name without `Field`, lower-case).
    fn type_(&self) -> Option<String> {
        Some(type_(self.as_dyn()))
    }
    /// `FormField::extraClass()`.
    fn extra_class(&self) -> String {
        extra_class(self.as_dyn())
    }
    /// `FormField::ID()`.
    fn id(&self) -> String {
        FormTemplateHelper::generate_field_id(self.as_dyn())
    }
    /// `FormField::HolderID()`.
    fn holder_id(&self) -> String {
        FormTemplateHelper::generate_field_holder_id(self.as_dyn())
    }
    /// `FormField::getDefaultAttributes()`.
    fn get_default_attributes(&self) -> PhpValue {
        get_default_attributes(self.as_dyn())
    }
    /// `AttributesHTML::getAttributes()`: the default attributes merged with the custom ones.
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self.as_dyn())
    }
    /// `FormField::Field()`: renders the field.
    fn field(&self, r: &Renderer, props: Props) -> String {
        field(self.as_dyn(), r, props)
    }
    /// `FormField::FieldHolder()`: renders the field with its holder (label, message, description).
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        field_holder(self.as_dyn(), r, props)
    }
    /// `FormField::SmallFieldHolder()`.
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        small_field_holder(self.as_dyn(), r, props)
    }
    /// FormField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self.as_dyn())
    }
    /// FormField::performDisabledTransformation()
    fn perform_disabled_transformation(&self) -> FieldRc {
        perform_disabled_transformation(self.as_dyn())
    }
    /// FormField::Required()
    fn required(&self) -> bool {
        required(self.as_dyn())
    }
    /// `FormField::isComposite()`.
    fn is_composite(&self) -> bool {
        false
    }
    /// `FormField::hasData()`: whether the field holds a value (false for dataless fields).
    fn has_data(&self) -> bool {
        true
    }
    /// `FormField::isReadonly()`.
    fn is_readonly(&self) -> bool {
        self.base().readonly
    }
    /// `FormField::setReadonly()`.
    fn set_readonly(&mut self, readonly: bool) {
        self.base_mut().readonly = readonly;
    }
    /// `FormField::isDisabled()`.
    fn is_disabled(&self) -> bool {
        self.base().disabled
    }
    /// `FormField::setDisabled()`.
    fn set_disabled(&mut self, disabled: bool) {
        self.base_mut().disabled = disabled;
    }
    /// `FormField::setForm()`.
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        self.base_mut().form = form;
    }
    /// HiddenField::IsHidden() / `instanceof HiddenField`
    fn is_hidden_field(&self) -> bool {
        false
    }

    // FieldValidationTrait
    /// `FormField::validate()` (FieldValidationTrait).
    fn validate(&self, t: &Translator) -> ValidationResult {
        validate(self.as_dyn(), t)
    }
    /// `FormField::getValueForValidation()`.
    fn get_value_for_validation(&self) -> PhpValue {
        self.get_value()
    }
    /// `$field_validators` config resolved by getFieldValidators()
    fn get_field_validators(&self) -> Vec<Box<dyn FieldValidator>> {
        crate::core::validation::field_validation::field_validation_trait::get_field_validators(self.as_dyn())
    }
    /// The arg calls of the `$field_validators` config (`$this->{$argCall}()`, the lower-cased method name;
    /// None: the field has no such method)
    fn validator_arg(&self, _method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        None
    }
    /// The value a CompositeFieldValidator validates: the field's children
    fn get_children_for_validation(&self) -> Vec<FieldRc> {
        self.as_composite().map(|c| c.children.items()).unwrap_or_default()
    }

    // FormSchema
    /// `FormField::getSchemaComponent()`.
    fn get_schema_component(&self) -> Option<String> {
        self.base().schema_component.clone()
    }
    /// `FormField::getSchemaDataDefaults()`.
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self.as_dyn())
    }
    /// FormMessage::getMessage() (FieldGroup overrides it)
    fn message_text(&self) -> String {
        self.base().message.get_message()
    }
    /// FormMessage::getMessageType()
    fn message_type(&self) -> String {
        self.base().message.get_message_type().to_string()
    }
    /// `FormField::getSchemaStateDefaults()`.
    fn get_schema_state_defaults(&self) -> PhpValue {
        get_schema_state_defaults(self.as_dyn())
    }
    /// `FormField::getSchemaValidation()`.
    fn get_schema_validation(&self) -> PhpValue {
        get_schema_validation(self.as_dyn())
    }

    /// template access to the field's methods and properties (`$Title`, `$Options` …); `name` is lower-case
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self.as_dyn(), name, args, r)
    }
}

/// standard boilerplate of a field class `impl FormFieldTrait`
#[macro_export]
macro_rules! form_field_boilerplate {
    ($($path:ident).+) => {
        fn base(&self) -> &$crate::forms::form_field::FormField {
            &self.$($path).+
        }
        fn base_mut(&mut self) -> &mut $crate::forms::form_field::FormField {
            &mut self.$($path).+
        }
        fn as_dyn(&self) -> &dyn $crate::forms::form_field::FormFieldTrait {
            self
        }
        fn as_dyn_mut(&mut self) -> &mut dyn $crate::forms::form_field::FormFieldTrait {
            self
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    };
}

/// `clone $this` for a field struct that is `Clone`
#[macro_export]
macro_rules! form_field_clone {
    () => {
        fn clone_field(&self) -> $crate::forms::form_field::FieldRc {
            $crate::forms::form_field::rc_clone(self.clone())
        }
    };
}

impl dyn FormFieldTrait {
    /// Downcasts the field to its concrete struct.
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.as_any().downcast_ref()
    }
    /// Downcasts the field to its concrete struct, mutable.
    pub fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.as_any_mut().downcast_mut()
    }
    /// `$field instanceof $class` by class name
    pub fn is_a(&self, class: &str) -> bool {
        self.class_ancestry().contains(&class)
    }
    /// The field's class name (`static::class`).
    pub fn class_name(&self) -> &'static str {
        self.class_ancestry()[0]
    }


    /// FormField::setMessage()
    pub fn set_message(&mut self, message: &str, ty: &str, cast: &str) {
        self.base_mut().message.set_message(message, ty, cast);
    }

    /// FormField::getAttribute()
    pub fn get_attribute(&self, name: &str) -> PhpValue {
        match self.get_attributes().get(name) {
            Some(v) if !v.is_null() => v.clone(),
            _ => PhpValue::Null,
        }
    }

    /// AttributesHTML::getAttributesHTML(...$exclude)
    pub fn get_attributes_html(&self, exclude: &[String]) -> String {
        attributes_html(&self.get_attributes(), exclude)
    }

    /// FormField::getSchemaData()
    pub fn get_schema_data(&self) -> PhpValue {
        let defaults = self.get_schema_data_defaults();
        let own = intersect_key(&self.base().schema_data, &defaults);
        array_replace_recursive(&defaults, &own)
    }

    /// FormField::setSchemaData()
    pub fn set_schema_data(&mut self, schema_data: &PhpValue) {
        let defaults = self.get_schema_data();
        let add = intersect_key(schema_data, &defaults);
        let merged = self.base().schema_data.merge(&add);
        self.base_mut().schema_data = merged;
    }

    /// FormField::getSchemaState()
    pub fn get_schema_state(&self) -> PhpValue {
        let defaults = self.get_schema_state_defaults();
        defaults.merge(&intersect_key(&self.base().schema_state, &defaults))
    }

    /// FormField::setSchemaState()
    pub fn set_schema_state(&mut self, schema_state: &PhpValue) {
        let defaults = self.get_schema_state();
        let add = intersect_key(schema_state, &defaults);
        let merged = self.base().schema_state.merge(&add);
        self.base_mut().schema_state = merged;
    }

    /// FormField::getSchemaAttributesHtml()
    pub fn get_schema_attributes_html(&self) -> String {
        format!(
            "data-schema=\"{}\" data-state=\"{}\"",
            htmlspecialchars(&self.get_schema_data().json_encode()),
            htmlspecialchars(&self.get_schema_state().json_encode())
        )
    }

    /// FormField::canSubmitValue()
    pub fn can_submit_value(&self) -> bool {
        self.has_data() && !self.is_readonly() && !self.is_disabled()
    }

    /// FormField::getContainerFieldList()
    pub fn get_container_field_list(&self) -> Option<FieldList> {
        self.base().container_field_list.as_ref().and_then(FieldList::upgrade)
    }

    /// FormField::rootFieldList() (CompositeField: its children when it has no container)
    pub fn root_field_list(&self) -> Option<FieldList> {
        match self.get_container_field_list() {
            Some(l) => Some(l.root_field_list()),
            None => self.as_composite().map(|c| c.children.clone()),
        }
    }

    /// FormField::forTemplate()
    pub fn for_template(&self, r: &Renderer) -> String {
        self.field(r, Props::new())
    }
}

/// `htmlspecialchars()` with the default flags (ENT_QUOTES | ENT_SUBSTITUTE | ENT_HTML401)
pub fn htmlspecialchars(s: &str) -> String {
    crate::view::dbfield::raw2xml(s)
}

/// `array_intersect_key($a, $b)`
pub fn intersect_key(a: &PhpValue, b: &PhpValue) -> PhpValue {
    PhpValue::Array(a.entries().iter().filter(|(k, _)| b.entries().iter().any(|(bk, _)| bk == k)).cloned().collect())
}

/// `array_replace_recursive($base, $replacement)`
pub fn array_replace_recursive(base: &PhpValue, replacement: &PhpValue) -> PhpValue {
    let mut out = base.entries().to_vec();
    for (k, v) in replacement.entries() {
        match out.iter_mut().find(|(ok, _)| ok == k) {
            Some(e) if e.1.is_array() && v.is_array() => e.1 = array_replace_recursive(&e.1, v),
            Some(e) => e.1 = v.clone(),
            None => out.push((k.clone(), v.clone())),
        }
    }
    PhpValue::Array(out)
}

pub use crate::view::attributes_html::attributes_html;

/// a PHP value as a template value (default casting: strings are Text)
pub fn php_to_value(v: &PhpValue) -> Value {
    match v {
        PhpValue::Null => Value::Null,
        PhpValue::Bool(b) => Value::Bool(*b),
        PhpValue::Int(i) => Value::Int(*i),
        PhpValue::Float(_) => Value::text(v.to_php_string()),
        PhpValue::Str(s) => Value::text(s.as_str()),
        PhpValue::Array(a) => Value::List(Rc::new(a.iter().map(|(_, v)| php_to_value(v)).collect())),
        PhpValue::Object(c, h) if c == crate::php_ops::HTML_FRAGMENT => Value::html(h.as_str()),
        PhpValue::Object(..) => Value::Null,
    }
}

/// a field as a template value
pub fn field_value(f: &FieldRc) -> Value {
    Value::Obj(Rc::new(FieldView(f.clone())))
}

/// template scope for a field (ModelData view of the FormField object)
pub struct FieldView(pub FieldRc);

impl ViewData for FieldView {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.0.borrow().lookup(name, args, r)
    }

    fn for_template(&self, r: &Renderer) -> String {
        self.0.borrow().as_dyn().for_template(r)
    }
}

// ---- FormField implementations of the virtual methods ----

/// FormField::setSubmittedValue()
pub fn set_submitted_value(this: &mut dyn FormFieldTrait, value: PhpValue) {
    let value = if value == PhpValue::str("") { PhpValue::Null } else { value };
    this.set_value(value);
}

/// FormField::Type()
pub fn type_(this: &dyn FormFieldTrait) -> String {
    let class = this.class_ancestry()[0];
    let short = class.rsplit('\\').next().unwrap_or(class);
    short.strip_suffix("Field").unwrap_or(short).to_lowercase()
}

/// FormField::castedCopy($classOrCopy) onto an already created field
pub fn casted_copy(this: &dyn FormFieldTrait, field: FieldRc) -> FieldRc {
    {
        let b = this.base();
        let mut f = field.borrow_mut();
        f.set_value(b.value.clone());
        f.set_form(b.form.clone());
        f.set_title(this.title());
        f.base_mut().left_title = b.left_title.clone();
        f.base_mut().right_title = b.right_title.clone();
        f.base_mut().add_extra_class(&b.extra_classes.join(" "));
        f.base_mut().description = b.description.clone();
        for (k, v) in b.attributes.entries() {
            f.base_mut().set_attribute(&k.to_value().to_php_string(), v.clone());
        }
    }
    field
}

/// FormField::performReadonlyTransformation(): a ReadonlyField copy (no `<Class>_Readonly` exists for the
/// classes using this default)
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait) -> FieldRc {
    let clone = casted_copy(this, rc(super::readonly_field::ReadonlyField::new(&this.base().name, None, PhpValue::Null)));
    clone.borrow_mut().set_readonly(true);
    clone
}

/// FormField::performDisabledTransformation(): a disabled clone (no `<Class>_Disabled` exists for the classes
/// using this default)
pub fn perform_disabled_transformation(this: &dyn FormFieldTrait) -> FieldRc {
    let clone = this.clone_field();
    clone.borrow_mut().set_disabled(true);
    clone
}

/// `$clone = clone $this; $clone->setReadonly(true);` (DatalessField, HiddenField, FormAction, NumericField …)
pub fn clone_readonly(this: &dyn FormFieldTrait) -> FieldRc {
    let clone = this.clone_field();
    clone.borrow_mut().set_readonly(true);
    clone
}

/// FormField::transform(new ReadonlyTransformation())
pub fn transform_readonly(field: &FieldRc) -> FieldRc {
    use super::form_transformation::FormTransformation;
    super::readonly_transformation::ReadonlyTransformation.transform(field)
}

/// FormField::transform(new DisabledTransformation())
pub fn transform_disabled(field: &FieldRc) -> FieldRc {
    use super::form_transformation::FormTransformation;
    super::disabled_transformation::DisabledTransformation.transform(field)
}

/// FormField::Required()
pub fn required(this: &dyn FormFieldTrait) -> bool {
    match this.base().get_form() {
        Some(form) => form.field_is_required(&this.get_name()),
        None => false,
    }
}

/// FormField::extraClass()
pub fn extra_class(this: &dyn FormFieldTrait) -> String {
    let mut classes: Vec<String> = vec![this.type_().unwrap_or_default()];
    classes.extend(this.base().extra_classes.iter().cloned());
    if !this.title().truthy() {
        classes.push("form-group--no-label".into());
    }
    let message = this.message_text();
    if !message.is_empty() && message != "0" {
        classes.push(format!("holder-{}", this.message_type()));
    }
    classes.join(" ")
}

/// FormField::getDefaultAttributes()
pub fn get_default_attributes(this: &dyn FormFieldTrait) -> PhpValue {
    let mut a = PhpValue::assoc(vec![
        ("type", PhpValue::Str(this.get_input_type())),
        ("name", PhpValue::Str(this.get_name())),
        ("value", this.get_formatted_value()),
        ("class", PhpValue::Str(this.extra_class())),
        ("id", PhpValue::Str(this.id())),
        ("disabled", PhpValue::Bool(this.is_disabled())),
        ("readonly", PhpValue::Bool(this.is_readonly())),
        ("autofocus", PhpValue::Bool(this.base().autofocus)),
    ]);
    if this.required() {
        a.set("required", PhpValue::str("required"));
        a.set("aria-required", PhpValue::str("true"));
    }
    a
}

/// AttributesHTML::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait) -> PhpValue {
    this.get_default_attributes().merge(&this.base().attributes)
}

/// FormField::_templates($customTemplate, $customTemplateSuffix)
pub fn templates(this: &dyn FormFieldTrait, custom: Option<&str>, suffix: &str) -> Vec<(String, Option<&'static str>)> {
    let mut t = vec![];
    if let Some(c) = custom {
        t.push((c.to_string(), None));
    }
    for class in this.class_ancestry() {
        t.push((format!("{class}{suffix}"), None));
        t.push((format!("{class}{suffix}"), Some("Includes")));
    }
    t
}

/// ModelData::renderWith($templates) with the field (customised with `props`) as the scope
pub fn render_with(this: &dyn FormFieldTrait, r: &Renderer, templates: &[(String, Option<&'static str>)], props: Props) -> String {
    match r.engine.find_template_typed(templates, None) {
        Some(t) => r.render_template(&t, field_value(&this.base().this()), props.into_iter().map(|(k, v)| (k.to_lowercase(), v)).collect()),
        None => String::new(),
    }
}

/// FormField::Field()
pub fn field(this: &dyn FormFieldTrait, r: &Renderer, props: Props) -> String {
    let t = templates(this, this.base().template.as_deref(), "");
    crate::view::dbfield::php_trim(&render_with(this, r, &t, props)).to_string()
}

/// FormField::FieldHolder()
pub fn field_holder(this: &dyn FormFieldTrait, r: &Renderer, props: Props) -> String {
    let t = templates(this, this.base().field_holder_template.as_deref(), "_holder");
    let props = customised_field(this, r, props);
    render_with(this, r, &t, props)
}

/// `$context->customise($properties)`: a customised field's `$Field` in the holder template renders with the same
/// properties
fn customised_field(this: &dyn FormFieldTrait, r: &Renderer, mut props: Props) -> Props {
    if !props.is_empty() && !props.keys().any(|k| k.eq_ignore_ascii_case("field")) {
        let field = this.field(r, props.clone());
        props.insert("Field".into(), Value::html(field));
    }
    props
}

/// FormField::SmallFieldHolder()
pub fn small_field_holder(this: &dyn FormFieldTrait, r: &Renderer, props: Props) -> String {
    let t = templates(this, this.base().small_field_holder_template.as_deref(), "_holder_small");
    let props = customised_field(this, r, props);
    render_with(this, r, &t, props)
}

/// FormField::validate() (FieldValidationTrait + updateValidate)
pub fn validate(this: &dyn FormFieldTrait, t: &Translator) -> ValidationResult {
    let mut result = ValidationResult::new();
    for v in this.get_field_validators() {
        result.combine_and(&v.validate(t));
    }
    result
}

/// FieldValidationTrait::getFieldValidators(): the name without a trailing `[...]`
pub fn validation_name(this: &dyn FormFieldTrait) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\[[^\]]+\]$").unwrap()).replace(&this.get_name(), "").into_owned()
}

/// `$this->obj('Title')->getSchemaValue()` (Text casting: the raw value)
fn text_schema_value(v: &PhpValue) -> PhpValue {
    v.clone()
}

/// `$this->obj('Description')->getSchemaValue()` (HTMLFragment casting)
pub fn html_schema_value(v: &Option<String>) -> PhpValue {
    match v {
        Some(s) if !s.is_empty() && s != "0" => PhpValue::assoc(vec![("html", PhpValue::str(s.as_str()))]),
        _ => PhpValue::Null,
    }
}

/// FormField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait) -> PhpValue {
    let b = this.base();
    let mut data = PhpValue::assoc(vec![
        ("name", PhpValue::Str(this.get_name())),
        ("id", PhpValue::Str(this.id())),
        ("type", PhpValue::Str(this.get_input_type())),
        ("schemaType", b.schema_data_type.clone().into()),
        ("component", this.get_schema_component().into()),
        ("holderId", PhpValue::Str(this.holder_id())),
        ("title", text_schema_value(&this.title())),
        ("source", PhpValue::Null),
        ("extraClass", PhpValue::Str(this.extra_class())),
        ("description", html_schema_value(&b.description)),
        ("rightTitle", b.right_title.clone().into()),
        ("leftTitle", b.left_title.clone().into()),
        ("readOnly", PhpValue::Bool(this.is_readonly())),
        ("disabled", PhpValue::Bool(this.is_disabled())),
        ("customValidationMessage", PhpValue::Str(b.custom_validation_message.clone())),
        ("validation", this.get_schema_validation()),
        ("attributes", PhpValue::arr()),
        ("autoFocus", PhpValue::Bool(b.autofocus)),
        ("data", PhpValue::arr()),
    ]);
    if let Some(title_tip) = &b.title_tip {
        data.set("titleTip", title_tip.get_tip_schema());
    }
    let mut attributes = this.get_attributes();
    attributes.remove("value");
    for (k, _) in data.entries() {
        if let crate::php_serialize::Key::Str(k) = k {
            attributes.remove(&k.to_lowercase());
        }
    }
    data.set("attributes", attributes);
    data
}

/// FormField::getSchemaStateDefaults()
pub fn get_schema_state_defaults(this: &dyn FormFieldTrait) -> PhpValue {
    PhpValue::assoc(vec![
        ("name", PhpValue::Str(this.get_name())),
        ("id", PhpValue::Str(this.id())),
        ("value", this.get_formatted_value()),
        ("message", this.base().message.get_schema_message()),
        ("data", PhpValue::arr()),
    ])
}

/// FormField::getSchemaValidation()
pub fn get_schema_validation(this: &dyn FormFieldTrait) -> PhpValue {
    let mut list = PhpValue::arr();
    if this.required() {
        list.set("required", PhpValue::Bool(true));
    }
    list
}

/// FormField template lookups (methods and casting of FormField)
pub fn lookup(this: &dyn FormFieldTrait, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let b = this.base();
    let text = |s: &Option<String>| match s {
        Some(s) => Value::text(s.as_str()),
        None => Value::Null,
    };
    Some(match name {
        "field" => Value::html(this.field(r, Props::new())),
        "fieldholder" => Value::html(this.field_holder(r, Props::new())),
        "smallfieldholder" => Value::html(this.small_field_holder(r, Props::new())),
        "attributeshtml" | "getattributeshtml" => {
            let ex: Vec<String> = args.iter().map(|a| a.raw(r)).collect();
            Value::html(this.get_attributes_html(&ex))
        }
        "getattribute" => {
            let k = args.first().map(|a| a.raw(r)).unwrap_or_default();
            php_to_value(&this.get_attribute(&k))
        }
        "schemaattributeshtml" | "getschemaattributeshtml" => Value::html(this.get_schema_attributes_html()),
        "id" => Value::text(this.id()),
        "holderid" => Value::text(this.holder_id()),
        "name" | "getname" => Value::text(this.get_name()),
        "title" => match this.title() {
            PhpValue::Str(s) => Value::text(s),
            v => php_to_value(&v),
        },
        "righttitle" => text(&b.right_title),
        "lefttitle" => text(&b.left_title),
        "description" | "getdescription" => match &b.description {
            Some(s) => Value::html(s.as_str()),
            None => Value::Null,
        },
        "extraclass" => Value::text(this.extra_class()),
        "type" => this.type_().map(Value::text).unwrap_or(Value::Null),
        "value" | "getvalue" => php_to_value(&this.get_value()),
        "formattedvalue" | "getformattedvalue" => match this.get_formatted_value() {
            PhpValue::Null => Value::Null,
            v => Value::text(v.to_php_string()),
        },
        "attrtitle" => Value::text(raw2att(&this.title().to_php_string())),
        "attrvalue" => Value::text(raw2att(&b.value.to_php_string())),
        "message" | "getmessage" => {
            let m = b.message.get_message();
            if b.message.is_html() { Value::html(m) } else { Value::text(m) }
        }
        "messagetype" | "getmessagetype" => Value::text(b.message.get_message_type()),
        // FormMessageBootstrapExtension::getAlertType() (silverstripe/admin applies it to FormField)
        "alerttype" | "getalerttype" => Value::text(super::form::alert_type(&b.message.get_message_type())),
        "messagecast" | "getmessagecast" => b.message.get_message_cast().map(Value::text).unwrap_or(Value::Null),
        "required" => Value::Bool(this.required()),
        "isreadonly" | "readonly" => Value::Bool(this.is_readonly()),
        "isdisabled" | "disabled" => Value::Bool(this.is_disabled()),
        "isautofocus" => Value::Bool(b.autofocus),
        "hasdata" => Value::Bool(this.has_data()),
        "iscomposite" => Value::Bool(this.is_composite()),
        "inputtype" | "getinputtype" => Value::text(this.get_input_type()),
        "customvalidationmessage" | "getcustomvalidationmessage" => Value::text(b.custom_validation_message.as_str()),
        "schemacomponent" | "getschemacomponent" => this.get_schema_component().map(Value::text).unwrap_or(Value::Null),
        "schemadatatype" | "getschemadatatype" => text(&b.schema_data_type),
        "ishidden" => {
            if this.is_hidden_field() {
                Value::Bool(true)
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(name_to_label("TotalAmount"), "Total amount");
        assert_eq!(name_to_label("Organisation.ZipCode"), "Organisation zip code");
        assert_eq!(name_to_label("ID"), "ID");
        assert_eq!(name_to_label("MyURL"), "My URL");
    }
}

/// FormField::Link($action = null)
pub fn link(this: &dyn FormFieldTrait, action: Option<&str>) -> String {
    let form_action = this.base().get_form().map(|f| f.form_action()).unwrap_or_default();
    crate::control::join_links(&[&form_action, &format!("field/{}", this.get_name()), action.unwrap_or("")])
}
