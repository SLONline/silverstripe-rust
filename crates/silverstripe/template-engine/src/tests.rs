//! SSTemplateEngine against PHP output (translations, DBField methods, cached blocks).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use framework::control::RequestContext;
use framework::view::render::{Globals, Renderer};
use framework::view::value::Value;
use framework::view::{i18n, Engine, Template};

use crate::SSTemplateEngine;

fn engine(base: PathBuf) -> Engine {
    Engine::new(base, vec![], vec![], Arc::new(SSTemplateEngine::default()))
}

fn tpl(src: &str) -> Template {
    Template { path: PathBuf::new(), compiled: Box::new(crate::ss_template_parser::parse(src).unwrap()) }
}

struct NoGlobals;
impl Globals for NoGlobals {
    fn global(&self, _n: &str, _a: &[Value], _r: &Renderer) -> Option<Value> {
        None
    }
}

fn render(src: &str, engine: &Engine) -> String {
    let tpl = tpl(src);
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: None };
    let g = NoGlobals;
    let r = Renderer::new(engine, &req, &g);
    r.render_template(&tpl, Value::Null, HashMap::new())
}

#[test]
fn translations() {
    let base = framework::default_base_path();
    let mut e = engine(base.clone());
    e.load_translations(&[base.join("vendor/silverstripe/cms"), base.join("vendor/silverstripe/admin")]);
    assert_eq!(render("<%t StartupTheme.BREADCRUMBS_HOME 'Home' %>", &e), "Home");
    assert_eq!(render(r"<%t SilverStripe\\CMS\\Forms\\SiteTreeURLSegmentField.OK 'xx' %>", &e), "OK");
    assert_eq!(
        render("[<%t SilverStripe\\Admin\\LeftAndMain.AddNew 'Add new {name}' name='Page' %>]", &e),
        "[Add new Page]"
    );
    assert_eq!(render("<%t Foo.BAR 'Hi {who}!' is \"ctx\" who=$Missing %>", &e), "Hi !");
}

struct Data(HashMap<String, Value>);
impl framework::view::value::ViewData for Data {
    fn lookup(&self, name: &str, _a: &[Value], _r: &Renderer) -> Option<Value> {
        self.0.get(name).cloned()
    }
}

fn fixture_data() -> Value {
    use framework::view::dbfield::parse_date;
    let mut m = HashMap::new();
    let mut t = |k: &str, v: Value| {
        m.insert(k.to_ascii_lowercase(), v);
    };
    t("T", Value::text("Hello <b>world</b>.\nLine two & more! Third? yes. Dr. Who came. Final sentence here"));
    t("L", Value::text("This is the first paragraph of a longer text with quite a few words in it, written to test the summary methods properly. It has a second sentence too.\n\nThe second paragraph starts here and continues with yet another sentence that keeps going and going for a while! Is this the third sentence? Yes it is."));
    t("U", Value::text("Über già naïf Zürich. Ålborg fête où là! A première?"));
    t("W", Value::text("no sentence end at all in this short text"));
    t("E", Value::text(""));
    t("H", Value::html("<p>First <b>para</b> &amp; text.</p>\n<p>Second para<br/>line &eacute; &nbsp;x &lt;tag&gt;</p>"));
    t("V", Value::varchar("example.com/path"));
    t("V2", Value::varchar("https://example.com/"));
    t("V3", Value::varchar("Über\nline"));
    t("VE", Value::varchar(""));
    t("N", Value::Int(1234567));
    t("M", Value::Int(-1234));
    t("D", Value::Date(parse_date("2026-03-05").unwrap().date()));
    t("DT", Value::Datetime(parse_date("2026-03-05 14:07:09").unwrap()));
    t("DT2", Value::Datetime(parse_date("2025-12-21 00:05:00").unwrap()));
    t("F", Value::Datetime(parse_date("2031-06-01 10:00:00").unwrap()));
    // relative to now (gen_dbfield.php does the same), so Ago/TimeDiff stay stable
    let now = { use chrono::Timelike; chrono::Local::now().naive_local().with_nanosecond(0).unwrap() };
    t("R1", Value::Datetime(now - chrono::Duration::seconds(347 * 86400 + 300)));
    t("R2", Value::Datetime(now + chrono::Duration::days(1638)));
    let item = |n: &str| {
        let mut m = HashMap::new();
        m.insert("name".to_string(), Value::text(n));
        Value::Obj(std::rc::Rc::new(Data(m)))
    };
    t("Items", Value::List(std::rc::Rc::new(["a", "b", "c", "d"].iter().map(|n| item(n)).collect())));
    t("One", Value::List(std::rc::Rc::new(vec![item("x")])));
    {
        use framework::view::field_type::*;
        t("MO", DBMoney::new(Some(1234.565), Some("EUR")).value());
        t("MO2", DBMoney::from_str(Some("-1234.5"), Some("USD")).value());
        t("MO3", DBMoney::new(Some(99.5), None).value());
        t("MO4", DBMoney::new(Some(1234.5), Some("JPY")).value());
        t("MO5", DBMoney::new(Some(2.675), Some("CZK")).value());
        t("MO0", DBMoney::new(None, Some("EUR")).value());
        t("LC", DBLocale::new(Some("nl_NL")).value());
        t("LC2", DBLocale::new(Some("de")).value());
        t("LC3", DBLocale::new(Some("xx_YY")).value());
        t("B", DBBoolean(true).value());
        t("B0", DBBoolean::from_str("0").value());
        t("BL", Value::Bool(true));
        t("C", DBCurrency::new(Some(1234.565)).value());
        t("CN", DBCurrency::new(Some(-1234.5)).value());
        t("CS", DBCurrency::from_str(Some("$1,234.50")).value());
        t("DC", DBDecimal::from_str(Some("1234.565"), 9, 2).value());
        t("D3", DBDecimal::new(Some(2.6745), 9, 3).value());
        t("FL", DBFloat::new(Some(1.005)).value());
        t("FL2", DBDouble::new(Some(-1234.56789)).value());
        t("FB", DBFloat::new(Some(1e20)).value());
        t("P", DBPercentage::new(Some(0.12345), 4).value());
        t("P2", DBPercentage::new(Some(0.5), 2).value());
        t("EN", DBEnum::new(Some("Published")).value());
        t("TM", DBTime::from_str(Some("14:07:09")).value());
        t("HV", DBHTMLVarchar::new(Some("<b>Bold</b> &amp; x <i>y</i>\nz")).value());
        t("AL", Value::html(r##"<p><a href="/about-us/">A</a> <a href="contact">C</a> <a href="https://e.com/x/">E</a> <a href='//cdn.test/y/'>D</a> <img src="/assets/a.jpg" alt="i"> <a href="#top">T</a> <a href="mailto:a@b.c">M</a> <link href=/x/y/ > <div style="background-image: url('/i/b.png')">s</div> <a href="?q=1&amp;b=2">Q</a> <a href="">E</a> <A HREF="/Up/Case/">U</A> <a href="/file.pdf/">F</a></p>"##));
    }
    Value::Obj(std::rc::Rc::new(Data(m)))
}

/// DBField methods, dates and i18n against PHP output (testdata/gen_dbfield.php).
#[test]
fn dbfield_fixtures() {
    let base = framework::default_base_path();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../framework/src/view/testdata");
    let cases = std::fs::read_to_string(dir.join("dbfield_cases.txt")).unwrap();
    let expected = std::fs::read_to_string(dir.join("dbfield_expected.txt")).unwrap();
    let expected: Vec<&str> = expected.split("\n@@@\n").collect();
    let lang_dirs = i18n::lang_dirs(&base, &[]);
    let mut e = engine(base.clone());
    e.load_translations_for("en_US", &lang_dirs);
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: Some("Search=yet+another".into()) };
    let g = NoGlobals;
    let mut n = 0;
    let mut fails = vec![];
    for line in cases.lines() {
        if let Some(l) = line.strip_prefix("#locale ") {
            e.load_translations_for(l, &lang_dirs);
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tpl = tpl(line);
        let r = Renderer::new(&e, &req, &g);
        let got = r.render_template(&tpl, fixture_data(), HashMap::new());
        if got != expected[n] {
            fails.push(format!("{line}\n  PHP: {}\n  RS : {got}", expected[n]));
        }
        n += 1;
    }
    assert_eq!(n, expected.len());
    assert!(fails.is_empty(), "{} differences:\n{}", fails.len(), fails.join("\n"));
}

/// `<% cached %>` semantics checked against PHP (same templates rendered four times).
#[test]
fn cached_blocks() {
    let e = engine(PathBuf::new());
    let tpls = [
        "<% cached 'k' %>[$A]<% end_cached %>|<% uncached %>$A<% end_uncached %>",
        "<% cached $B %>[$A]<% end_cached %>",
        "<% cached 'x' if $C %>[$A]<% end_cached %>",
        "<% cached 'y' unless $C %>[$A]<% end_cached %>",
        "<% cached 'n' %>a$A<% cached $B %>b$A<% end_cached %>c$A<% uncached %>u$A<% end_uncached %>d$A<% end_cached %>",
        "<% cached %>z$A<% end_cached %>",
    ];
    let parsed: Vec<Template> =
        tpls.iter().map(|t| tpl(t)).collect();
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: None };
    let g = NoGlobals;
    let mut lines = vec![];
    for (a, b, c) in [(1, "p", true), (2, "p", true), (3, "q", false), (4, "q", false)] {
        let mut m = HashMap::new();
        m.insert("a".to_string(), Value::Int(a));
        m.insert("b".to_string(), Value::text(b));
        m.insert("c".to_string(), Value::Bool(c));
        let item = Value::Obj(std::rc::Rc::new(Data(m)));
        let r = Renderer::new(&e, &req, &g);
        let out: Vec<String> =
            parsed.iter().map(|t| r.render_template(t, item.clone(), HashMap::new())).collect();
        lines.push(out.join(" ## "));
    }
    assert_eq!(
        lines.join("\n"),
        "[1]|1 ## [1] ## [1] ## [1] ## a1b1c1u1d1 ## z1\n\
         [1]|2 ## [1] ## [1] ## [2] ## a1b1c1u2d1 ## z1\n\
         [1]|3 ## [3] ## [3] ## [3] ## a1b3c1u3d1 ## z1\n\
         [1]|4 ## [3] ## [4] ## [3] ## a1b3c1u4d1 ## z1"
    );
}

/// SSTemplateParseException reports the line of the failing tag.
#[test]
fn parse_exception_line() {
    let e = crate::ss_template_parser::parse("a\r\nb\n<% if $X %>c\n<% end_if %>\n<% end_loop %>").unwrap_err();
    assert_eq!(
        e.to_string(),
        "Parse error in template on line 5. Error was: Unexpected close tag end_loop encountered. Perhaps you have mis-nested blocks, or have mis-spelled a tag?"
    );
    // a block that never closes ends the template where it starts (TopTemplate matches the part before it)
    assert!(matches!(crate::ss_template_parser::parse("a\n<% if $X %>c").unwrap().as_slice(), [crate::ss_template_parser::Node::Text(t)] if t == "a\n"));
}

/// SSTemplateParser::addOpenBlock() / addClosedBlock(): custom blocks with arguments and a body
#[test]
fn custom_blocks() {
    use crate::scope_manager::ScopeManager;
    use crate::ss_template_parser::{Arg, TemplateBlock};

    struct Shout;
    impl TemplateBlock for Shout {
        fn validate(&self, args: &[Arg]) -> Result<(), String> {
            if args.len() > 2 { Err("Shout takes two arguments".into()) } else { Ok(()) }
        }
        fn render(&self, scope: &ScopeManager, args: &[Arg], body: Option<&dyn Fn() -> String>) -> String {
            let a: Vec<String> = args.iter().map(|a| scope.arg_output(a)).collect();
            format!("[{}|{}]", a.join(","), body.map(|b| b().to_uppercase()).unwrap_or_default())
        }
    }
    let mut engine = SSTemplateEngine::default();
    engine.parser_mut().add_closed_block("shout", Arc::new(Shout));
    engine.parser_mut().add_open_block("ping", Arc::new(Shout));
    let base = framework::default_base_path();
    let e = Engine::new(base, vec![], vec![], Arc::new(SSTemplateEngine::default()));
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: None };
    let g = NoGlobals;
    let r = Renderer::new(&e, &req, &g);
    let out = engine.render_string(&r, "<% shout 'a', 5 %>hi <% ping %><% end_shout %>!", Value::Null, HashMap::new()).unwrap();
    assert_eq!(out, "[a,5|HI [|]]!");
    let err = engine.render_string(&r, "<% ping 1, 2, 3 %>", Value::Null, HashMap::new()).unwrap_err();
    assert_eq!(err.to_string(), "Parse error in template on line 1. Error was: Shout takes two arguments");
    // without the parser's blocks
    let err = SSTemplateEngine::default().render_string(&r, "<% ping %>", Value::Null, HashMap::new()).unwrap_err();
    assert!(err.to_string().contains("Unknown open block \"ping\""));
}

/// RSSFeed::outputToBrowser() of two entries against PHP (testdata_rss_feed.xml)
#[test]
fn rss_feed() {
    use framework::control::rss::rss_feed::RSSFeed;
    use framework::view::dbfield::parse_date;
    let base = framework::default_base_path();
    let fw = base.join("vendor/silverstripe/framework");
    if !fw.is_dir() {
        return;
    }
    let e = Engine::new(base.clone(), vec![], vec![fw], Arc::new(SSTemplateEngine::default()));
    let entry = |pairs: Vec<(&str, Value)>| Value::Obj(std::rc::Rc::new(Data(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())));
    let entries = vec![
        entry(vec![
            ("title", Value::text("A & B")),
            ("content", Value::html("<p><a href=\"about-us\">x</a></p>")),
            ("link", Value::text("/about-us")),
            ("created", Value::Datetime(parse_date("2026-01-02 03:04:05").unwrap())),
            ("author", Value::text("Jo")),
        ]),
        entry(vec![("title", Value::text("C")), ("content", Value::text("")), ("link", Value::text("/c")), ("date", Value::Date(parse_date("2026-02-03").unwrap().date()))]),
    ];
    let feed = std::rc::Rc::new(RSSFeed::new(entries, "feed/rss", Some("My <Feed>"), Some("Desc & more"), Some("Title"), Some("Content"), Some("Author"), None, None));
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: None };
    let g = NoGlobals;
    // Director::host() of the request
    let mut http = framework::control::http_request::HTTPRequest::new("GET", "/", framework::php_serialize::PhpValue::arr(), framework::php_serialize::PhpValue::arr(), None);
    http.add_header("Host", "x");
    framework::control::director::Director::register_request(Some(http));
    let r = Renderer::new(&e, &req, &g);
    let mut response = framework::control::http_response::HTTPResponse::create("");
    let out = feed.output_to_browser(&r, &mut response);
    assert_eq!(out, include_str!("testdata_rss_feed.xml"));
    assert_eq!(response.get_header("content-type"), Some("application/rss+xml; charset=utf-8"));
    framework::control::director::Director::register_request(None);
}

/// ModelData::customise(): the customised fields win, forTemplate() stays the original's
#[test]
fn model_data_customised() {
    use framework::array_data::ArrayData;
    use framework::model::model_data_customised::customise;
    let e = engine(PathBuf::from("/nonexistent"));
    let req = RequestContext { scheme: "http".into(), host: "x".into(), url: String::new(), query: None };
    let g = NoGlobals;
    let r = Renderer::new(&e, &req, &g);
    let original = ArrayData::new([("Title", Value::text("Orig")), ("Other", Value::text("O"))]).value();
    let scope = customise(original, ArrayData::new([("Title", Value::text("Custom")), ("Empty", Value::Null)]).value());
    let out = r.render_template(&tpl("$Title|$Other|$Empty|<% if $Other %>yes<% end_if %>"), scope, HashMap::new());
    assert_eq!(out, "Custom|O||yes");
}
