//! DataObject::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): a GridField of the relation
//! with GridFieldConfig_RelationEditor, and the parts of the related class it reads (summaryFields(),
//! searchableFields() names, i18n_plural_name(), require_sudo_mode).
//!
//! The `summary_fields`, `searchable_fields`, `require_sudo_mode` config of a class is registered by its
//! module with [`register_model_config`].

use std::rc::Rc;
use std::sync::RwLock;

use super::form_field::{name_to_label, rc, FieldRc};
use super::form_scaffolder::{field_labels_without_relations, RelationArgs};
use super::grid_field::grid_field::{ArrayRecord, GridFieldComponent, GridFieldList, GridList, GridModel, GridRecord};
use super::grid_field::grid_field_action_menu::GridFieldActionMenu;
use super::grid_field::grid_field_add_existing_autocompleter::GridFieldAddExistingAutocompleter;
use super::grid_field::grid_field_add_new_button::GridFieldAddNewButton;
use super::grid_field::grid_field_button_row::GridFieldButtonRow;
use super::grid_field::grid_field_data_columns::GridFieldDataColumns;
use super::grid_field::grid_field_delete_action::GridFieldDeleteAction;
use super::grid_field::grid_field_detail_form::GridFieldDetailForm;
use super::grid_field::grid_field_edit_button::GridFieldEditButton;
use super::grid_field::grid_field_filter_header::GridFieldFilterHeader;
use super::grid_field::grid_field_page_count::GridFieldPageCount;
use super::grid_field::grid_field_paginator::GridFieldPaginator;
use super::grid_field::grid_field_sortable_header::GridFieldSortableHeader;
use super::grid_field::grid_field_toolbar_header::GridFieldToolbarHeader;
use super::grid_field_form_field::GridFieldFormField;
use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::many_many_list::ManyManyList;
use crate::php_serialize::PhpValue;
use crate::view::value::Value;
use crate::view::Engine;

/// The model config a GridField reads of a class
#[derive(Clone, Copy, Default)]
pub struct ModelConfig {
    /// `summary_fields`: (field, label); a label equal to the field is localised
    pub summary_fields: &'static [(&'static str, &'static str)],
    /// `searchable_fields` names (None: the database backed summary fields)
    pub searchable_fields: Option<&'static [&'static str]>,
    /// `require_sudo_mode`
    pub require_sudo_mode: bool,
    /// `plural_name`
    pub plural_name: Option<&'static str>,
}

static CONFIG: RwLock<Vec<(&'static str, ModelConfig)>> = RwLock::new(Vec::new());

/// An extension's `updateConfig()` of GridFieldConfig_RelationEditor
pub type ConfigUpdate = fn(&mut Vec<Rc<dyn GridFieldComponent>>);

static RELATION_EDITOR_EXTENSIONS: RwLock<Vec<ConfigUpdate>> = RwLock::new(Vec::new());

/// The extensions of GridFieldConfig_RelationEditor (`updateConfig()` at the end of the constructor)
pub fn register_relation_editor_extension(update: ConfigUpdate) {
    let mut l = RELATION_EDITOR_EXTENSIONS.write().unwrap();
    if !l.iter().any(|u| std::ptr::fn_addr_eq(*u, update)) {
        l.push(update);
    }
}

/// The model config of `class` (inherited by its subclasses)
pub fn register_model_config(class: &'static str, config: ModelConfig) {
    let mut l = CONFIG.write().unwrap();
    if !l.iter().any(|(c, _)| *c == class) {
        l.push((class, config));
    }
}

/// The config of the framework's model classes
const FRAMEWORK: &[(&str, ModelConfig)] = &[
    (
        crate::security::member::CLASS,
        ModelConfig {
            summary_fields: &[("FirstName", "FirstName"), ("Surname", "Surname"), ("Email", "Email")],
            searchable_fields: Some(&["FirstName", "Surname", "Email"]),
            require_sudo_mode: true,
            plural_name: None,
        },
    ),
    ("SilverStripe\\Security\\Group", ModelConfig { summary_fields: &[], searchable_fields: None, require_sudo_mode: true, plural_name: None }),
    ("SilverStripe\\Security\\Permission", ModelConfig { summary_fields: &[], searchable_fields: None, require_sudo_mode: true, plural_name: None }),
    ("SilverStripe\\Security\\PermissionRole", ModelConfig { summary_fields: &[], searchable_fields: None, require_sudo_mode: true, plural_name: Some("Roles") }),
    ("SilverStripe\\Security\\PermissionRoleCode", ModelConfig { summary_fields: &[], searchable_fields: None, require_sudo_mode: true, plural_name: None }),
];

/// The config of the class or its nearest configured ancestor
pub fn model_config(class: &str) -> ModelConfig {
    let l = CONFIG.read().unwrap();
    DataObjectSchema::ancestry(class)
        .iter()
        .rev()
        .find_map(|c| l.iter().chain(FRAMEWORK.iter()).find(|(k, _)| k == c).map(|(_, v)| *v))
        .unwrap_or_default()
}

fn has_db_field(class: &str, name: &str) -> bool {
    DataObjectSchema::field_spec(class, name).is_some()
}

/// DataObject::summaryFields()
pub fn summary_fields(class: &str, e: &Engine) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = model_config(class).summary_fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    if fields.is_empty() {
        // the usual suspects
        for (name, label) in [("Name", "Name"), ("Title", "Title"), ("Description", "Description"), ("FirstName", "First Name")] {
            if has_db_field(class, name) {
                fields.push((name.into(), label.into()));
            }
        }
    }
    if fields.is_empty() {
        fields.push(("ID".into(), "ID".into()));
    }
    // localize a label that is the field name
    let labels = field_labels_without_relations(class, e);
    for (name, label) in fields.iter_mut() {
        if *name == *label {
            if let Some((_, l)) = labels.iter().find(|(k, _)| k == name) {
                *label = l.clone();
            }
        }
    }
    fields
}

/// array_keys(DataObject::searchableFields())
pub fn searchable_fields(class: &str, e: &Engine) -> Vec<String> {
    match model_config(class).searchable_fields {
        Some(names) => names.iter().map(|s| s.to_string()).collect(),
        // getDatabaseBackedField() of the summary fields
        None => summary_fields(class, e).into_iter().map(|(k, _)| k).filter(|k| k == "ID" || has_db_field(class, k)).collect(),
    }
}

/// DataObject::i18n_plural_name()
pub fn plural_name(class: &str, e: &Engine) -> String {
    let default = match model_config(class).plural_name {
        Some(p) => p.to_string(),
        None => {
            // singular_name(): the short class name split into words; plural: +s (y → ies)
            let short = class.rsplit('\\').next().unwrap_or(class);
            let singular = name_to_label(short);
            match singular.strip_suffix('y') {
                Some(stem) if !stem.ends_with(['a', 'e', 'i', 'o', 'u']) => format!("{stem}ies"),
                _ => format!("{singular}s"),
            }
        }
    };
    e.translate(&format!("{class}.PLURALNAME"), &default)
}

/// `$ownerRecord->$relationName()`: the related records
pub fn relation_records(a: &RelationArgs) -> Vec<DataObject> {
    let ds = a.ctx.ds;
    if a.many_many {
        let Some(list) = ManyManyList::for_relation(a.owner, a.relation_name) else { return vec![] };
        let ids = list.column_ids(ds).unwrap_or_default();
        if ids.is_empty() {
            return vec![];
        }
        DataList::create(a.class).by_ids(&ids).to_vec(ds).unwrap_or_default()
    } else {
        a.owner.related(ds, a.relation_name).unwrap_or_default()
    }
}

/// `$ownerRecord->$relationName()` as the GridField's list: the HasManyList / ManyManyList (a DataList), an
/// empty list for an unsaved owner (UnsavedRelationList)
pub fn relation_list(a: &RelationArgs) -> Option<DataList> {
    if a.owner.id() == 0 {
        return None;
    }
    if a.many_many {
        Some(ManyManyList::for_relation(a.owner, a.relation_name)?.list())
    } else {
        let (class, key) = DataObjectSchema::has_many_component(a.owner.class(), a.relation_name)?;
        Some(DataList::create(&class).filter(&key, PhpValue::Int(a.owner.id())))
    }
}

fn to_value(v: PhpValue) -> Value {
    match v {
        PhpValue::Null => Value::Null,
        v => Value::varchar(v.to_php_string()),
    }
}

/// DataObject::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): `GridField::create($relationName,
/// $fieldTitle, $ownerRecord->$relationName(), GridFieldConfig_RelationEditor::create())`, in its own tab
pub fn default_relation_field(a: &RelationArgs) -> (FieldRc, bool) {
    let e = a.ctx.e;
    let class = a.class;
    let summary = summary_fields(class, e);
    let db_fields: Vec<String> = DataObjectSchema::field_specs(class).into_iter().map(|(n, _)| n).collect();
    let model = GridModel {
        class: class.to_string(),
        plural_name: plural_name(class, e),
        summary_fields: summary.clone(),
        searchable_fields: searchable_fields(class, e),
        sortable: db_fields.clone(),
        filterable: db_fields,
        general_search_field: "q".into(),
        require_sudo_mode: model_config(class).require_sudo_mode,
        search_fields: vec![],
    };
    let columns = summary.clone();
    let list = match relation_list(a) {
        Some(list) => GridFieldList::data_list(list, move |_ds, o, _r| {
            let fields = columns.iter().map(|(k, _)| (k.clone(), to_value(if k == "ID" { PhpValue::Int(o.id()) } else { o.get_field(k) }))).collect();
            Rc::new(ArrayRecord::new(o.id(), o.class(), fields)) as Rc<dyn GridRecord>
        }),
        None => GridFieldList::ArrayList(vec![]),
    };
    // DataObject::canCreate(): ADMIN
    let can_create = a.ctx.member.is_some_and(|m| m.has_permission(&["ADMIN"]));
    let singular = e.translate(&format!("{class}.SINGULARNAME"), &name_to_label(class.rsplit('\\').next().unwrap_or(class)));
    // GridFieldConfig_RelationEditor::__construct()
    let mut components: Vec<Rc<dyn GridFieldComponent>> = vec![
        Rc::new(GridFieldButtonRow::new("before")),
        Rc::new(GridFieldAddNewButton::new("buttons-before-left", can_create, &singular)),
        Rc::new(GridFieldAddExistingAutocompleter::new("buttons-before-right")),
        Rc::new(GridFieldToolbarHeader),
        Rc::new(GridFieldSortableHeader::default()),
        Rc::new(GridFieldFilterHeader::default()),
        Rc::new(GridFieldDataColumns::default()),
        Rc::new(GridFieldEditButton::default()),
        Rc::new(GridFieldDeleteAction::new(true)),
        Rc::new(GridFieldActionMenu),
        Rc::new(GridFieldPageCount::new("toolbar-header-right")),
        Rc::new(GridFieldPaginator::new(None)),
        Rc::new(GridFieldDetailForm::default()),
    ];
    for update in RELATION_EDITOR_EXTENSIONS.read().unwrap().iter() {
        update(&mut components);
    }
    let mut gf = GridFieldFormField::new(a.relation_name, Some(a.title.clone()), model, list, components);
    gf.list_source = Some(if a.many_many {
        GridList::ManyMany { parent_class: a.owner.class().to_string(), parent_id: a.owner.id(), relation: a.relation_name.to_string() }
    } else {
        GridList::HasMany { parent_class: a.owner.class().to_string(), parent_id: a.owner.id(), relation: a.relation_name.to_string() }
    });
    (rc(gf), true)
}

/// Member::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): scaffoldFormFieldForManyRelation(), a
/// SearchableMultiDropdownField of all members (lazy loaded over the has_one threshold), in the main tab
pub fn member_relation_field(a: &RelationArgs) -> (FieldRc, bool) {
    use super::form_scaffolder::{DataListSource, DROPDOWN_FIELD_THRESHOLD};
    use super::searchable_multi_dropdown_field::{SearchableDropdownSource, SearchableMultiDropdownField};
    let count = DataList::create(a.class).count(a.ctx.ds).unwrap_or(0);
    let over_threshold = DROPDOWN_FIELD_THRESHOLD == 0 || count > DROPDOWN_FIELD_THRESHOLD;
    let source: Rc<dyn SearchableDropdownSource> = Rc::new(DataListSource { class: a.class.to_string(), env: a.ctx.env.clone() });
    let mut f = SearchableMultiDropdownField::new(&a.ctx.e.i18n, a.relation_name, Some(a.title.clone()), Some(source), PhpValue::Null, "Title");
    f.set_is_lazy_loaded(over_threshold);
    if DROPDOWN_FIELD_THRESHOLD > 0 {
        f.lazy_load_limit = DROPDOWN_FIELD_THRESHOLD;
    }
    (rc(f), false)
}
