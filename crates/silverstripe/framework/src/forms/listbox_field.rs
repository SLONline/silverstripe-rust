//! `SilverStripe\Forms\ListboxField` – `<select multiple>`.
//!
//! Not ported: lazy loading of options from a DataList (getOptionsArray()).

use super::form_field::{self, FormFieldTrait, Props, FieldRc};
use super::multi_select_field::{self, MultiSelect, MultiSelectField, MULTI_SELECT_FIELD};
use super::select_field::{self, SELECT_FIELD};
use crate::model::array_data::ArrayData;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\ListboxField`.
pub const LISTBOX_FIELD: &str = "SilverStripe\\Forms\\ListboxField";
const ANCESTRY: &[&str] = &[LISTBOX_FIELD, MULTI_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `ListboxField`: `<select multiple>`.
#[derive(Clone)]
pub struct ListboxField {
    /// The parent class part (`MultiSelectField`); PHP inheritance is modelled by embedding.
    pub multi_select_field: MultiSelectField,
    /// `$size`: the height of the field in rows (the `size` attribute).
    pub size: PhpValue,
    /// ListboxField::$disabledItems (kept as given, unlike SelectField)
    pub disabled_items: PhpValue,
    /// `$record->$fieldName()` of a record method that returns a relation of another name (Member::DirectGroups()
    /// is `getManyManyComponents('Groups')`): the relation the IDs are saved to
    pub relation_method: Option<&'static str>,
}

/// one entry of ListboxField::getOptions()
struct ListOption {
    title: PhpValue,
    value: PhpValue,
    selected: bool,
    disabled: bool,
}

impl ListOption {
    fn to_php(&self) -> PhpValue {
        PhpValue::assoc(vec![
            ("Title", self.title.clone()),
            ("Value", self.value.clone()),
            ("Selected", PhpValue::Bool(self.selected)),
            ("Disabled", PhpValue::Bool(self.disabled)),
        ])
    }
}

impl ListboxField {
    /// ListboxField::__construct($name, $title = '', $source = [], $value = null, $size = null)
    pub fn new(name: &str, title: Option<PhpValue>, source: PhpValue, value: PhpValue, size: PhpValue) -> ListboxField {
        let mut msf = MultiSelectField::parent(name, title, source);
        msf.select_field.form_field.schema_component = Some("ListboxField".into());
        let mut f = ListboxField { multi_select_field: msf, size: PhpValue::Null, disabled_items: PhpValue::arr(), relation_method: None };
        if size.truthy() {
            f.size = size;
        }
        f.multi_select_field.select_field.form_field.add_extra_class("ss-listbox-field");
        if !value.is_null() {
            f.set_value(value);
        }
        f
    }

    /// ListboxField::setDisabledItems()
    pub fn set_disabled_items(&mut self, items: PhpValue) {
        // SelectField::getDisabledItems() is overridden, so SelectField's uses see the same items
        self.multi_select_field.select_field.disabled_items = if items.is_array() { items.values() } else { vec![] };
        self.disabled_items = items;
    }

    fn options(&self) -> Vec<ListOption> {
        let selected = self.get_value_array();
        let defaults = &self.multi_select_field.default_items;
        let disabled_items = self.get_disabled_items();
        self.multi_select_field
            .select_field
            .source
            .entries()
            .iter()
            .map(|(k, title)| {
                let value = k.to_value();
                ListOption {
                    selected: multi_select_field::in_list(&value, &selected) || multi_select_field::in_list(&value, defaults),
                    disabled: self.is_disabled() || multi_select_field::in_list(&value, &disabled_items),
                    title: title.clone(),
                    value,
                }
            })
            .collect()
    }

    /// `$options->filter('Selected', true)->toNestedArray()` or null
    fn selected_nested(&self) -> PhpValue {
        let selected: Vec<PhpValue> = self.options().iter().filter(|o| o.selected).map(ListOption::to_php).collect();
        if selected.is_empty() { PhpValue::Null } else { PhpValue::list(selected) }
    }
}

impl MultiSelect for ListboxField {
    fn multi_select(&self) -> &MultiSelectField {
        &self.multi_select_field
    }
    fn multi_select_mut(&mut self) -> &mut MultiSelectField {
        &mut self.multi_select_field
    }
    fn get_disabled_items(&self) -> Vec<PhpValue> {
        if self.disabled_items.is_array() { self.disabled_items.values() } else { vec![] }
    }
    /// ListboxField::getValueArray()
    fn get_value_array(&self) -> Vec<PhpValue> {
        let mut value = self.get_formatted_value();
        if self.multi_select_field.select_field.get_valid_values().is_empty() {
            return vec![];
        }
        if value == PhpValue::Int(0) || value == PhpValue::str("0") {
            value = PhpValue::list(vec![value]);
        }
        if let PhpValue::Array(items) = &value {
            if !items.is_empty() {
                let replaced = items
                    .iter()
                    .map(|(_, item)| {
                        let mut item = item.clone();
                        if let PhpValue::Str(s) = &item {
                            let t = crate::view::dbfield::php_trim(s);
                            if t.starts_with('{') || t.starts_with('[') {
                                if let Some(d) = PhpValue::json_decode(s).filter(PhpValue::is_array) {
                                    item = d;
                                }
                            }
                        }
                        if item.is_array() && item.has_key("Value") { item.get("Value").cloned().unwrap() } else { item }
                    })
                    .collect();
                value = PhpValue::list(replaced);
            }
        }
        select_field::get_list_values(value)
    }
}

impl FormFieldTrait for ListboxField {
    /// ListboxField::saveInto(): `$record->$fieldName()` of a relation method gets setByIDList()
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        if let Some(relation) = self.relation_method {
            let ids: Vec<i64> = self.get_value_array().iter().map(|v| v.to_int()).collect();
            if let Some(r) = super::multi_select_field::save_relation_ids(ds, record, relation, &ids) {
                return r;
            }
        }
        super::multi_select_field::save_into(self, ds, record)
    }
    fn saves_relation(&self, record: &crate::orm::data_object::DataObject) -> bool {
        let name = self.relation_method.map(String::from).unwrap_or_else(|| self.get_name());
        super::multi_select_field::relation_list(record, &name).is_some()
    }
    crate::form_field_boilerplate!(multi_select_field.select_field.form_field);
    crate::form_field_clone!();
    /// MultiSelectField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        super::multi_select_field::perform_readonly_transformation(self)
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// ListboxField::Field()
    fn field(&self, r: &Renderer, mut props: Props) -> String {
        let options: Vec<Value> = self
            .options()
            .iter()
            .map(|o| {
                ArrayData::new(vec![
                    ("Title", form_field::php_to_value(&o.title)),
                    ("Value", form_field::php_to_value(&o.value)),
                    ("Selected", Value::Bool(o.selected)),
                    ("Disabled", Value::Bool(o.disabled)),
                ])
                .value()
            })
            .collect();
        props.insert("Options".into(), Value::List(std::rc::Rc::new(options)));
        form_field::field(self, r, props)
    }
    /// ListboxField::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        select_field::get_attributes(self).merge(&PhpValue::assoc(vec![
            ("multiple", PhpValue::str("true")),
            ("size", self.size.clone()),
            ("name", PhpValue::Str(format!("{}[]", self.get_name()))),
        ]))
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        multi_select_field::set_submitted_value(self, value)
    }
    /// ListboxField::getSchemaDataDefaults()
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut schema = form_field::get_schema_data_defaults(self).merge(&PhpValue::assoc(vec![
            ("name", PhpValue::Str(self.get_name())),
            ("lazyLoad", PhpValue::Bool(false)),
            ("creatable", PhpValue::Bool(false)),
            ("multi", PhpValue::Bool(true)),
            ("value", self.selected_nested()),
            ("disabled", PhpValue::Bool(self.is_disabled() || self.is_readonly())),
        ]));
        schema.set("options", PhpValue::list(self.options().iter().map(ListOption::to_php).collect()));
        schema
    }
    /// ListboxField::getSchemaStateDefaults()
    fn get_schema_state_defaults(&self) -> PhpValue {
        let mut data = select_field::get_schema_state_defaults(self, &self.multi_select_field.select_field);
        data.set("lazyLoad", PhpValue::Bool(false));
        data.set("multi", PhpValue::Bool(true));
        data.set("creatable", PhpValue::Bool(false));
        data.set("value", self.selected_nested());
        data
    }
    /// ListboxField::getValueForValidation()
    fn get_value_for_validation(&self) -> PhpValue {
        let value = multi_select_field::get_value_for_validation(self);
        if !value.is_array() && !value.is_null() { PhpValue::list(vec![value]) } else { value }
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        select_field::validator_arg(&self.multi_select_field.select_field, method)
    }
}
