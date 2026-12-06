//! `ss-rust scaffolder-cases <cases>` – DataObject::scaffoldFormFields() (FormScaffolder) for
//! tools/scaffolder-compare.sh: the fields in FieldList::recursiveWalk() order, one per line.

use std::rc::Rc;

use framework::forms::checkbox_set_field::CheckboxSetField;
use framework::forms::file_handle_field::StoreHolder;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::form_scaffolder::{FormScaffolder, IncludeRelations, ScaffoldContext};
use framework::forms::searchable_dropdown_field::SearchableDropdownField;
use framework::forms::searchable_multi_dropdown_field::SearchableMultiDropdownField;
use framework::orm::data_object::DataObject;
use framework::orm::DataStore;
use framework::forms::grid_field_form_field::GridFieldFormField;
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::control::RequestContext;
use framework::view::Engine;
use serde_json::Value as Json;

fn strings(v: &Json) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// DataObject::scaffoldFormFields($params)
fn scaffolder(params: &Json) -> FormScaffolder {
    let include_relations = match &params["includeRelations"] {
        Json::Bool(true) => IncludeRelations::All,
        Json::Object(o) => IncludeRelations::Some { has_many: o.contains_key("has_many"), many_many: o.contains_key("many_many") },
        _ => IncludeRelations::None,
    };
    FormScaffolder {
        tabbed: params["tabbed"].as_bool().unwrap_or(false),
        main_tab_only: params["mainTabOnly"].as_bool().unwrap_or(false),
        restrict_fields: strings(&params["restrictFields"]),
        ignore_fields: strings(&params["ignoreFields"]),
        field_classes: vec![],
        include_relations,
        restrict_relations: strings(&params["restrictRelations"]),
        ignore_relations: strings(&params["ignoreRelations"]),
    }
}

struct NoGlobals;

impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

/// the data store the dropdown and tree sources query
struct CliStore(DataStore);

impl StoreHolder for CliStore {
    fn store(&self) -> &DataStore {
        &self.0
    }
}

pub fn run(store: DataStore, e: &Engine, cases: &str) -> String {
    let env = Rc::new(CliStore(store));
    let ds = &env.0;
    // the current store (PHP's global connection): a GridField DataList counts through it
    let _current = ds.enter();
    // the HTMLEditorConfig attributes read the current render
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let _r = Renderer::new(e, &req, &globals);
    let mut out = String::new();
    for line in cases.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(3, '\t').collect();
        let (class, id, params) = (cols[0], cols[1].parse::<i64>().unwrap_or(0), cols[2]);
        out.push_str(&format!("=== {line}\n"));
        let params: Json = serde_json::from_str(params).unwrap_or(Json::Null);
        let obj = if id != 0 {
            match DataObject::get_by_id(ds, class, id) {
                Ok(Some(o)) => Some(o),
                // DefaultFormFactory::getForm() of a null record: "Missing required context Record"
                _ if params["__form"].as_bool() == Some(true) => None,
                _ => {
                    out.push_str("EXCEPTION no record\n");
                    continue;
                }
            }
        } else {
            Some(DataObject::create(ds, class))
        };
        let ctx = ScaffoldContext { ds, e, env: Some(env.clone() as Rc<dyn StoreHolder>), member: None };
        // `{"__form": true}`: DefaultFormFactory::getForm() with the record (the generic getCMSFields()), its fields
        let mut _form_keep = None;
        let fields = if params["__form"].as_bool() == Some(true) {
            use framework::forms::form_factory::{FormFactory, FormFactoryContext};
            // the session's SecurityToken (the harness session token of tools/scaffolder-php.php)
            let token = framework::forms::form::SecurityToken { name: "SecurityID".into(), value: "harnesstoken".into() };
            let factory = framework::forms::default_form_factory::DefaultFormFactory::new(&ctx, Some(token));
            match factory.get_form(None, framework::forms::form_factory::DEFAULT_NAME, &FormFactoryContext { record: obj.as_ref(), values: vec![] }) {
                Ok(form) => {
                    // `{"__readonly": true}`: Form::makeReadonly()
                    if params["__readonly"].as_bool() == Some(true) {
                        form.make_readonly();
                    }
                    let f = form.fields();
                    _form_keep = Some(form);
                    f
                }
                Err(e) => {
                    out.push_str(&format!("EXCEPTION {e}\n"));
                    continue;
                }
            }
        } else {
            let obj = obj.as_ref().expect("record");
            scaffolder(&params).for_object(obj).get_field_list(obj, &ctx)
        };
        fields.recursive_walk(&mut |f| {
            let f = f.borrow();
            let mut row = vec![PhpValue::str(f.class_name()), PhpValue::Str(f.get_name()), f.title()];
            if let Some(g) = f.as_any().downcast_ref::<GridFieldFormField>() {
                let mut components: Vec<PhpValue> = g.components.iter().map(|c| PhpValue::str(c.class())).collect();
                // GridField::setConfig() adds GridState_Component when the field is built
                let state = framework::forms::grid_field::grid_state_component::CLASS;
                if !g.components.iter().any(|c| c.class() == state) {
                    components.push(PhpValue::str(state));
                }
                let columns = PhpValue::Array(g.model.summary_fields.iter().map(|(k, v)| (Key::from_str(k), PhpValue::str(v))).collect());
                row.push(PhpValue::list(components));
                row.push(PhpValue::list(vec![PhpValue::str(&g.model.class), PhpValue::Int(g.list.count()), columns]));
            } else if !f.is_composite() {
                row.push(f.get_attributes());
                if let Some(s) = f.as_any().downcast_ref::<SearchableDropdownField>() {
                    row.push(PhpValue::list(vec![PhpValue::Bool(s.is_lazy_loaded), PhpValue::Int(s.lazy_load_limit), PhpValue::Str(s.label_field.clone())]));
                } else if let Some(m) = f.as_any().downcast_ref::<SearchableMultiDropdownField>() {
                    // SelectField::getSource(): the list's map of ID => label
                    let items = m.source_list.as_ref().map(|s| s.items(&m.label_field)).unwrap_or_default();
                    row.push(PhpValue::Array(items.into_iter().map(|(id, l)| (Key::Int(id), l)).collect()));
                } else if let Some(d) = f.as_any().downcast_ref::<DropdownField>() {
                    row.push(d.single_select_field.select_field.source.clone());
                } else if let Some(c) = f.as_any().downcast_ref::<CheckboxSetField>() {
                    row.push(c.multi_select_field.select_field.source.clone());
                }
            }
            out.push_str(&PhpValue::list(row).json_encode());
            out.push('\n');
        });
    }
    out
}
