//! `ss-rust forms-cases <cases.json>`: renders the form field / form cases of tools/forms-cases.json the same way
//! as tools/forms-php.php does with PHP (tools/forms-compare.sh diffs the two outputs).

use std::rc::Rc;

use framework::control::RequestContext;
use framework::forms::checkbox_field::CheckboxField;
use framework::forms::checkbox_set_field::CheckboxSetField;
use framework::forms::currency_field::CurrencyField;
use framework::forms::field_group::FieldGroup;
use framework::forms::listbox_field::ListboxField;
use framework::forms::multi_select_field::MultiSelectField;
use framework::forms::composite_field::{self, CompositeField};
use framework::forms::confirmed_password_field::ConfirmedPasswordField;
use framework::forms::dataless_field::DatalessField;
use framework::forms::date_field::DateField;
use framework::forms::datetime_field::DatetimeField;
use framework::forms::time_field::TimeField;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::email_field::EmailField;
use framework::forms::field_list::FieldList;
use framework::forms::form::{self, Form};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{self, FieldRc, FormFieldTrait};
use framework::forms::header_field::HeaderField;
use framework::forms::hidden_field::HiddenField;
use framework::forms::html_editor::html_editor_config::HTMLEditorConfig;
use framework::forms::html_editor::html_editor_field::HTMLEditorField;
use framework::forms::html_editor::text_area_config::TextAreaConfig;
use framework::forms::literal_field::LiteralField;
use framework::forms::label_field::LabelField;
use framework::forms::nullable_field::NullableField;
use framework::forms::grouped_dropdown_field::GroupedDropdownField;
use framework::forms::url_field::UrlField;
use framework::forms::toggle_composite_field::ToggleCompositeField;
use framework::forms::money_field::MoneyField;
use framework::forms::numeric_field::NumericField;
use framework::forms::tip::Tip;
use framework::forms::searchable_dropdown_field::SearchableDropdownField;
use framework::forms::searchable_dropdown_trait::SearchableDropdownSource;
use framework::forms::tippable_field_interface::TippableFieldInterface;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::password_field::PasswordField;
use framework::forms::schema::form_schema::FormSchema;
use framework::forms::single_select_field::SingleSelectField;
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::text_field::TextField;
use framework::forms::textarea_field::TextareaField;
use framework::forms::validation::required_fields_validator::RequiredFieldsValidator;
use framework::forms::validation::validator::Validator;
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::i18n::Translator;
use framework::view::Engine;
use serde_json::Value as Json;

struct NoGlobals;

impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

/// a built argument: a PHP value, a field or a FieldList
enum Arg {
    Php(PhpValue),
    Field(FieldRc),
    List(FieldList),
    Fields(Vec<FieldRc>),
    Config(Rc<dyn HTMLEditorConfig>),
    Tip(Tip),
    Source(Rc<dyn SearchableDropdownSource>),
}

thread_local! {
    /// the database of the cases (`DataList::create($class)` arguments)
    static STORE: std::cell::RefCell<Option<Rc<framework::orm::DataStore>>> = const { std::cell::RefCell::new(None) };
}

/// `DataList::create($class)` for a SearchableDropdownField: the records in the table's order (no default_sort)
struct TableSource {
    store: Rc<framework::orm::DataStore>,
    table: String,
}

impl TableSource {
    fn query(&self, ids: Option<&[i64]>, label_field: &str) -> Vec<(i64, PhpValue)> {
        let mut sql = format!("SELECT \"ID\", \"{label_field}\" FROM \"{}\"", self.table);
        let mut params = vec![];
        if let Some(ids) = ids {
            sql.push_str(&format!(" WHERE \"ID\" IN ({})", vec!["?"; ids.len()].join(", ")));
            params = ids.iter().map(|i| PhpValue::Int(*i)).collect();
        }
        // the order of the PHP DataList without a default_sort
        sql.push_str(" ORDER BY \"ID\"");
        self.store
            .prepared(&sql, &params)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                (get(0).to_int(), get(1))
            })
            .collect()
    }
}

impl SearchableDropdownSource for TableSource {
    fn items(&self, label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(None, label_field)
    }
    fn by_ids(&self, ids: &[i64], label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(Some(ids), label_field)
    }
}

impl Arg {
    fn php(&self) -> PhpValue {
        match self {
            Arg::Php(v) => v.clone(),
            _ => PhpValue::Null,
        }
    }
    fn str(&self) -> String {
        self.php().to_php_string()
    }
    fn opt(&self) -> Option<PhpValue> {
        Some(self.php()).filter(|v| !v.is_null())
    }
    fn int(&self) -> Option<i64> {
        match self.php() {
            PhpValue::Null => None,
            v => v.as_number().map(|n| n as i64),
        }
    }
    fn bool(&self) -> bool {
        self.php().truthy()
    }
    fn fields(&self) -> Vec<FieldRc> {
        match self {
            Arg::Field(f) => vec![f.clone()],
            Arg::List(l) => l.items(),
            Arg::Fields(f) => f.clone(),
            Arg::Php(_) | Arg::Config(_) | Arg::Tip(_) | Arg::Source(_) => vec![],
        }
    }
}

/// json_decode($json, true)
fn to_php(v: &Json) -> PhpValue {
    match v {
        Json::Null => PhpValue::Null,
        Json::Bool(b) => PhpValue::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => PhpValue::Int(i),
            None => PhpValue::Float(n.as_f64().unwrap_or(0.0)),
        },
        Json::String(s) => PhpValue::Str(s.clone()),
        Json::Array(a) => PhpValue::list(a.iter().map(to_php).collect()),
        Json::Object(o) => PhpValue::Array(o.iter().map(|(k, v)| (Key::from_str(k), to_php(v))).collect()),
    }
}

fn build(t: &Translator, v: &Json) -> Arg {
    // HTMLEditorConfig::get($identifier)
    if let Some(id) = v.get("_config").and_then(Json::as_str) {
        let config = framework::forms::html_editor::html_editor_config::get(Some(id));
        if let Some(rules) = v.get("rules") {
            framework::forms::html_editor::html_editor_config::set_element_rules_from_array(config.as_ref(), &to_php(rules)).expect("element rules");
        }
        return Arg::Config(config);
    }
    // DataList::create($class) of a table of the database
    if let Some(table) = v.get("_datalist").and_then(Json::as_str) {
        let store = STORE.with(|s| s.borrow().clone()).expect("database");
        return Arg::Source(Rc::new(TableSource { store, table: table.rsplit('\\').next().unwrap_or(table).to_string() }));
    }
    if let Some(class) = v.get("_class").and_then(Json::as_str) {
        // new Tip($message, $importance_level, $icon)
        if class == "Tip" {
            let a: Vec<Option<String>> = v.get("args").and_then(Json::as_array).map(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let at = |i: usize| a.get(i).cloned().flatten();
            return Arg::Tip(Tip::new(&at(0).unwrap_or_default(), at(1).as_deref(), at(2).as_deref()).expect("tip"));
        }
        if class == "HTMLEditor\\TextAreaConfig" {
            return Arg::Config(Rc::new(TextAreaConfig::default()));
        }
        let args: Vec<Arg> = v.get("args").and_then(Json::as_array).map(|a| a.iter().map(|x| build(t, x)).collect()).unwrap_or_default();
        let f = construct(t, class, &args);
        for call in v.get("calls").and_then(Json::as_array).into_iter().flatten() {
            let call = call.as_array().unwrap();
            let m = call[0].as_str().unwrap();
            let args: Vec<Arg> = call[1..].iter().map(|x| build(t, x)).collect();
            call_field(&f, m, &args);
        }
        return Arg::Field(f);
    }
    if let Some(list) = v.get("_list").and_then(Json::as_array) {
        return Arg::List(FieldList::new(list.iter().flat_map(|x| build(t, x).fields()).collect()));
    }
    if let Json::Array(a) = v {
        if a.iter().any(|x| x.get("_class").is_some()) {
            return Arg::Fields(a.iter().flat_map(|x| build(t, x).fields()).collect());
        }
    }
    Arg::Php(to_php(v))
}

fn arg(args: &[Arg], i: usize) -> &Arg {
    const NULL: &Arg = &Arg::Php(PhpValue::Null);
    args.get(i).unwrap_or(NULL)
}

/// `$class::create(...$args)`
fn construct(t: &Translator, class: &str, a: &[Arg]) -> FieldRc {
    let name = arg(a, 0).str();
    let title = arg(a, 1).opt();
    let value_or = |i: usize, default: PhpValue| if a.len() > i { arg(a, i).php() } else { default };
    match class {
        "TextField" => form_field::rc(TextField::new(&name, title, value_or(2, PhpValue::str("")), arg(a, 3).int())),
        "EmailField" => form_field::rc(EmailField::new(&name, title, value_or(2, PhpValue::str("")), arg(a, 3).int())),
        "NumericField" => form_field::rc(NumericField::new(&name, title, value_or(2, PhpValue::str("")), arg(a, 3).int())),
        "PasswordField" => form_field::rc(PasswordField::new(&name, title, value_or(2, PhpValue::str("")))),
        "DateField" => form_field::rc(DateField::new(&name, title, value_or(2, PhpValue::str("")))),
        "TimeField" => form_field::rc(TimeField::new(&name, title, value_or(2, PhpValue::str("")))),
        "DatetimeField" => form_field::rc(DatetimeField::new(&name, title, value_or(2, PhpValue::str("")))),
        "HiddenField" => form_field::rc(HiddenField::new(&name, title, arg(a, 2).php())),
        "CheckboxField" => form_field::rc(CheckboxField::new(&name, title, arg(a, 2).php())),
        "TextareaField" => form_field::rc(TextareaField::new(&name, title, arg(a, 2).php())),
        "DropdownField" => form_field::rc(DropdownField::new(&name, title, value_or(2, PhpValue::arr()), arg(a, 3).php())),
        "OptionsetField" => form_field::rc(OptionsetField::new(&name, title, value_or(2, PhpValue::arr()), arg(a, 3).php())),
        "HTMLEditor\\HTMLEditorField" => {
            let config = match a.get(3) {
                Some(Arg::Config(c)) => Some(c.clone()),
                _ => None,
            };
            form_field::rc(HTMLEditorField::new(&name, title, value_or(2, PhpValue::str("")), config))
        }
        "GroupedDropdownField" => form_field::rc(GroupedDropdownField::new(&name, title, value_or(2, PhpValue::arr()), arg(a, 3).php())),
        "NullableField" => form_field::rc(NullableField::new(arg(a, 0).fields()[0].clone(), arg(a, 1).opt(), t)),
        "SearchableDropdownField" => {
            let source = match a.get(2) {
                Some(Arg::Source(s)) => Some(s.clone()),
                _ => None,
            };
            let label = if a.len() > 4 { arg(a, 4).str() } else { "Title".into() };
            form_field::rc(SearchableDropdownField::new(t, &name, title, source, arg(a, 3).php(), &label))
        }
        "MoneyField" => form_field::rc(MoneyField::new(&name, title, value_or(2, PhpValue::str("")), t)),
        "LabelField" => form_field::rc(LabelField::new(&name, title)),
        "UrlField" => form_field::rc(UrlField::new(&name, title, value_or(2, PhpValue::str("")), arg(a, 3).int())),
        "ToggleCompositeField" => form_field::rc(ToggleCompositeField::new(&name, &arg(a, 1).str(), a.get(2).map(Arg::fields).unwrap_or_default())),
        "LiteralField" => form_field::rc(LiteralField::new(&name, &arg(a, 1).str())),
        "HeaderField" => form_field::rc(HeaderField::new(&name, title, arg(a, 2).int().unwrap_or(2))),
        "FormAction" => form_field::rc(FormAction::new(&name, &arg(a, 1).str())),
        "CompositeField" => form_field::rc(CompositeField::new(a.iter().flat_map(Arg::fields).collect())),
        "SudoModePasswordField" => form_field::rc(framework::forms::sudo_mode_password_field::SudoModePasswordField::new()),
        "ConfirmedPasswordField" => {
            let title = arg(a, 1).opt().map(|v| v.to_php_string());
            let title_confirm = arg(a, 5).opt().map(|v| v.to_php_string());
            form_field::rc(ConfirmedPasswordField::new(t, &name, title.as_deref(), value_or(2, PhpValue::str("")), arg(a, 4).bool(), title_confirm.as_deref()))
        }
        "CurrencyField" => form_field::rc(CurrencyField::new(&name, title, value_or(2, PhpValue::str("")), arg(a, 3).int())),
        "CheckboxSetField" => form_field::rc(CheckboxSetField::new(&name, title, value_or(2, PhpValue::arr()), arg(a, 3).php())),
        "ListboxField" => form_field::rc(ListboxField::new(&name, title, value_or(2, PhpValue::arr()), arg(a, 3).php(), arg(a, 4).php())),
        "FieldGroup" => {
            // $titleOrField: a non-object first argument is the title
            let (title, rest) = match a.first() {
                Some(Arg::Php(PhpValue::Str(s))) => (Some(s.clone()), &a[1..]),
                Some(Arg::Php(PhpValue::Null)) => (None, &a[1..]),
                _ => (None, a),
            };
            form_field::rc(FieldGroup::new(title.as_deref(), rest.iter().flat_map(Arg::fields).collect()))
        }
        "Tab" | "TabSet" => {
            // $titleOrField: a string is the title, otherwise the first child
            let (title, rest) = match a.get(1) {
                Some(Arg::Php(PhpValue::Str(s))) => (Some(s.clone()), &a[2..]),
                Some(Arg::Php(PhpValue::Null)) => (None, &a[2..]),
                _ => (None, if a.is_empty() { a } else { &a[1..] }),
            };
            let children: Vec<FieldRc> = rest.iter().flat_map(Arg::fields).collect();
            if class == "Tab" {
                form_field::rc(Tab::new(&name, title.as_deref(), children))
            } else {
                form_field::rc(TabSet::new(&name, title.as_deref(), children))
            }
        }
        _ => panic!("unknown class {class}"),
    }
}

fn text_field_mut(f: &mut dyn FormFieldTrait) -> Option<&mut TextField> {
    if f.downcast_ref::<TextField>().is_some() {
        return f.downcast_mut::<TextField>();
    }
    if f.downcast_ref::<EmailField>().is_some() {
        return f.downcast_mut::<EmailField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<PasswordField>().is_some() {
        return f.downcast_mut::<PasswordField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<NumericField>().is_some() {
        return f.downcast_mut::<NumericField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<CurrencyField>().is_some() {
        return f.downcast_mut::<CurrencyField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<TimeField>().is_some() {
        return f.downcast_mut::<TimeField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<DatetimeField>().is_some() {
        return f.downcast_mut::<DatetimeField>().map(|x| &mut x.text_field);
    }
    if f.downcast_ref::<UrlField>().is_some() {
        return f.downcast_mut::<UrlField>().map(|x| &mut x.text_field);
    }
    f.downcast_mut::<DateField>().map(|x| &mut x.text_field)
}

fn single_select_mut(f: &mut dyn FormFieldTrait) -> Option<&mut SingleSelectField> {
    if f.downcast_ref::<DropdownField>().is_some() {
        return f.downcast_mut::<DropdownField>().map(|x| &mut x.single_select_field);
    }
    if f.downcast_ref::<SearchableDropdownField>().is_some() {
        return f.downcast_mut::<SearchableDropdownField>().map(|x| &mut x.dropdown_field.single_select_field);
    }
    if f.downcast_ref::<GroupedDropdownField>().is_some() {
        return f.downcast_mut::<GroupedDropdownField>().map(|x| &mut x.dropdown_field.single_select_field);
    }
    f.downcast_mut::<OptionsetField>().map(|x| &mut x.single_select_field)
}

fn multi_select_mut(f: &mut dyn FormFieldTrait) -> Option<&mut MultiSelectField> {
    if f.downcast_ref::<CheckboxSetField>().is_some() {
        return f.downcast_mut::<CheckboxSetField>().map(|x| &mut x.multi_select_field);
    }
    f.downcast_mut::<ListboxField>().map(|x| &mut x.multi_select_field)
}

fn dataless_mut(f: &mut dyn FormFieldTrait) -> Option<&mut DatalessField> {
    if f.downcast_ref::<LiteralField>().is_some() {
        return f.downcast_mut::<LiteralField>().map(|x| &mut x.dataless_field);
    }
    f.downcast_mut::<HeaderField>().map(|x| &mut x.dataless_field)
}

/// `$field->$method(...$args)`
fn call_field(rc: &FieldRc, m: &str, a: &[Arg]) {
    match m {
        "push" => return composite_field::push(rc, arg(a, 0).fields()[0].clone()),
        "unshift" => return composite_field::unshift(rc, arg(a, 0).fields()[0].clone()),
        _ => {}
    }
    let mut guard = rc.borrow_mut();
    let f: &mut dyn FormFieldTrait = guard.as_dyn_mut();
    let s = |i: usize| arg(a, i).str();
    match m {
        "setValue" => f.set_value(arg(a, 0).php()),
        "setIsLazyLoaded" => f.downcast_mut::<SearchableDropdownField>().unwrap().set_is_lazy_loaded(arg(a, 0).bool()),
        "setIsClearable" => f.downcast_mut::<SearchableDropdownField>().unwrap().is_clearable = arg(a, 0).bool(),
        "setIsSearchable" => f.downcast_mut::<SearchableDropdownField>().unwrap().is_searchable = arg(a, 0).bool(),
        "setUseDynamicPlaceholder" => f.downcast_mut::<SearchableDropdownField>().unwrap().use_dynamic_placeholder = arg(a, 0).bool(),
        "setPlaceholder" => f.downcast_mut::<SearchableDropdownField>().unwrap().set_placeholder(&s(0)),
        "setTip" => text_field_mut(f).unwrap().set_tip(match arg(a, 0) {
            Arg::Tip(t) => Some(t.clone()),
            _ => None,
        }),
        "setTitleTip" => f.base_mut().title_tip = match arg(a, 0) {
            Arg::Tip(t) => Some(t.clone()),
            _ => None,
        },
        "setSubmittedValue" => f.set_submitted_value(arg(a, 0).php()),
        "setTitle" => f.set_title(arg(a, 0).php()),
        "setName" => f.set_name(&s(0)),
        "setDescription" => f.base_mut().description = Some(s(0)),
        "setRightTitle" => match f.downcast_mut::<ConfirmedPasswordField>() {
            Some(c) => c.set_right_title(Some(&s(0))),
            None => f.base_mut().right_title = Some(s(0)),
        },
        "setLeftTitle" => f.base_mut().left_title = Some(s(0)),
        "setInitiallyCollapsed" => sudo_mut(f).initially_collapsed = arg(a, 0).bool(),
        "setForGridField" => sudo_mut(f).for_grid_field = arg(a, 0).bool(),
        "setSectionTitle" => sudo_mut(f).section_title = s(0),
        "addExtraClass" => f.base_mut().add_extra_class(&s(0)),
        "removeExtraClass" => f.base_mut().remove_extra_class(&s(0)),
        "setAttribute" => f.base_mut().set_attribute(&s(0), arg(a, 1).php()),
        "setReadonly" => f.set_readonly(arg(a, 0).bool()),
        "setDisabled" => f.set_disabled(arg(a, 0).bool()),
        "setAutofocus" => f.base_mut().autofocus = arg(a, 0).bool(),
        "setCustomValidationMessage" => f.base_mut().custom_validation_message = s(0),
        "setInputType" => f.base_mut().input_type = s(0),
        "setTemplate" => f.base_mut().template = Some(s(0)),
        "setFieldHolderTemplate" => f.base_mut().field_holder_template = Some(s(0)),
        "setSmallFieldHolderTemplate" => f.base_mut().small_field_holder_template = Some(s(0)),
        "setSchemaData" => f.set_schema_data(&arg(a, 0).php()),
        "setSchemaState" => f.set_schema_state(&arg(a, 0).php()),
        "setMessage" => {
            let ty = if a.len() > 1 { s(1) } else { "error".into() };
            let cast = if a.len() > 2 { s(2) } else { "text".into() };
            f.set_message(&s(0), &ty, &cast)
        }
        "setMaxLength" => {
            let ml = arg(a, 0).int();
            if let Some(t) = f.downcast_mut::<TextareaField>() {
                t.max_length = ml;
            } else if let Some(t) = f.downcast_mut::<HTMLEditorField>() {
                t.textarea_field.max_length = ml;
            } else if let Some(c) = f.downcast_mut::<ConfirmedPasswordField>() {
                c.max_length = ml.unwrap_or(0);
            } else if let Some(t) = text_field_mut(f) {
                t.max_length = ml;
            }
        }
        "setRows" => {
            let rows = arg(a, 0).int().unwrap_or(0);
            match f.downcast_mut::<HTMLEditorField>() {
                Some(h) => h.textarea_field.rows = rows,
                None => f.downcast_mut::<TextareaField>().unwrap().rows = rows,
            }
        }
        "setColumns" | "setCols" => f.downcast_mut::<TextareaField>().unwrap().cols = arg(a, 0).int().unwrap_or(0),
        "setEmptyString" => single_select_mut(f).unwrap().set_empty_string(&s(0)),
        "setHasEmptyDefault" => single_select_mut(f).unwrap().has_empty_default = arg(a, 0).bool(),
        "setSource" => match single_select_mut(f) {
            Some(x) => x.select_field.set_source(arg(a, 0).php()),
            None => multi_select_mut(f).unwrap().select_field.set_source(arg(a, 0).php()),
        },
        "setDisabledItems" => {
            if let Some(l) = f.downcast_mut::<ListboxField>() {
                l.set_disabled_items(arg(a, 0).php());
            } else if let Some(x) = single_select_mut(f) {
                x.select_field.set_disabled_items(arg(a, 0).php());
            } else {
                multi_select_mut(f).unwrap().select_field.set_disabled_items(arg(a, 0).php());
            }
        }
        "setDefaultItems" => multi_select_mut(f).unwrap().set_default_items(arg(a, 0).php()),
        "setSize" => f.downcast_mut::<ListboxField>().unwrap().size = arg(a, 0).php(),
        "setCanBeEmpty" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().set_can_be_empty(arg(a, 0).bool()),
        "setMinLength" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().min_length = arg(a, 0).int().unwrap_or(0),
        "setRequireStrongPassword" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().require_strong_password = arg(a, 0).bool(),
        "setRequireExistingPassword" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().set_require_existing_password(arg(a, 0).bool()),
        "setShowOnClickTitle" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().show_on_click_title = s(0),
        "setChildrenTitles" => f.downcast_mut::<ConfirmedPasswordField>().unwrap().set_children_titles(&arg(a, 0).php()),
        "setZebra" => f.downcast_mut::<FieldGroup>().unwrap().set_zebra(&s(0)),
        "setAllowedCurrencies" => f.downcast_mut::<MoneyField>().unwrap().set_allowed_currencies(arg(a, 0).php()),
        "setScale" => f.downcast_mut::<NumericField>().unwrap().scale = arg(a, 0).int(),
        "setHTML5" => {
            let v = arg(a, 0).bool();
            if let Some(n) = f.downcast_mut::<NumericField>() {
                n.html5 = v;
            } else if let Some(d) = f.downcast_mut::<DateField>() {
                d.html5 = v;
            } else if let Some(d) = f.downcast_mut::<TimeField>() {
                d.html5 = v;
            } else if let Some(d) = f.downcast_mut::<DatetimeField>() {
                d.html5 = v;
            }
        }
        "setLocale" => {
            if let Some(m) = f.downcast_mut::<MoneyField>() {
                m.set_locale(&s(0));
            } else if let Some(n) = f.downcast_mut::<NumericField>() {
                n.locale = Some(s(0));
            } else if let Some(d) = f.downcast_mut::<DateField>() {
                d.locale = Some(s(0));
            } else if let Some(d) = f.downcast_mut::<TimeField>() {
                d.locale = Some(s(0));
            } else if let Some(d) = f.downcast_mut::<DatetimeField>() {
                d.locale = Some(s(0));
            }
        }
        "setDateFormat" => f.downcast_mut::<DateField>().unwrap().date_format = Some(s(0)),
        "setDateLength" => match f.downcast_mut::<DatetimeField>() {
            Some(d) => d.date_length = arg(a, 0).int(),
            None => f.downcast_mut::<DateField>().unwrap().date_length = arg(a, 0).int().map(|n| n as usize),
        },
        "setTimeLength" => match f.downcast_mut::<DatetimeField>() {
            Some(d) => d.time_length = arg(a, 0).int(),
            None => f.downcast_mut::<TimeField>().unwrap().time_length = arg(a, 0).int(),
        },
        "setTimeFormat" => f.downcast_mut::<TimeField>().unwrap().time_format = Some(s(0)),
        "setDatetimeFormat" => f.downcast_mut::<DatetimeField>().unwrap().datetime_format = Some(s(0)),
        "setMinDatetime" => f.downcast_mut::<DatetimeField>().unwrap().set_min_datetime(arg(a, 0).php()),
        "setMaxDatetime" => f.downcast_mut::<DatetimeField>().unwrap().set_max_datetime(arg(a, 0).php()),
        "setMinDate" => f.downcast_mut::<DateField>().unwrap().set_min_date(&s(0)),
        "setMaxDate" => f.downcast_mut::<DateField>().unwrap().set_max_date(&s(0)),
        "setHeadingLevel" => match f.downcast_mut::<ToggleCompositeField>() {
            Some(t) => t.set_heading_level(arg(a, 0).int().unwrap_or(3)),
            None => f.downcast_mut::<HeaderField>().unwrap().heading_level = arg(a, 0).int().unwrap_or(2),
        },
        "setContent" => f.downcast_mut::<LiteralField>().unwrap().content = s(0),
        "setAllowHTML" => dataless_mut(f).unwrap().allow_html = arg(a, 0).bool(),
        "setAllowValuePostback" => f.downcast_mut::<PasswordField>().unwrap().allow_value_postback = arg(a, 0).bool(),
        "setUseButtonTag" => f.downcast_mut::<FormAction>().unwrap().use_button_tag = arg(a, 0).bool(),
        "setButtonContent" => f.downcast_mut::<FormAction>().unwrap().button_content = Some(s(0)),
        "setIcon" => f.downcast_mut::<FormAction>().unwrap().icon = Some(s(0)),
        "setValidationExempt" => f.downcast_mut::<FormAction>().unwrap().validation_exempt = a.is_empty() || arg(a, 0).bool(),
        "setStartClosed" => f.downcast_mut::<ToggleCompositeField>().unwrap().set_start_closed(arg(a, 0).bool()),
        "setAllowedProtocols" => f.downcast_mut::<UrlField>().unwrap().set_allowed_protocols(arg(a, 0).php().values().iter().map(PhpValue::to_php_string).collect()),
        "setAllowRelativeProtocol" => f.downcast_mut::<UrlField>().unwrap().set_allow_relative_protocol(Some(arg(a, 0).bool())),
        "setColumnCount" => f.as_composite_mut().unwrap().column_count = arg(a, 0).int(),
        "setTag" => f.as_composite_mut().unwrap().tag = s(0),
        "setLegend" => f.as_composite_mut().unwrap().legend = Some(s(0)),
        _ => panic!("unknown field method {m}"),
    }
}

fn call_form(form: &Rc<Form>, m: &str, a: &[Arg]) {
    let s = |i: usize| arg(a, i).str();
    match m {
        "setLegend" => form.set_legend(&s(0)),
        "setTemplate" => form.set_template(&s(0)),
        "addExtraClass" => form.add_extra_class(&s(0)),
        "removeExtraClass" => form.remove_extra_class(&s(0)),
        "setFormMethod" => form.set_form_method(&s(0), None),
        "setEncType" => form.set_enc_type(&s(0)),
        "setHTMLID" => form.set_html_id(&s(0)),
        "setAttribute" => form.set_attribute(&s(0), arg(a, 1).php()),
        "setTarget" => form.set_target(&s(0)),
        "setName" => form.set_name(&s(0)),
        "setNotifyUnsavedChanges" => form.set_notify_unsaved_changes(arg(a, 0).bool()),
        "setMessage" | "sessionMessage" => {
            let ty = if a.len() > 1 { s(1) } else { "error".into() };
            let cast = if a.len() > 2 { s(2) } else { "text".into() };
            form.set_message(&s(0), &ty, &cast)
        }
        "setFieldMessage" => {
            let ty = if a.len() > 2 { s(2) } else { "error".into() };
            let cast = if a.len() > 3 { s(3) } else { "text".into() };
            form.set_field_message(&s(0), &s(1), &ty, &cast)
        }
        "disableDefaultAction" => form.disable_default_action(),
        "makeReadonly" => form.make_readonly(),
        _ => panic!("unknown form method {m}"),
    }
}

fn out_field(f: &FieldRc, what: &str, r: &Renderer) -> String {
    let b = f.borrow();
    match what {
        "FieldHolder" => b.field_holder(r, Default::default()),
        "Field" => b.field(r, Default::default()),
        "SmallFieldHolder" => b.small_field_holder(r, Default::default()),
        "Schema" => b.as_dyn().get_schema_data().json_encode(),
        "State" => b.as_dyn().get_schema_state().json_encode(),
        "Validate" => b.validate(&r.engine.i18n).get_messages().json_encode(),
        "Value" => PhpValue::list(vec![b.get_value(), b.data_value()]).json_encode(),
        "Requirements" => PhpValue::list(r.requirements.borrow().get_javascript().keys().map(|k| PhpValue::Str(framework::view::requirements_backend::key_str(k))).collect()).json_encode(),
        "SaveInto" => {
            use framework::forms::html_editor::html_editor_field::HTMLEditorField;
            use framework::forms::html_editor::html_editor_field_readonly::HTMLEditorFieldReadonly;
            // a page (SiteTree): Content is HTMLText, Title Varchar, other names are no field of it
            let name = b.get_name();
            let record_field = match name.as_str() {
                "Content" => Some("HTMLText"),
                "Title" => Some("Varchar"),
                _ => None,
            };
            let saved = if let Some(h) = b.as_dyn().downcast_ref::<HTMLEditorField>() {
                match h.save_into(record_field) {
                    Ok(v) => PhpValue::Str(v),
                    Err(e) => PhpValue::Str(format!("EXCEPTION {e}")),
                }
            } else if let Some(h) = b.as_dyn().downcast_ref::<HTMLEditorFieldReadonly>() {
                h.save_into()
            } else {
                return "?".into();
            };
            PhpValue::list(vec![PhpValue::Bool(b.as_dyn().can_submit_value()), saved]).json_encode()
        }
        "EditorJS" => {
            use framework::forms::html_editor::html_editor_field::HTMLEditorField;
            use htmleditor_tinymce::tiny_mce_combined_generator::TinyMCECombinedGenerator;
            use htmleditor_tinymce::tiny_mce_config::TinyMCEConfig;
            use sha1::{Digest, Sha1};
            let Some(field) = b.as_dyn().downcast_ref::<HTMLEditorField>() else { return "?".into() };
            let config = field.get_editor_config();
            let Some(config) = TinyMCEConfig::downcast(&config) else { return "?".into() };
            let g = TinyMCECombinedGenerator::new(&r.engine.base_path);
            let content = g.generate_content(config, r.engine, r.req);
            let hash: String = Sha1::digest(content.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            format!("{} {hash}", g.generate_filename(config))
        }
        w if w.starts_with("RO") || w.starts_with("Dis") || w.starts_with("Print") => {
            use framework::forms::form_transformation::FormTransformation;
            let (t, rest) = if let Some(rest) = w.strip_prefix("Print") {
                drop(b);
                (framework::forms::printable_transformation::PrintableTransformation.transform(f), rest)
            } else if let Some(rest) = w.strip_prefix("RO") {
                (b.perform_readonly_transformation(), rest)
            } else {
                (b.perform_disabled_transformation(), &w[3..])
            };
            if rest == "Class" {
                return t.borrow().class_name().to_string();
            }
            return out_field(&t, rest, r);
        }
        _ => "?".into(),
    }
}

fn run_case(case: &Json, r: &Renderer, out: &mut String) {
    let t = &r.engine.i18n;
    let outs: Vec<&str> = case["out"].as_array().map(|a| a.iter().filter_map(Json::as_str).collect()).unwrap_or_default();
    if let Some(spec) = case.get("field") {
        let f = build(t, spec).fields()[0].clone();
        for o in outs {
            out.push_str(&format!("--- {o}\n{}\n", out_field(&f, o, r)));
        }
        return;
    }
    let s = &case["form"];
    let list = |k: &str| FieldList::new(s.get(k).and_then(Json::as_array).into_iter().flatten().flat_map(|x| build(t, x).fields()).collect());
    let validator: Option<Box<dyn Validator>> = s.get("required").and_then(Json::as_array).map(|req| {
        let names: Vec<&str> = req.iter().filter_map(Json::as_str).collect();
        Box::new(RequiredFieldsValidator::new(&names)) as Box<dyn Validator>
    });
    let name = s.get("name").and_then(Json::as_str).unwrap_or(form::DEFAULT_NAME);
    let form = Form::new(&[], name, Some(list("fields")), Some(list("actions")), validator, None);
    form.set_form_action(s.get("action").and_then(Json::as_str).unwrap_or("/test/Form"));
    for call in s.get("calls").and_then(Json::as_array).into_iter().flatten() {
        let call = call.as_array().unwrap();
        let args: Vec<Arg> = call[1..].iter().map(|x| build(t, x)).collect();
        call_form(&form, call[0].as_str().unwrap(), &args);
    }
    if let Some(load) = s.get("load") {
        form.load_data_from(&to_php(load), form::MERGE_DEFAULT, &[]);
    }
    if let Some(submit) = s.get("submit") {
        form.load_data_from(&to_php(submit), form::MERGE_CLEAR_MISSING, &[]);
        let result = form.validate(&r.engine.i18n);
        let res = PhpValue::list(vec![PhpValue::Bool(result.is_valid()), result.get_messages()]);
        out.push_str(&format!("--- Result\n{}\n", res.json_encode()));
        out.push_str(&format!("--- Data\n{}\n", form.get_data().json_encode()));
    }
    for o in outs {
        let res = match o {
            "Form" => form.for_template(r),
            "Schema" => match FormSchema::get_schema(&form) {
                Ok(s) => s.json_encode(),
                Err(e) => format!("EXCEPTION LogicException: {e}"),
            },
            "State" => FormSchema::get_state(&form).json_encode(),
            _ => "?".into(),
        };
        out.push_str(&format!("--- {o}\n{res}\n"));
    }
}

/// entry point: prints the output of all cases
pub fn run(engine: &Engine, cases_json: &str, db: &framework::orm::DbConfig, base: &std::path::Path) -> String {
    if let Ok(conn) = framework::orm::pool(db, 2).get_conn() {
        STORE.with(|s| *s.borrow_mut() = Some(Rc::new(framework::orm::DataStore::new(conn, base.to_path_buf()))));
    }
    let cases: Json = serde_json::from_str(cases_json).expect("cases json");
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(engine, &req, &globals);
    let mut out = String::new();
    for case in cases.as_array().unwrap() {
        out.push_str(&format!("=== {}\n", case["name"].as_str().unwrap_or("")));
        run_case(case, &r, &mut out);
    }
    out
}

fn sudo_mut(f: &mut dyn FormFieldTrait) -> &mut framework::forms::sudo_mode_password_field::SudoModePasswordField {
    f.downcast_mut::<framework::forms::sudo_mode_password_field::SudoModePasswordField>().expect("SudoModePasswordField")
}
