//! `SilverStripe\Forms\TreeMultiselectField` – a TreeDropdownField that selects several records (a many_many or
//! has_many relation).
//!
//! The record's relation (`$record->$fieldName()`) is given as the field value (a list of IDs), the way
//! setValue($value, $record) reads it; the queries go through the [`TreeDropdownSource`] of the field.
//!
//! Not ported: saveInto() (written by the owner of the record).

use std::rc::Rc;

use super::form_field::{self, FieldRc, FormFieldTrait, Props};
use super::tree_dropdown_field::{self, TreeDropdownField, TreeDropdownNode, TreeDropdownSource, TREE_DROPDOWN_FIELD};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;
use super::tree_multiselect_field_readonly::TreeMultiselectFieldReadonly;

/// PHP class name `SilverStripe\Forms\TreeMultiselectField`.
pub const TREE_MULTISELECT_FIELD: &str = "SilverStripe\\Forms\\TreeMultiselectField";
const ANCESTRY: &[&str] = &[TREE_MULTISELECT_FIELD, TREE_DROPDOWN_FIELD, form_field::FORM_FIELD];

/// `TreeMultiselectField`: a TreeDropdownField that selects several records (a many_many or has_many relation).
#[derive(Clone)]
pub struct TreeMultiselectField {
    /// The parent class part (`TreeDropdownField`); PHP inheritance is modelled by embedding.
    pub tree_dropdown_field: TreeDropdownField,
    /// the relation's setByIDList() (None: saveInto() is not ported for the record)
    pub save_relation: Option<form_field::SaveRelation>,
}

impl TreeMultiselectField {
    /// TreeMultiselectField::__construct($name, $title = null, $sourceObject = Group::class, $keyField = "ID",
    /// $labelField = "Title")
    pub fn new(name: &str, title: Option<PhpValue>, source_object: &str, source: Rc<dyn TreeDropdownSource>) -> TreeMultiselectField {
        let mut t = TreeDropdownField::new(name, title, source_object, source);
        t.label_field = "Title".into();
        t.form_field.remove_extra_class("single");
        t.form_field.add_extra_class("multiple");
        t.form_field.value = PhpValue::str("unchanged");
        TreeMultiselectField { tree_dropdown_field: t, save_relation: None }
    }

    /// TreeMultiselectField::getItems()
    pub fn get_items(&self) -> Vec<TreeDropdownNode> {
        let value = self.get_value();
        // If unchanged, load from record: the record's relation is given as the value (setValue($value, $record))
        if value == PhpValue::str("unchanged") {
            return vec![];
        }
        // Parse ids from value string / array
        let ids: Vec<String> = match &value {
            PhpValue::Str(s) => {
                static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
                RE.get_or_init(|| regex::Regex::new(r"\s*,\s*").unwrap()).split(s.trim()).map(str::to_string).collect()
            }
            PhpValue::Array(_) => value.values().iter().map(PhpValue::to_php_string).collect(),
            _ => vec![],
        };
        // Filter out empty strings
        let ids: Vec<i64> = ids.iter().filter(|i| !i.is_empty() && *i != "0").filter_map(|i| i.parse::<i64>().ok()).collect();
        // No value
        if ids.is_empty() {
            return vec![];
        }
        // Query source records by value field
        self.tree_dropdown_field.source.by_ids(&ids)
    }
}

impl FormFieldTrait for TreeMultiselectField {
    /// TreeMultiselectField::saveInto(): `$record->$fieldName()->setByIDList()` of the items' IDs (an `unchanged`
    /// value loads the items from the record's relation: they stay as they are)
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        if self.get_value() == PhpValue::str("unchanged") {
            return Ok(());
        }
        let ids: Vec<i64> = self.get_items().iter().map(|n| n.id).collect();
        match &self.save_relation {
            Some(save) => save(ds, record, &ids),
            None => super::multi_select_field::save_relation_ids(ds, record, &self.get_name(), &ids).unwrap_or_else(|| {
                Err(crate::orm::data_object::OrmError::logic(format!("{}::saveInto() of a non-relation is not ported", self.class_ancestry().first().copied().unwrap_or(""))))
            }),
        }
    }
    crate::form_field_boilerplate!(tree_dropdown_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn extra_class(&self) -> String {
        tree_dropdown_field::extra_class(self, &self.tree_dropdown_field)
    }
    fn get_attributes(&self) -> PhpValue {
        tree_dropdown_field::get_attributes(self, &self.tree_dropdown_field)
    }
    /// TreeMultiselectField::setValue(): a form-submitted `unchanged` implies an empty set
    fn set_value(&mut self, value: PhpValue) {
        let value = if value == PhpValue::str("unchanged") { PhpValue::arr() } else { value };
        self.base_mut().value = value;
    }
    fn data_value(&self) -> PhpValue {
        data_value(self)
    }
    fn field(&self, r: &Renderer, props: Props) -> String {
        field(self, self, r, props)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self, self)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        get_schema_state_defaults(self, self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self, self)
    }
    fn get_schema_validation(&self) -> PhpValue {
        tree_dropdown_field::get_schema_validation(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        tree_dropdown_field::lookup(self, &self.tree_dropdown_field, name, args, r)
    }
}

/// TreeMultiselectField::performReadonlyTransformation(): a TreeMultiselectField_Readonly copy (castedCopy() keeps
/// the value: the relation's IDs)
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait, t: &TreeMultiselectField) -> FieldRc {
    let d = &t.tree_dropdown_field;
    let mut copy = TreeMultiselectField::new(&d.form_field.name, None, &d.source_object, d.source.clone());
    copy.tree_dropdown_field.form_field.readonly = true;
    copy.tree_dropdown_field.key_field = d.key_field.clone();
    copy.tree_dropdown_field.label_field = d.label_field.clone();
    copy.tree_dropdown_field.title_field = d.title_field.clone();
    form_field::casted_copy(this, form_field::rc(TreeMultiselectFieldReadonly { tree_multiselect_field: copy }))
}

/// TreeMultiselectField::dataValue()
pub fn data_value(t: &TreeMultiselectField) -> PhpValue {
    PhpValue::list(t.get_items().iter().map(|i| PhpValue::Int(i.id)).collect())
}

/// TreeMultiselectField::Field()
pub fn field(this: &dyn FormFieldTrait, t: &TreeMultiselectField, r: &Renderer, mut props: Props) -> String {
    let items = t.get_items();
    let empty_title = r.engine.i18n.t("SilverStripe\\Forms\\DropdownField.CHOOSE", "(Choose)", &[]);
    let mut value = String::new();
    let title = if items.is_empty() {
        empty_title.clone()
    } else {
        let titles: Vec<String> = items.iter().map(|i| crate::view::dbfield::raw2xml(&i.title.to_php_string())).collect();
        let mut ids: Vec<i64> = items.iter().map(|i| i.id).collect();
        ids.sort();
        value = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        titles.join(", ")
    };
    let mut link = String::new();
    if this.base().form.is_some() {
        link = form_field::link(this, Some("tree"));
        if !value.is_empty() {
            link = crate::control::join_links(&[&link, &format!("?forceValue={value}")]);
        }
    }
    props.insert("Title".into(), Value::html(title));
    props.insert("EmptyTitle".into(), Value::text(empty_title));
    props.insert("Link".into(), Value::text(link));
    props.insert("Value".into(), Value::text(value.clone()));
    props.insert("FormattedValue".into(), Value::text(value));
    form_field::field(this, r, props)
}

/// TreeMultiselectField::getSchemaStateDefaults()
pub fn get_schema_state_defaults(this: &dyn FormFieldTrait, t: &TreeMultiselectField) -> PhpValue {
    let mut data = form_field::get_schema_state_defaults(this);
    let mut d = data.get("data").cloned().unwrap_or_else(PhpValue::arr);
    d.set("cacheKey", t.tree_dropdown_field.source.cache_key());
    d.set("showSelectedPath", PhpValue::Bool(t.tree_dropdown_field.show_selected_path));
    // unset($data['data']['valueObject'])
    let items = t.get_items();
    let values: Vec<PhpValue> = items
        .iter()
        .map(|i| {
            PhpValue::assoc(vec![
                ("id", PhpValue::Int(i.id)),
                ("title", i.title.clone()),
                ("parentid", PhpValue::Int(i.parent_id)),
                // `$item->obj($labelField)->getSchemaValue()`: the HTML of TreeTitle, else the raw value
                // (the default label field Title)
                ("treetitle", if t.tree_dropdown_field.label_field == "TreeTitle" { i.treetitle.clone() } else { i.title.clone() }),
            ])
        })
        .collect();
    d.set("valueObjects", PhpValue::list(values));
    data.set("data", d);
    // cannot rely on $this->value as this could be a many-many relationship
    let mut ids: Vec<i64> = items.iter().map(|i| i.id).collect();
    if ids.is_empty() {
        data.set("value", PhpValue::str("unchanged"));
    } else {
        ids.sort();
        data.set("value", PhpValue::list(ids.into_iter().map(PhpValue::Int).collect()));
    }
    data
}

/// TreeMultiselectField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, t: &TreeMultiselectField) -> PhpValue {
    let d0 = &t.tree_dropdown_field;
    let mut data = form_field::get_schema_data_defaults(this);
    let mut d = data.get("data").cloned().unwrap_or_else(PhpValue::arr);
    d = d.merge(&PhpValue::assoc(vec![
        ("urlTree", PhpValue::Str(form_field::link(this, Some("tree")))),
        ("showSearch", PhpValue::Bool(d0.show_search)),
        ("treeBaseId", PhpValue::Int(d0.base_id)),
        ("emptyString", PhpValue::Str(d0.get_empty_string())),
        ("hasEmptyDefault", PhpValue::Bool(false)),
        ("multiple", PhpValue::Bool(true)),
    ]));
    data.set("data", d);
    data
}
