//! `SilverStripe\Forms\SearchableDropdownField` – a DropdownField over a DataList with the React
//! SearchableDropdownField (SearchableDropdownTrait), for a has_one relation.
//!
//! The source DataList is a [`SearchableDropdownSource`] provided by the owner of the field.

use std::rc::Rc;

use super::dropdown_field::{DropdownField, DROPDOWN_FIELD};
use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::searchable_dropdown_trait::{self as sdt, PlaceholderTexts, SearchableDropdownSource};
use super::searchable_lookup_field::SearchableLookupField;
use super::select_field::{self, SELECT_FIELD};
use super::single_select_field::{SingleSelect, SingleSelectField, SINGLE_SELECT_FIELD};
use crate::control::Response;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\SearchableDropdownField`.
pub const SEARCHABLE_DROPDOWN_FIELD: &str = "SilverStripe\\Forms\\SearchableDropdownField";
const ANCESTRY: &[&str] = &[SEARCHABLE_DROPDOWN_FIELD, DROPDOWN_FIELD, SINGLE_SELECT_FIELD, SELECT_FIELD, form_field::FORM_FIELD];

/// `SearchableDropdownField`: a DropdownField over a DataList with the React SearchableDropdownField
/// (SearchableDropdownTrait), for a has_one relation.
#[derive(Clone)]
pub struct SearchableDropdownField {
    /// The parent class part (`DropdownField`); PHP inheritance is modelled by embedding.
    pub dropdown_field: DropdownField,
    /// SearchableDropdownTrait `$sourceList`: the DataList the options come from.
    pub source_list: Option<Rc<dyn SearchableDropdownSource>>,
    /// SearchableDropdownTrait `$isClearable` (default true).
    pub is_clearable: bool,
    /// SearchableDropdownTrait `$isLazyLoaded`: options are fetched by the `search` action (default false).
    pub is_lazy_loaded: bool,
    /// SearchableDropdownTrait `$isSearchable` (default true).
    pub is_searchable: bool,
    /// SearchableDropdownTrait `$lazyLoadLimit`: the maximum number of lazy-loaded options (default 100).
    pub lazy_load_limit: i64,
    /// SearchableDropdownTrait `$placeholder` (empty: see `use_dynamic_placeholder`).
    pub placeholder: String,
    /// SearchableDropdownTrait `$useDynamicPlaceholder`: derive the placeholder from the searchable/lazy-load
    /// settings (default true).
    pub use_dynamic_placeholder: bool,
    /// SearchableDropdownTrait `$labelField`: the field of the records shown as option label (default `Title`).
    pub label_field: String,
    /// The translated placeholder texts.
    pub texts: PlaceholderTexts,
}

impl SearchableDropdownField {
    /// SearchableDropdownField::__construct($name, $title = null, ?DataList $source = null, $value = null,
    /// $labelField = 'Title')
    pub fn new(
        t: &Translator,
        name: &str,
        title: Option<PhpValue>,
        source: Option<Rc<dyn SearchableDropdownSource>>,
        value: PhpValue,
        label_field: &str,
    ) -> SearchableDropdownField {
        // DropdownField::__construct(): setSource() stores the list in $sourceList (SelectField::$source stays [])
        let mut dropdown_field = DropdownField::new(name, title, PhpValue::arr(), PhpValue::Null);
        dropdown_field.single_select_field.select_field.form_field.schema_component = Some("SearchableDropdownField".into());
        let mut f = SearchableDropdownField {
            dropdown_field,
            source_list: source,
            is_clearable: true,
            is_lazy_loaded: false,
            is_searchable: true,
            lazy_load_limit: 100,
            placeholder: String::new(),
            use_dynamic_placeholder: true,
            label_field: String::new(),
            texts: PlaceholderTexts::new(t),
        };
        if !value.is_null() {
            f.set_value(value);
        }
        f.label_field = label_field.into();
        f.dropdown_field.single_select_field.select_field.form_field.add_extra_class("ss-searchable-dropdown-field");
        f.dropdown_field.single_select_field.has_empty_default = true;
        f
    }

    /// setIsLazyLoaded()
    pub fn set_is_lazy_loaded(&mut self, is_lazy_loaded: bool) {
        self.is_lazy_loaded = is_lazy_loaded;
        if is_lazy_loaded {
            self.is_searchable = true;
        }
    }

    /// setPlaceholder(): the field gets an empty default
    pub fn set_placeholder(&mut self, placeholder: &str) {
        self.placeholder = placeholder.into();
        self.dropdown_field.single_select_field.has_empty_default = true;
    }

    /// SearchableDropdownTrait::getPlaceholder(): the placeholder, the empty string, else a dynamic one
    pub fn get_placeholder(&self) -> String {
        if !self.placeholder.is_empty() && self.placeholder != "0" {
            return self.placeholder.clone();
        }
        let empty_string = &self.dropdown_field.single_select_field.empty_string;
        if !empty_string.is_empty() && empty_string != "0" {
            return empty_string.clone();
        }
        if self.use_dynamic_placeholder {
            if self.is_searchable {
                if !self.is_lazy_loaded {
                    return self.texts.select_or_type_to_search.clone();
                }
                return self.texts.type_to_search.clone();
            }
            return self.texts.select.clone();
        }
        String::new()
    }

    /// SearchableDropdownTrait::getValueArray()
    pub fn get_value_array(&self) -> Vec<i64> {
        sdt::get_value_array(&self.get_formatted_value())
    }

    /// getOptionsForSchema($onlySelected)
    fn get_options_for_schema(&self, only_selected: bool) -> Vec<PhpValue> {
        let empty = self.get_has_empty_default().then(|| self.get_placeholder());
        sdt::get_options_for_schema(self.source_list.as_deref(), &self.label_field, &self.get_value_array(), empty, only_selected)
    }

    /// updateDataForSchema(): without a selected option and an empty default, the value is the first option
    fn update_data_for_schema(&self, mut data: PhpValue) -> PhpValue {
        let selected = self.get_options_for_schema(true);
        let mut value = if selected.is_empty() { PhpValue::Null } else { PhpValue::list(selected) };
        if value.is_null() && !self.get_has_empty_default() {
            value = self.get_options_for_schema(false).into_iter().next().unwrap_or(PhpValue::Null);
        }
        data.set("lazyLoad", PhpValue::Bool(self.is_lazy_loaded));
        data.set("clearable", PhpValue::Bool(self.is_clearable));
        data.set("multi", PhpValue::Bool(false));
        data.set("placeholder", PhpValue::Str(self.get_placeholder()));
        data.set("searchable", PhpValue::Bool(self.is_searchable));
        data.set("value", value);
        data
    }

    /// SearchableDropdownTrait::getSourceValues(): the IDs of the source list; getValidValues() without the
    /// disabled items
    fn get_valid_values(&self) -> Vec<PhpValue> {
        let sf = &self.dropdown_field.single_select_field.select_field;
        let disabled: Vec<String> = sf.disabled_items.iter().map(|d| d.to_php_string()).collect();
        self.source_list
            .as_ref()
            .map(|s| s.items(&self.label_field).into_iter().map(|(id, _)| PhpValue::Int(id)).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter(|v| !disabled.contains(&v.to_php_string()))
            .collect()
    }

    /// SearchableDropdownTrait::search(): the lazy loaded options for `?term=` as JSON (`token_ok`:
    /// SecurityToken::checkRequest())
    pub fn search(&self, term: Option<&str>, token_ok: bool) -> Response {
        let headers = vec![("content-type", "application/json".to_string())];
        if !token_ok {
            let body = PhpValue::assoc(vec![("message", PhpValue::str("Invalid CSRF token"))]).json_encode();
            return Response { status: 400, headers, body };
        }
        let options: Vec<PhpValue> = match &self.source_list {
            Some(source) => source
                .search(term.unwrap_or(""), &self.label_field, self.lazy_load_limit)
                .into_iter()
                .map(|(id, label)| PhpValue::assoc(vec![("value", PhpValue::Int(id)), ("label", label)]))
                .collect(),
            None => vec![],
        };
        Response { status: 200, headers, body: PhpValue::list(options).json_encode() }
    }
}

impl SingleSelect for SearchableDropdownField {
    fn single_select(&self) -> &SingleSelectField {
        &self.dropdown_field.single_select_field
    }
    fn single_select_mut(&mut self) -> &mut SingleSelectField {
        &mut self.dropdown_field.single_select_field
    }
    /// DropdownField::getHasEmptyDefault()
    fn get_has_empty_default(&self) -> bool {
        self.dropdown_field.single_select_field.has_empty_default || self.as_dyn().required()
    }
}

impl FormFieldTrait for SearchableDropdownField {
    crate::form_field_boilerplate!(dropdown_field.single_select_field.select_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// SearchableDropdownTrait::performReadonlyTransformation(): a SearchableLookupField of the source list
    fn perform_readonly_transformation(&self) -> FieldRc {
        let mut field = SearchableLookupField::new(&self.get_name(), None);
        field.set_source(self.source_list.clone());
        let field = form_field::casted_copy(self, form_field::rc(field));
        field.borrow_mut().set_readonly(true);
        field
    }
    /// SearchableDropdownTrait::getAttributes()
    fn get_attributes(&self) -> PhpValue {
        select_field::get_attributes(self).merge(&PhpValue::assoc(vec![("name", PhpValue::Str(self.get_name()))]))
    }
    /// SearchableDropdownTrait::Field(): renderWith($this->getTemplates())
    fn field(&self, r: &Renderer, props: Props) -> String {
        let t = form_field::templates(self, self.base().template.as_deref(), "");
        form_field::render_with(self, r, &t, props)
    }
    /// SearchableDropdownField::getValueForValidation(): null, the only ID or the IDs
    fn get_value_for_validation(&self) -> PhpValue {
        let arr = self.get_value_array();
        match arr.len() {
            0 => PhpValue::Null,
            1 => PhpValue::Int(arr[0]),
            _ => PhpValue::list(arr.into_iter().map(PhpValue::Int).collect()),
        }
    }
    /// SearchableDropdownTrait::dataValue()
    fn data_value(&self) -> PhpValue {
        sdt::data_value(&self.get_name(), self.get_value_array())
    }
    /// SearchableDropdownTrait::saveInto() of a has_one field: `$record->$name = $ids[0] ?? 0` (and the class of a
    /// polymorphic has_one)
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        let name = self.get_name();
        if !name.ends_with("ID") {
            return Err(crate::orm::data_object::OrmError::logic(format!("{SEARCHABLE_DROPDOWN_FIELD}::saveInto() of a relation list is not ported")));
        }
        let ids = self.get_value_array();
        record.set_casted_field(ds, &name, PhpValue::Int(ids.first().copied().unwrap_or(0)));
        let class_field = format!("{}Class", &name[..name.len() - 2]);
        // DataObject::hasField()
        let has_field = !record.get_field(&class_field).is_null()
            || crate::orm::data_object_schema::DataObjectSchema::field_spec(record.class(), &class_field).is_some();
        if has_field {
            let class = if ids.is_empty() { PhpValue::str("") } else { PhpValue::Str(record.class().to_string()) };
            record.set_casted_field(ds, &class_field, class);
        }
        Ok(())
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        match method {
            "getvalidvalues" => Some(crate::core::validation::field_validation::field_validation_trait::ValidatorArg::Value(PhpValue::list(self.get_valid_values()))),
            _ => None,
        }
    }
    /// SearchableDropdownTrait::getSchemaDataDefaults() (on SingleSelectField::getSchemaDataDefaults())
    fn get_schema_data_defaults(&self) -> PhpValue {
        let data = super::single_select_field::get_schema_data_defaults(self);
        let mut data = self.update_data_for_schema(data);
        data.set("name", PhpValue::Str(self.get_name()));
        data.set("disabled", PhpValue::Bool(self.is_disabled() || self.is_readonly()));
        if self.is_lazy_loaded {
            data.set("optionUrl", PhpValue::Str(crate::control::join_links(&[&form_field::link(self, None), "search"])));
        } else {
            data.set("options", PhpValue::list(self.get_options_for_schema(false)));
        }
        data
    }
    /// SearchableDropdownTrait::getSchemaStateDefaults(): the value is getDefaultValue() unless lazy loaded
    fn get_schema_state_defaults(&self) -> PhpValue {
        let value = if self.is_lazy_loaded { self.get_formatted_value() } else { super::single_select_field::get_default_value(self) };
        let state = PhpValue::assoc(vec![
            ("name", PhpValue::Str(self.get_name())),
            ("id", PhpValue::Str(self.id())),
            ("value", value),
            ("message", self.base().message.get_schema_message()),
            ("data", PhpValue::arr()),
        ]);
        self.update_data_for_schema(state)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "placeholder" | "getplaceholder" => Some(Value::text(self.get_placeholder())),
            "islazyloaded" | "getislazyloaded" => Some(Value::Bool(self.is_lazy_loaded)),
            "isclearable" | "getisclearable" => Some(Value::Bool(self.is_clearable)),
            "issearchable" | "getissearchable" => Some(Value::Bool(self.is_searchable)),
            "labelfield" | "getlabelfield" => Some(Value::text(self.label_field.as_str())),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
