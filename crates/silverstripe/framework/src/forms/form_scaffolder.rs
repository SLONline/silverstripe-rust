//! `SilverStripe\Forms\FormScaffolder` and the parts of DataObject it calls: scaffoldFormFields(),
//! fieldLabels() / fieldLabel(), scaffoldFormFieldForHasOne() (and the has_many / many_many variants).
//!
//! Class-specific overrides that PHP implements as methods of the model classes are registered by the
//! modules that own those classes: [`register_has_one_scaffolder`] (scaffoldFormFieldForHasOne()),
//! [`register_field_labels`] (fieldLabels() / field_labels config), [`register_update_form_scaffolder`]
//! (updateFormScaffolder extension hook) and [`register_relation_scaffolder`] (the GridField of a has_many
//! or many_many relation, which needs the request's form context).

use std::rc::Rc;
use std::sync::RwLock;

use super::field_list::FieldList;
use super::file_handle_field::StoreHolder;
use super::form_field::{name_to_label, rc, FieldRc};
use super::searchable_dropdown_field::SearchableDropdownField;
use super::searchable_multi_dropdown_field::SearchableDropdownSource;
use super::tab::Tab;
use super::tab_set::TabSet;
use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::data_object_schema::{DataObjectSchema, DATA_OBJECT};
use crate::orm::field_type::db_field::DBField;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// `FormScaffolder::class`.
pub const CLASS: &str = "SilverStripe\\Forms\\FormScaffolder";

/// DBForeignKey.dropdown_field_threshold
pub const DROPDOWN_FIELD_THRESHOLD: i64 = 100;

/// What the scaffolder needs of the request
pub struct ScaffoldContext<'a> {
    /// The data store of the request.
    pub ds: &'a DataStore,
    /// The template engine (translations, templates).
    pub e: &'a Engine,
    /// the request's data store for fields that query later (the dropdown sources)
    pub env: Option<Rc<dyn StoreHolder>>,
    /// the current member (canCreate() of the GridField's add button)
    pub member: Option<&'a crate::security::Member>,
}

/// `$includeRelations`: false, true, or the relation types named as keys
#[derive(Clone, Debug, PartialEq, Default)]
pub enum IncludeRelations {
    #[default]
    /// `false`: no relations.
    None,
    /// `true`: all relation types.
    All,
    /// Only the relation types set to true.
    Some {
        /// `has_many` relations
        has_many: bool,
        /// `many_many` relations
        many_many: bool,
    },
}

impl IncludeRelations {
    fn has_many(&self) -> bool {
        matches!(self, IncludeRelations::All | IncludeRelations::Some { has_many: true, .. })
    }
    fn many_many(&self) -> bool {
        matches!(self, IncludeRelations::All | IncludeRelations::Some { many_many: true, .. })
    }
}

/// `new $fieldClass($fieldName)` of `fieldClasses`
pub type FieldFactory = fn(&str) -> FieldRc;

/// FormScaffolder (the public properties)
#[derive(Clone, Default)]
pub struct FormScaffolder {
    /// `$tabbed`: put the fields into a `Root` TabSet.
    pub tabbed: bool,
    /// `$mainTabOnly`: only set up the `Root.Main` tab, without scaffolding any fields.
    pub main_tab_only: bool,
    /// `$restrictFields`: scaffold only these fields (empty = all).
    pub restrict_fields: Vec<String>,
    /// `$ignoreFields`: fields not to scaffold.
    pub ignore_fields: Vec<String>,
    /// `$fieldClasses`: field name => the field class to use instead of the scaffolded one.
    pub field_classes: Vec<(String, FieldFactory)>,
    /// `$includeRelations`: which relation types get fields.
    pub include_relations: IncludeRelations,
    /// `$restrictRelations`: scaffold only these relations (empty = all).
    pub restrict_relations: Vec<String>,
    /// `$ignoreRelations`: relations not to scaffold.
    pub ignore_relations: Vec<String>,
}

/// The arguments of scaffoldFormFieldForHasOne()
pub struct HasOneArgs<'a> {
    /// the class of the related record (the singleton the method is called on)
    pub class: &'a str,
    /// The has_one field name (`<Relation>ID`).
    pub field_name: &'a str,
    /// The field title (None = derived from the name).
    pub title: Option<PhpValue>,
    /// The has_one relation name.
    pub relation_name: &'a str,
    /// The record the form is for.
    pub owner: &'a DataObject,
    /// The scaffold context.
    pub ctx: &'a ScaffoldContext<'a>,
}

/// The arguments of scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany() (and the
/// `fieldClasses` override of a relation)
pub struct RelationArgs<'a> {
    /// The class of the related records.
    pub class: &'a str,
    /// The relation name.
    pub relation_name: &'a str,
    /// The field title.
    pub title: PhpValue,
    /// The record the form is for.
    pub owner: &'a DataObject,
    /// Whether it is a many_many (else has_many) relation.
    pub many_many: bool,
    /// The scaffold context.
    pub ctx: &'a ScaffoldContext<'a>,
}

pub use super::form_scaffolder_relations::default_relation_field;

/// A class's own `scaffoldFormFieldForHasOne()` (None = use the default).
pub type HasOneScaffolder = fn(&HasOneArgs) -> Option<FieldRc>;
/// Returns the field and `$includeInOwnTab`
pub type RelationScaffolder = fn(&RelationArgs) -> Option<(FieldRc, bool)>;
/// An `updateFieldLabels()` extension hook: adds or changes `(field, label)` pairs.
pub type FieldLabelsHook = fn(&Engine, &mut Vec<(String, String)>);
/// An `updateFormScaffolder()` extension hook.
pub type UpdateFormScaffolderHook = fn(&mut FormScaffolder, &DataObject);

static HAS_ONE: RwLock<Vec<(&'static str, HasOneScaffolder)>> = RwLock::new(Vec::new());
static LABELS: RwLock<Vec<(&'static str, FieldLabelsHook)>> = RwLock::new(Vec::new());
static UPDATE: RwLock<Vec<(&'static str, UpdateFormScaffolderHook)>> = RwLock::new(Vec::new());
static RELATION: RwLock<Vec<(&'static str, RelationScaffolder)>> = RwLock::new(Vec::new());

fn register<T: Copy>(list: &RwLock<Vec<(&'static str, T)>>, class: &'static str, hook: T) {
    let mut l = list.write().unwrap();
    if !l.iter().any(|(c, _)| *c == class) {
        l.push((class, hook));
    }
}

/// `{class}::scaffoldFormFieldForHasOne()` (applies to the class and its subclasses)
pub fn register_has_one_scaffolder(class: &'static str, hook: HasOneScaffolder) {
    register(&HAS_ONE, class, hook);
}

/// `{class}::fieldLabels()`: changes the labels of its parent (field_labels config, overrides)
pub fn register_field_labels(class: &'static str, hook: FieldLabelsHook) {
    register(&LABELS, class, hook);
}

/// An extension's updateFormScaffolder() on `class` and its subclasses
pub fn register_update_form_scaffolder(class: &'static str, hook: UpdateFormScaffolderHook) {
    register(&UPDATE, class, hook);
}

/// `{class}::scaffoldFormFieldForHasMany()` / `scaffoldFormFieldForManyMany()` (the class and its subclasses;
/// [`RelationArgs::many_many`] tells which); the default is [`default_relation_field`]
pub fn register_relation_scaffolder(class: &'static str, hook: RelationScaffolder) {
    register(&RELATION, class, hook);
}

/// The nearest registered hook in the class's ancestry
fn nearest<T: Copy>(list: &RwLock<Vec<(&'static str, T)>>, class: &str) -> Option<T> {
    let l = list.read().unwrap();
    DataObjectSchema::ancestry(class).iter().rev().find_map(|c| l.iter().find(|(k, _)| k == c).map(|(_, h)| *h))
}

/// Priority::mergeArray(): a later key keeps the position of the first
fn merge(out: &mut Vec<(String, String)>, name: String, value: String) {
    match out.iter_mut().find(|(k, _)| *k == name) {
        Some(e) => e.1 = value,
        None => out.push((name, value)),
    }
}

/// `Config::inst()->get($class, 'db', Config::UNINHERITED)`: the extensions' db, then the class's
fn db_uninherited(class: &str) -> Vec<(String, String)> {
    let Some(spec) = DataObjectSchema::spec(class) else { return vec![] };
    let mut out = vec![];
    // the extensions applied to the class or inherited (an inherited extension adds the same fields again)
    for x in DataObjectSchema::extensions(class).into_iter().rev() {
        for (n, s) in x.extra_db(class) {
            merge(&mut out, n, s);
        }
    }
    let db = DataObjectSchema::hooks(class).and_then(|h| h.schema_db()).unwrap_or(spec.db);
    for (n, s) in db {
        merge(&mut out, n.to_string(), s.to_string());
    }
    out
}

/// `$obj->config()->get('db')`: parents first, then each subclass's own
pub fn config_db(class: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for c in DataObjectSchema::ancestry(class) {
        for (n, s) in db_uninherited(&c) {
            merge(&mut out, n, s);
        }
    }
    out
}

/// `Generated("Boolean", "<expression>", "STORED")`: the child spec of a DBGenerated field
fn generated_child_spec(spec: &str) -> Option<String> {
    let args = spec.trim().strip_prefix("Generated(")?;
    let start = args.find('"')? + 1;
    let end = args[start..].find('"')? + start;
    Some(args[start..end].to_string())
}

/// `$obj->hasOne()`: the has_one relations of the class and its ancestors (parents first)
pub fn has_one(class: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for c in DataObjectSchema::ancestry(class) {
        for (n, s) in DataObjectSchema::has_one_uninherited(&c) {
            merge(&mut out, n, s);
        }
    }
    out
}

/// `$obj->hasMany()`
pub fn has_many(class: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for c in DataObjectSchema::ancestry(class) {
        for (n, s) in DataObjectSchema::has_many_uninherited(&c) {
            merge(&mut out, n, s);
        }
    }
    out
}

static DATA_OBJECT_MANY_MANY: RwLock<Vec<(&'static str, &'static str)>> = RwLock::new(Vec::new());

/// A `many_many` (through) relation an extension of DataObject adds to every class (SiteTreeLinkTracking's
/// LinkTracking, FileLinkTracking's FileTracking): (relation, related class). Register them in module order: the
/// config of an extension applied later merges first
pub fn register_data_object_many_many(name: &'static str, class: &'static str) {
    let mut l = DATA_OBJECT_MANY_MANY.write().unwrap();
    if !l.iter().any(|(n, _)| *n == name) {
        l.insert(0, (name, class));
    }
}

/// `$obj->manyMany()`: many_many and belongs_many_many (DataObject's extensions first)
pub fn many_many(class: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = DATA_OBJECT_MANY_MANY.read().unwrap().iter().map(|(n, c)| (n.to_string(), c.to_string())).collect();
    for c in DataObjectSchema::ancestry(class) {
        for (n, s) in DataObjectSchema::many_many_uninherited(&c) {
            merge(&mut out, n, s);
        }
        if let Some(spec) = DataObjectSchema::spec(&c) {
            for (n, s) in spec.belongs_many_many {
                merge(&mut out, n.to_string(), s.to_string());
            }
        }
    }
    out
}

/// DataObject::fieldLabels($includerelations = true)
pub fn field_labels(class: &str, e: &Engine) -> Vec<(String, String)> {
    labels_of(class, e, true)
}

/// DataObject::fieldLabels(false)
pub fn field_labels_without_relations(class: &str, e: &Engine) -> Vec<(String, String)> {
    labels_of(class, e, false)
}

fn labels_of(class: &str, e: &Engine, include_relations: bool) -> Vec<(String, String)> {
    let mut labels: Vec<(String, String)> = vec![];
    let ancestry = DataObjectSchema::ancestry(class);
    for c in ancestry.iter().rev() {
        let spec = DataObjectSchema::spec(c);
        let mut types: Vec<(&str, Vec<String>)> = vec![("db", db_uninherited(c).into_iter().map(|(n, _)| n).collect())];
        types.push(("has_one", DataObjectSchema::has_one_uninherited(c).into_iter().map(|(n, _)| n).collect()));
        types.push(("has_many", DataObjectSchema::has_many_uninherited(c).into_iter().map(|(n, _)| n).collect()));
        types.push(("many_many", DataObjectSchema::many_many_uninherited(c).into_iter().map(|(n, _)| n).collect()));
        types.push(("belongs_many_many", spec.map(|s| s.belongs_many_many.iter().map(|(n, _)| n.to_string()).collect()).unwrap_or_default()));
        if !include_relations {
            types.truncate(1);
        }
        for (ty, names) in types {
            for name in names {
                let label = e.translate(&format!("{c}.{ty}_{name}"), &name_to_label(&name));
                merge(&mut labels, name, label);
            }
        }
    }
    // the classes' own fieldLabels(): parent::fieldLabels() first
    let hooks = LABELS.read().unwrap().clone();
    for c in &ancestry {
        super::form_scaffolder_labels::apply(c, e, &mut labels);
        for (k, hook) in &hooks {
            if k == c {
                hook(e, &mut labels);
            }
        }
    }
    labels
}

/// DataObject::fieldLabel()
pub fn field_label(class: &str, name: &str, e: &Engine) -> String {
    field_labels(class, e).into_iter().find(|(k, _)| k == name).map(|(_, v)| v).unwrap_or_else(|| name_to_label(name))
}

/// The records of a DataList as dropdown options: `[ID, $item->Title]` (DataObject::getTitle())
pub struct DataListSource {
    /// The class of the listed records.
    pub class: String,
    /// The request's data store (None = no options).
    pub env: Option<Rc<dyn StoreHolder>>,
}

impl DataListSource {
    fn query(&self, ids: Option<&[i64]>) -> Vec<(i64, PhpValue)> {
        let Some(env) = &self.env else { return vec![] };
        let mut list = DataList::create(&self.class);
        if let Some(ids) = ids {
            list = list.by_ids(ids);
        }
        list.to_vec(env.store()).unwrap_or_default().iter().map(|o| (o.id(), title_of(o))).collect()
    }
}

/// DataObject::getTitle(): the Title field, else Name, else "#ID" (Member::getTitle(): "Surname, FirstName")
fn title_of(o: &DataObject) -> PhpValue {
    if DataObjectSchema::ancestry(o.class()).iter().any(|c| c == crate::security::member::CLASS) {
        let part = |f: &str| Some(o.get_field(f).to_php_string()).filter(|s| !s.is_empty());
        return match (part("Surname"), part("FirstName")) {
            (Some(s), Some(f)) => PhpValue::Str(format!("{s}, {f}")),
            (Some(n), None) | (None, Some(n)) => PhpValue::Str(n),
            (None, None) => PhpValue::Null,
        };
    }
    for f in ["Title", "Name"] {
        if DataObjectSchema::field_spec(o.class(), f).is_some() {
            return o.get_field(f);
        }
    }
    PhpValue::Str(format!("#{}", o.id()))
}

impl SearchableDropdownSource for DataListSource {
    fn items(&self, _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(None)
    }
    fn by_ids(&self, ids: &[i64], _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(Some(ids))
    }
}

/// DataObject::scaffoldFormFieldForHasOne(): a SearchableDropdownField of the related class's records,
/// lazy loaded over the threshold
pub fn default_has_one_field(a: &HasOneArgs) -> FieldRc {
    // `hasField('Title')`: DataObject::getTitle() always exists
    let label_field = "Title";
    let count = DataList::create(a.class).count(a.ctx.ds).unwrap_or(0);
    let over_threshold = DROPDOWN_FIELD_THRESHOLD == 0 || count > DROPDOWN_FIELD_THRESHOLD;
    let source: Rc<dyn SearchableDropdownSource> = Rc::new(DataListSource { class: a.class.to_string(), env: a.ctx.env.clone() });
    let value = a.owner.get_field(&format!("{}ID", a.relation_name));
    let mut f = SearchableDropdownField::new(&a.ctx.e.i18n, a.field_name, a.title.clone(), Some(source), value, label_field);
    f.set_is_lazy_loaded(over_threshold);
    if DROPDOWN_FIELD_THRESHOLD > 0 {
        f.lazy_load_limit = DROPDOWN_FIELD_THRESHOLD;
    }
    rc(f)
}

pub(crate) fn scaffold_has_one(a: &HasOneArgs) -> Option<FieldRc> {
    match nearest(&HAS_ONE, a.class) {
        Some(hook) => hook(a),
        None => Some(default_has_one_field(a)),
    }
}

impl FormScaffolder {
    /// DataObject::scaffoldFormFields($params) up to getFieldList(): the params, then updateFormScaffolder
    pub fn for_object(mut self, obj: &DataObject) -> FormScaffolder {
        let hooks = UPDATE.read().unwrap().clone();
        let ancestry = DataObjectSchema::ancestry(obj.class());
        for (c, hook) in hooks {
            if ancestry.iter().any(|a| a == c) {
                hook(&mut self, obj);
            }
        }
        self
    }

    fn field_class(&self, name: &str) -> Option<FieldFactory> {
        self.field_classes.iter().find(|(n, _)| n == name).map(|(_, f)| *f)
    }

    fn skip_field(&self, name: &str) -> bool {
        (!self.restrict_fields.is_empty() && !self.restrict_fields.iter().any(|f| f == name)) || self.ignore_fields.iter().any(|f| f == name)
    }

    fn skip_relation(&self, name: &str) -> bool {
        (!self.restrict_relations.is_empty() && !self.restrict_relations.iter().any(|f| f == name)) || self.ignore_relations.iter().any(|f| f == name)
    }

    fn add(&self, fields: &FieldList, field: FieldRc) {
        if self.tabbed {
            let _ = fields.add_field_to_tab("Root.Main", field, None);
        } else {
            fields.push(field);
        }
    }

    /// FormScaffolder::getFieldList()
    pub fn get_field_list(&self, obj: &DataObject, ctx: &ScaffoldContext) -> FieldList {
        let e = ctx.e;
        let class = obj.class();
        let fields = FieldList::new(vec![]);
        if self.tabbed {
            let main = Tab::new("Main", Some(&e.t(&format!("{CLASS}.TABMAIN"), "Main", &[])), vec![]);
            fields.push(rc(TabSet::new("Root", None, vec![rc(main)])));
        }
        if self.main_tab_only {
            return fields;
        }
        let labels = field_labels(class, e);
        let label = |name: &str| -> PhpValue {
            PhpValue::Str(labels.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_else(|| name_to_label(name)))
        };
        // logical fields directly specified in db config
        for (name, spec) in config_db(class) {
            if self.skip_field(&name) {
                continue;
            }
            let field = match self.field_class(&name) {
                Some(factory) => Some(factory(&name)),
                None => match generated_child_spec(&spec) {
                    // DBGenerated::scaffoldFormField(): the child field's, read only
                    Some(child) => DBField::create_field(&child, PhpValue::Null, &name)
                        .scaffold_form_field(None, e)
                        .map(|f| f.borrow().perform_readonly_transformation()),
                    None => obj.db_object(&name).and_then(|f| f.scaffold_form_field(None, e)),
                },
            };
            let Some(field) = field else { continue };
            field.borrow_mut().set_title(label(&name));
            self.add(&fields, field);
        }
        // has_one relation fields
        for (relationship, component) in has_one(class) {
            if self.skip_field(&relationship) {
                continue;
            }
            // a polymorphic has_one is composite: DBPolymorphicForeignKey scaffolds nothing
            if component == DATA_OBJECT {
                if let Some(factory) = self.field_class(&relationship) {
                    let field = factory(&relationship);
                    field.borrow_mut().set_title(label(&relationship));
                    self.add(&fields, field);
                }
                continue;
            }
            let field_name = format!("{relationship}ID");
            let field = match self.field_class(&field_name) {
                Some(factory) => Some(factory(&field_name)),
                None => scaffold_has_one(&HasOneArgs { class: &component, field_name: &field_name, title: None, relation_name: &relationship, owner: obj, ctx }),
            };
            let Some(field) = field else { continue };
            field.borrow_mut().set_title(label(&relationship));
            self.add(&fields, field);
        }
        // only add relational fields if an ID is present
        if obj.id() != 0 {
            let mut relations: Vec<(String, String, bool)> = vec![];
            if self.include_relations.has_many() {
                relations.extend(has_many(class).into_iter().map(|(n, c)| (n, c, false)));
            }
            if self.include_relations.many_many() {
                // manyManyComponent()['childClass']
                relations.extend(many_many(class).into_iter().map(|(n, c)| {
                    let child = DataObjectSchema::many_many_component(class, &n).map(|m| m.child_class).unwrap_or(c);
                    (n, child, true)
                }));
            }
            for (relationship, component, is_many_many) in relations {
                if self.skip_relation(&relationship) {
                    continue;
                }
                let field_label = label(&relationship);
                let component = component.split('.').next().unwrap_or(&component).to_string();
                let args = RelationArgs { class: &component, relation_name: &relationship, title: field_label.clone(), owner: obj, many_many: is_many_many, ctx };
                let scaffolded = match nearest(&RELATION, &component) {
                    Some(hook) => hook(&args),
                    // Member's own (the framework's model classes need no registration)
                    None if DataObjectSchema::ancestry(&component).iter().any(|c| c == crate::security::member::CLASS) => {
                        Some(super::form_scaffolder_relations::member_relation_field(&args))
                    }
                    None => Some(default_relation_field(&args)),
                };
                let Some((field, include_in_own_tab)) = scaffolded else { continue };
                if self.tabbed {
                    if include_in_own_tab {
                        let path = format!("Root.{relationship}");
                        let _ = fields.find_or_make_tab(&path, Some(&field_label.to_php_string()));
                        let _ = fields.add_field_to_tab(&path, field, None);
                    } else {
                        let _ = fields.add_field_to_tab("Root.Main", field, None);
                    }
                } else {
                    fields.push(field);
                }
            }
        }
        fields
    }
}
