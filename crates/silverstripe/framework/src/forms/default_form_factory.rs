//! `SilverStripe\Forms\DefaultFormFactory` – the form of a record: its getCMSFields(), getCMSActions() and
//! getCMSCompositeValidator(), loaded with the record's values.
//!
//! With it the generic `DataObject::getCMSFields()` / `getCMSActions()` / `getCMSCompositeValidator()`: the
//! FormScaffolder with `scaffold_cms_fields_settings` and the registered `updateCMSFields` (and other)
//! extension hooks; a class with its own getCMSFields() registers it with [`register_cms_fields`].

use std::rc::Rc;
use std::sync::RwLock;

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, Key as CKey};

use crate::core::config::config::Config;
use crate::forms::field_list::FieldList;
use crate::forms::form::{Form, SecurityToken, FORM, MERGE_AS_INTERNAL_VALUE};
use crate::forms::form_factory::{FormFactory, FormFactoryContext};
use crate::forms::form_scaffolder::{FormScaffolder, IncludeRelations, ScaffoldContext};
use crate::forms::validation::composite_validator::CompositeValidator;
use crate::forms::validation::validator::Validator;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;


/// `DefaultFormFactory::class`.
pub const DEFAULT_FORM_FACTORY: &str = "SilverStripe\\Forms\\DefaultFormFactory";

/// A class's own getCMSFields() (replaces the scaffolded fields of it and its subclasses)
pub type CmsFieldsFn = fn(&DataObject, &ScaffoldContext) -> FieldList;
/// updateCMSFields() / updateCMSActions() of an extension
pub type UpdateFieldsFn = fn(&DataObject, &FieldList, &ScaffoldContext);
/// updateCMSCompositeValidator() of an extension
pub type UpdateValidatorFn = fn(&DataObject, &mut CompositeValidator);
/// DefaultFormFactory extension hooks updateForm()
pub type UpdateFormFn = fn(&Rc<Form>, Option<&str>, &str, &FormFactoryContext);

static CMS_FIELDS: RwLock<Vec<(&'static str, CmsFieldsFn)>> = RwLock::new(Vec::new());
static UPDATE_CMS_FIELDS: RwLock<Vec<(&'static str, UpdateFieldsFn)>> = RwLock::new(Vec::new());
static UPDATE_CMS_ACTIONS: RwLock<Vec<(&'static str, UpdateFieldsFn)>> = RwLock::new(Vec::new());
static UPDATE_VALIDATOR: RwLock<Vec<(&'static str, UpdateValidatorFn)>> = RwLock::new(Vec::new());
static UPDATE_FORM: RwLock<Vec<UpdateFormFn>> = RwLock::new(Vec::new());
static BEFORE_UPDATE_CMS_FIELDS: RwLock<Vec<(&'static str, UpdateFieldsFn)>> = RwLock::new(Vec::new());
static AFTER_UPDATE_CMS_FIELDS: RwLock<Vec<(&'static str, UpdateFieldsFn)>> = RwLock::new(Vec::new());
static UPDATE_FRONT_END_FIELDS: RwLock<Vec<(&'static str, UpdateFieldsFn)>> = RwLock::new(Vec::new());

/// `{class}::getCMSFields()` overriding DataObject's
pub fn register_cms_fields(class: &'static str, f: CmsFieldsFn) {
    CMS_FIELDS.write().unwrap().push((class, f));
}

/// an extension's updateCMSFields() on `class` and its subclasses
pub fn register_update_cms_fields(class: &'static str, f: UpdateFieldsFn) {
    UPDATE_CMS_FIELDS.write().unwrap().push((class, f));
}

/// an extension's updateCMSActions() on `class` and its subclasses
pub fn register_update_cms_actions(class: &'static str, f: UpdateFieldsFn) {
    UPDATE_CMS_ACTIONS.write().unwrap().push((class, f));
}

/// an extension's updateCMSCompositeValidator() on `class` and its subclasses
pub fn register_update_cms_composite_validator(class: &'static str, f: UpdateValidatorFn) {
    UPDATE_VALIDATOR.write().unwrap().push((class, f));
}

/// DataObject::beforeUpdateCMSFields($callback) of `class`'s own getCMSFields(): runs before the
/// extensions' updateCMSFields() for `class` and its subclasses
pub fn register_before_update_cms_fields(class: &'static str, f: UpdateFieldsFn) {
    BEFORE_UPDATE_CMS_FIELDS.write().unwrap().push((class, f));
}

/// DataObject::afterUpdateCMSFields($callback) of `class`'s own getCMSFields(): runs after the
/// extensions' updateCMSFields() for `class` and its subclasses
pub fn register_after_update_cms_fields(class: &'static str, f: UpdateFieldsFn) {
    AFTER_UPDATE_CMS_FIELDS.write().unwrap().push((class, f));
}

/// an extension's updateFrontEndFields() on `class` and its subclasses
pub fn register_update_front_end_fields(class: &'static str, f: UpdateFieldsFn) {
    UPDATE_FRONT_END_FIELDS.write().unwrap().push((class, f));
}

/// a DefaultFormFactory extension's updateForm()
pub fn register_update_form(f: UpdateFormFn) {
    UPDATE_FORM.write().unwrap().push(f);
}

fn applies(class: &str, to: &str) -> bool {
    to == "SilverStripe\\ORM\\DataObject" || DataObjectSchema::ancestry(class).iter().any(|a| a == to)
}

/// `scaffold_cms_fields_settings` of the class as a FormScaffolder (DataObject: includeRelations, tabbed)
pub fn scaffold_cms_fields_settings(class: &str) -> FormScaffolder {
    let mut fs = FormScaffolder { tabbed: true, include_relations: IncludeRelations::All, ..Default::default() };
    let Some(ConfigValue::Array(a)) = Config::for_class(class).get("scaffold_cms_fields_settings", Exclude::NONE) else { return fs };
    let get = |k: &str| a.get(&CKey::Str(k.into()));
    let strings = |k: &str| match get(k) {
        Some(ConfigValue::Array(l)) => l.iter().map(|(_, v)| v.to_php_string()).collect(),
        _ => vec![],
    };
    let truthy = |v: Option<&ConfigValue>| v.is_some_and(|v| !v.is_empty());
    fs.tabbed = truthy(get("tabbed"));
    fs.main_tab_only = truthy(get("mainTabOnly"));
    fs.include_relations = match get("includeRelations") {
        Some(ConfigValue::Array(r)) => IncludeRelations::Some {
            has_many: r.get(&CKey::Str("has_many".into())).is_some(),
            many_many: r.get(&CKey::Str("many_many".into())).is_some(),
        },
        v if truthy(v) => IncludeRelations::All,
        _ => IncludeRelations::None,
    };
    fs.restrict_relations = strings("restrictRelations");
    fs.ignore_relations = strings("ignoreRelations");
    fs.restrict_fields = strings("restrictFields");
    fs.ignore_fields = strings("ignoreFields");
    fs
}

/// DataObject::getCMSFields(): the class's own getCMSFields(), else the scaffolded fields (no relation
/// editing before the record is first saved); then the extensions' updateCMSFields()
pub fn get_cms_fields(obj: &DataObject, ctx: &ScaffoldContext) -> FieldList {
    let own = {
        let l = CMS_FIELDS.read().unwrap();
        DataObjectSchema::ancestry(obj.class()).iter().rev().find_map(|c| l.iter().find(|(k, _)| k == c).map(|(_, f)| *f))
    };
    if let Some(f) = own {
        return f(obj, ctx);
    }
    let mut fs = scaffold_cms_fields_settings(obj.class());
    if !obj.is_in_db() {
        fs.include_relations = IncludeRelations::None;
    }
    let fields = fs.for_object(obj).get_field_list(obj, ctx);
    extend_update_cms_fields(obj, &fields, ctx);
    fields
}

/// `$this->extend('updateCMSFields', $fields)`: the registered extensions' updateCMSFields() (a class's own
/// getCMSFields() calls it itself)
pub fn extend_update_cms_fields(obj: &DataObject, fields: &FieldList, ctx: &ScaffoldContext) {
    // Extensible::extend(): the before callbacks, the extensions, then the after callbacks. A class's
    // getCMSFields() registers its callbacks before calling parent::getCMSFields(), and extend() runs
    // them in reverse order of registration: the base class's first.
    let ancestry = DataObjectSchema::ancestry(obj.class());
    let callbacks = |l: &RwLock<Vec<(&'static str, UpdateFieldsFn)>>| {
        let l = l.read().unwrap();
        ancestry.iter().flat_map(|a| l.iter().filter(|(c, _)| c == a).rev().map(|(_, f)| *f).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    for f in callbacks(&BEFORE_UPDATE_CMS_FIELDS) {
        f(obj, fields, ctx);
    }
    let hooks = UPDATE_CMS_FIELDS.read().unwrap().clone();
    for (c, f) in hooks {
        if applies(obj.class(), c) {
            f(obj, fields, ctx);
        }
    }
    for f in callbacks(&AFTER_UPDATE_CMS_FIELDS) {
        f(obj, fields, ctx);
    }
}

/// DataObject::scaffoldFormFields($params): `params` holds the FormScaffolder settings (PHP's defaults
/// are FormScaffolder::default(): not tabbed, no relations); updateFormScaffolder() hooks apply
pub fn scaffold_form_fields(obj: &DataObject, params: FormScaffolder, ctx: &ScaffoldContext) -> FieldList {
    params.for_object(obj).get_field_list(obj, ctx)
}

/// DataObject::getFrontEndFields($params): scaffoldFormFields($params), then the extensions'
/// updateFrontEndFields()
pub fn get_front_end_fields(obj: &DataObject, params: Option<FormScaffolder>, ctx: &ScaffoldContext) -> FieldList {
    let fields = scaffold_form_fields(obj, params.unwrap_or_default(), ctx);
    let hooks = UPDATE_FRONT_END_FIELDS.read().unwrap().clone();
    for (c, f) in hooks {
        if applies(obj.class(), c) {
            f(obj, &fields, ctx);
        }
    }
    fields
}

/// DataObject::getCMSActions(): an empty FieldList and updateCMSActions()
pub fn get_cms_actions(obj: &DataObject, ctx: &ScaffoldContext) -> FieldList {
    let actions = FieldList::new(vec![]);
    let hooks = UPDATE_CMS_ACTIONS.read().unwrap().clone();
    for (c, f) in hooks {
        if applies(obj.class(), c) {
            f(obj, &actions, ctx);
        }
    }
    actions
}

/// DataObject::getCMSCompositeValidator(): an empty CompositeValidator and updateCMSCompositeValidator()
pub fn get_cms_composite_validator(obj: &DataObject) -> CompositeValidator {
    let mut v = CompositeValidator::new(vec![]);
    let hooks = UPDATE_VALIDATOR.read().unwrap().clone();
    for (c, f) in hooks {
        if applies(obj.class(), c) {
            f(obj, &mut v);
        }
    }
    v
}

/// `SilverStripe\Forms\DefaultFormFactory`: builds a record's edit form from its CMS fields, actions and validator.
pub struct DefaultFormFactory<'a> {
    /// What the scaffolder needs of the request (data store, template engine, member).
    pub ctx: &'a ScaffoldContext<'a>,
    /// the form's SecurityToken (None = disabled)
    pub security_token: Option<SecurityToken>,
}

impl<'a> DefaultFormFactory<'a> {
    /// A factory for the given scaffold context and form SecurityToken.
    pub fn new(ctx: &'a ScaffoldContext<'a>, security_token: Option<SecurityToken>) -> Self {
        DefaultFormFactory { ctx, security_token }
    }

    /// getFormFields()
    pub fn get_form_fields(&self, record: &DataObject) -> FieldList {
        get_cms_fields(record, self.ctx)
    }

    /// getFormActions()
    pub fn get_form_actions(&self, record: &DataObject) -> FieldList {
        get_cms_actions(record, self.ctx)
    }

    /// getFormValidator(): the record's composite validator
    pub fn get_form_validator(&self, record: &DataObject) -> Option<Box<dyn Validator>> {
        Some(Box::new(get_cms_composite_validator(record)))
    }
}

impl FormFactory for DefaultFormFactory<'_> {
    fn get_form(&self, controller_link: Option<&str>, name: &str, context: &FormFactoryContext) -> Result<Rc<Form>, OrmError> {
        self.check_context(context)?;
        let record = context.record.ok_or_else(|| OrmError::invalid_argument("Missing required context Record"))?;
        let fields = self.get_form_fields(record);
        let actions = self.get_form_actions(record);
        let validator = self.get_form_validator(record);
        let form = Form::new(&[FORM], name, Some(fields), Some(actions), validator, self.security_token.clone());
        if let Some(link) = controller_link {
            form.set_controller_link(Some(link));
        }
        for f in UPDATE_FORM.read().unwrap().iter() {
            f(&form, controller_link, name, context);
        }
        // Populate form from record
        form.load_data_from_object(Some(self.ctx.ds), record, MERGE_AS_INTERNAL_VALUE, &[]);
        Ok(form)
    }

    fn get_required_context(&self) -> Vec<&'static str> {
        vec!["Record"]
    }
}
