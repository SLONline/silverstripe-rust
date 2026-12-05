//! `ss-rust dcf-cases` – the cases of tools/dcf-php.php for admin's DependentCompositeField (compared by
//! tools/dcf-compare.sh). PHP exceptions are printed as `EXCEPTION <class>: <message>`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use admin::forms::dependent_composite_field::{Dependency, DependencyCallback, DependentCompositeField, SessionRequest};
use framework::control::request::HttpRequest;
use framework::control::session::Session;
use framework::control::{RequestContext, Response};
use framework::forms::composite_field::CompositeField;
use framework::forms::confirmed_password_field::ConfirmedPasswordField;
use framework::forms::dropdown_field::DropdownField;
use framework::forms::field_list::FieldList;
use framework::forms::form::{self, Form};
use framework::forms::form_field::{self, FieldRc};
use framework::forms::schema::form_schema::FormSchema;
use framework::forms::text_field::TextField;
use framework::php_serialize::PhpValue;
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::Engine;

const UPDATE_URL: &str = "admin/test/EditForm/field/Dep/getUpdatedChildrenSchema";

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _: &str, _: &[Value], _: &Renderer) -> Option<Value> {
        None
    }
}

fn sources(country: &str) -> PhpValue {
    match country {
        "de" => PhpValue::assoc(vec![("be", PhpValue::str("Berlin")), ("mu", PhpValue::str("Munich"))]),
        "fr" => PhpValue::assoc(vec![("paris", PhpValue::str("Paris")), ("lyon", PhpValue::str("Lyon"))]),
        _ => PhpValue::arr(),
    }
}

fn s(v: &str) -> Option<PhpValue> {
    Some(PhpValue::str(v))
}

fn text(name: &str, title: Option<PhpValue>, value: &str) -> FieldRc {
    form_field::rc(TextField::new(name, title, PhpValue::str(value), None))
}

fn children() -> Vec<FieldRc> {
    vec![
        text("Country", s("Country"), "de"),
        form_field::rc(DropdownField::new("City", s("City"), sources("de"), PhpValue::str("be"))),
        text("Note", s("Note"), ""),
    ]
}

fn dep(fields: &[&str], callback: DependencyCallback) -> Dependency {
    Dependency { fields: fields.iter().map(|f| f.to_string()).collect(), callback }
}

fn value_of(deps: &[(String, FieldRc)], name: &str) -> PhpValue {
    deps.iter().find(|(n, _)| n == name).map(|(_, f)| f.borrow().data_value()).unwrap_or(PhpValue::Null)
}

fn city_callback() -> DependencyCallback {
    Rc::new(|deps, _| {
        let country = value_of(deps, "Country").to_php_string();
        Some(form_field::rc(DropdownField::new("City", s("City"), sources(&country), PhpValue::Null)))
    })
}

fn callbacks() -> Vec<(String, Dependency)> {
    vec![
        ("City".into(), dep(&["Country"], city_callback())),
        (
            "Note".into(),
            dep(
                &["Country", "City"],
                Rc::new(|deps, orig| {
                    let d = format!("Country {}, city {}", value_of(deps, "Country").json_encode(), value_of(deps, "City").json_encode());
                    orig.borrow_mut().base_mut().description = Some(d);
                    None
                }),
            ),
        ),
    ]
}

fn dcf_with(callbacks: Vec<(String, Dependency)>) -> Result<FieldRc, String> {
    DependentCompositeField::new("Dep", "dcftest", children(), callbacks).map(form_field::rc)
}

fn dcf() -> FieldRc {
    dcf_with(callbacks()).unwrap()
}

fn as_dcf(f: &FieldRc) -> std::cell::Ref<'_, DependentCompositeField> {
    std::cell::Ref::map(f.borrow(), |f| f.as_dyn().downcast_ref::<DependentCompositeField>().unwrap())
}

fn form(field: &FieldRc) -> Rc<Form> {
    let form = Form::new(&[], "EditForm", Some(FieldList::new(vec![field.clone(), text("Other", None, "")])), Some(FieldList::new(vec![])), None, None);
    form.set_form_action("admin/test/EditForm");
    form.disable_security_token();
    form
}

fn post(vars: &[(&str, &str)], url: &str) -> HttpRequest {
    let body: Vec<String> = vars.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect();
    HttpRequest {
        method: "POST".into(),
        path: format!("/{url}"),
        query: None,
        host: "127.0.0.1".into(),
        headers: vec![("content-type".into(), "application/x-www-form-urlencoded".into())],
        body: body.join("&").into_bytes(),
        ip: "127.0.0.1".into(),
        scheme: String::new(),
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn session_json(session: &Session) -> String {
    match session.get_all() {
        PhpValue::Null => "[]".into(),
        v => v.json_encode(),
    }
}

struct Out(String);
impl Out {
    fn out(&mut self, label: &str, s: String) {
        self.0.push_str(&format!("--- {label}\n{s}\n"));
    }
    fn response(&mut self, r: Response) {
        let ct = r.header("content-type").unwrap_or("").to_string();
        self.out("Response", format!("{} {ct} {}", r.status, r.body));
    }
}

fn schema(f: &FieldRc) -> String {
    f.borrow().as_dyn().get_schema_data().json_encode()
}

fn orig_values(note: &str) -> Vec<(&'static str, String)> {
    vec![("origValues[Country]", "de".into()), ("origValues[City]", "be".into()), ("origValues[Note]", note.into())]
}

fn update_vars<'a>(orig: &'a [(&'static str, String)], extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut v: Vec<(&str, &str)> = orig.iter().map(|(k, v)| (*k, v.as_str())).collect();
    v.extend_from_slice(extra);
    v
}

/// the session after the react component posted Country sk → cz
fn updated_session() -> Session {
    let mut session = Session::new(std::env::temp_dir());
    let f = dcf();
    let _form = form(&f);
    let orig = orig_values("");
    let req = post(&update_vars(&orig, &[("fieldName", "Country"), ("newValue", "fr")]), UPDATE_URL);
    as_dcf(&f).get_updated_children_schema(&req, &mut session);
    session
}

/// a field and form built while the application's current request is `url`
fn after_update(o: &mut Out, url: &str) {
    let session = updated_session();
    let field = DependentCompositeField::new("Dep", "dcftest", children(), callbacks()).unwrap();
    field.set_current_request(Some(SessionRequest::new(url, &session)));
    let f = form_field::rc(field);
    let _form = form(&f);
    o.out("Schema", schema(&f));
}

fn err(e: String) -> String {
    format!("EXCEPTION InvalidArgumentException: {e}")
}

fn run_case(name: &str, r: &Renderer, o: &mut Out) -> Result<(), String> {
    let t = &r.engine.i18n;
    let ctor = |children: Vec<FieldRc>| DependentCompositeField::new("Dep", "p", children, vec![]).map(|_| ());
    match name {
        "err-empty" => ctor(vec![])?,
        "err-composite" => ctor(vec![form_field::rc(CompositeField::new(vec![text("X", None, "")]))])?,
        "err-confirmed" => ctor(vec![form_field::rc(ConfirmedPasswordField::new(t, "Pw", None, PhpValue::str(""), false, None))])?,
        "err-duplicate" => ctor(vec![text("A", None, ""), text("A", None, "")])?,
        "err-no-dependant" => dcf_with(vec![("Missing".into(), dep(&["Country"], city_callback()))]).map(|_| ())?,
        "err-empty-dependant" => dcf_with(vec![("".into(), dep(&["Country"], city_callback()))]).map(|_| ())?,
        "err-self" => dcf_with(vec![("City".into(), dep(&["City"], city_callback()))]).map(|_| ())?,
        "err-no-dependency" => dcf_with(vec![("City".into(), dep(&["Nope"], city_callback()))]).map(|_| ())?,
        "err-order" => dcf_with(vec![("Country".into(), dep(&["City"], city_callback()))]).map(|_| ())?,
        "err-no-fields" => dcf_with(vec![("City".into(), dep(&[], city_callback()))]).map(|_| ())?,
        "noform-holder" => {
            let f = dcf();
            let h = f.borrow().field_holder(r, Default::default());
            o.out("FieldHolder", h);
        }
        "form-render" => {
            let f = dcf();
            let form = form(&f);
            let h = f.borrow().field_holder(r, Default::default());
            o.out("FieldHolder", h);
            o.out("Schema", schema(&f));
            o.out("State", f.borrow().as_dyn().get_schema_state().json_encode());
            o.out("FormSchema", FormSchema::get_schema(&form).map(|s| s.json_encode()).unwrap_or_else(|e| format!("EXCEPTION LogicException: {e}")));
            o.out("FormState", FormSchema::get_state(&form).json_encode());
        }
        "form-tag-legend" => {
            let mut field = DependentCompositeField::new("Dep", "dcftest", children(), callbacks()).unwrap();
            field.set_tag("fieldset");
            field.set_legend(Some("Location"));
            let f = form_field::rc(field);
            let _form = form(&f);
            o.out("Schema", schema(&f));
        }
        "form-data" => {
            let f = dcf();
            let form = form(&f);
            let data = PhpValue::assoc(vec![("Country", PhpValue::str("fr")), ("City", PhpValue::str("lyon")), ("Note", PhpValue::str("n")), ("Other", PhpValue::str("o"))]);
            form.load_data_from(&data, form::MERGE_DEFAULT, &[]);
            o.out("Data", form.get_data().json_encode());
            o.out("FormState", FormSchema::get_state(&form).json_encode());
            o.out("Validate", f.borrow().validate(t).get_messages().json_encode());
        }
        "form-invalid" => {
            let f = dcf();
            let form = form(&f);
            form.load_data_from(&PhpValue::assoc(vec![("City", PhpValue::str("zz"))]), form::MERGE_DEFAULT, &[]);
            o.out("Validate", f.borrow().validate(t).get_messages().json_encode());
        }
        "readonly" => {
            let f = dcf();
            let _form = form(&f);
            let ro = f.borrow().perform_readonly_transformation();
            o.out("Schema", schema(&ro));
            o.out("Original", schema(&f));
        }
        "disabled" => {
            let f = dcf();
            let _form = form(&f);
            let dis = f.borrow().perform_disabled_transformation();
            o.out("Schema", schema(&dis));
        }
        "update" => {
            let mut session = Session::new(std::env::temp_dir());
            let f = dcf();
            let _form = form(&f);
            let orig = orig_values("");
            let req = post(&update_vars(&orig, &[("fieldName", "Country"), ("newValue", "fr")]), UPDATE_URL);
            let resp = as_dcf(&f).get_updated_children_schema(&req, &mut session);
            o.response(resp);
            o.out("Session", session_json(&session));
            o.out("Schema", schema(&f));
        }
        "update-city" => {
            let mut session = Session::new(std::env::temp_dir());
            let f = dcf();
            let _form = form(&f);
            let orig = orig_values("x");
            let req = post(&update_vars(&orig, &[("fieldName", "City"), ("newValue", "mu")]), UPDATE_URL);
            let resp = as_dcf(&f).get_updated_children_schema(&req, &mut session);
            o.response(resp);
        }
        "update-errors" => {
            let mut session = Session::new(std::env::temp_dir());
            let f = dcf();
            let _form = form(&f);
            let cases: Vec<Vec<(&str, &str)>> = vec![
                vec![],
                vec![("origValues[0]", "a"), ("origValues[1]", "b"), ("fieldName", "Country")],
                vec![("origValues", "x"), ("fieldName", "Country")],
                vec![("origValues[Country]", "de")],
                vec![("origValues[Country]", "de"), ("fieldName", "Nope")],
                vec![("origValues[Country]", "de"), ("fieldName[0]", "Country")],
                vec![("origValues[Country]", "de"), ("fieldName", "0")],
            ];
            for vars in cases {
                let req = post(&vars, UPDATE_URL);
                let resp = as_dcf(&f).get_updated_children_schema(&req, &mut session);
                o.response(resp);
            }
            o.out("Session", session_json(&session));
        }
        "after-update-field-url" => after_update(o, "admin/test/EditForm/field/Dep/field/City"),
        "after-update-other-url" => after_update(o, "admin/test/schema/x"),
        "callback-bad-name" => {
            let f = dcf_with(vec![("City".into(), dep(&["Country"], Rc::new(|_, _| Some(text("Town", None, "")))))])?;
            let _form = form(&f);
            o.out("Schema", schema(&f));
        }
        "callback-composite" => {
            let f = dcf_with(vec![(
                "City".into(),
                dep(&["Country"], Rc::new(|_, _| Some(form_field::rc(CompositeField::new(vec![text("City", None, "")]))))),
            )])?;
            let _form = form(&f);
            o.out("Schema", schema(&f));
        }
        "callback-same-field" => {
            let f = dcf_with(vec![(
                "City".into(),
                dep(
                    &["Country"],
                    Rc::new(|deps, orig| {
                        let title = format!("Mesto {}", value_of(deps, "Country").to_php_string());
                        orig.borrow_mut().set_title(PhpValue::Str(title));
                        Some(orig.clone())
                    }),
                ),
            )])?;
            let _form = form(&f);
            o.out("Schema", schema(&f));
        }
        _ => o.out("?", String::new()),
    }
    Ok(())
}

const CASES: &[&str] = &[
    "err-empty",
    "err-composite",
    "err-confirmed",
    "err-duplicate",
    "err-no-dependant",
    "err-empty-dependant",
    "err-self",
    "err-no-dependency",
    "err-order",
    "err-no-fields",
    "noform-holder",
    "form-render",
    "form-tag-legend",
    "form-data",
    "form-invalid",
    "readonly",
    "disabled",
    "update",
    "update-city",
    "update-errors",
    "after-update-field-url",
    "after-update-other-url",
    "callback-bad-name",
    "callback-composite",
    "callback-same-field",
];

/// entry point: prints the output of all cases (rendered with the admin engine)
pub fn run(admin_engine: &Engine) -> String {
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let globals = NoGlobals;
    let r = Renderer::new(admin_engine, &req, &globals);
    std::panic::set_hook(Box::new(|_| {}));
    let mut all = String::new();
    for name in CASES {
        all.push_str(&format!("=== {name}\n"));
        let mut o = Out(String::new());
        let res = catch_unwind(AssertUnwindSafe(|| run_case(name, &r, &mut o)));
        all.push_str(&o.0);
        match res {
            Ok(Ok(())) => {}
            Ok(Err(e)) => all.push_str(&format!("{}\n", err(e))),
            Err(p) => {
                let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                all.push_str(&format!("EXCEPTION {msg}\n"));
            }
        }
    }
    let _ = std::panic::take_hook();
    all
}
