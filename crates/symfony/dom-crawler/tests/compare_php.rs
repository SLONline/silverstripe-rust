//! The Crawler, Link and Image against symfony/dom-crawler: tools/dom-crawler/fixture.php writes what PHP
//! gives for the cases of tools/dom-crawler/cases.json, this test the same from the port.
//!
//! php tools/dom-crawler/fixture.php $SS_PHP tools/dom-crawler/cases.json > /tmp/dc.json
//! DC_FIXTURE=/tmp/dc.json cargo test -p symfony-dom-crawler --test compare_php -- --ignored

use serde_json::{json, Value as J};
use symfony_dom_crawler::{Crawler, Evaluated, Extracted};
use html5::xpath::Value;

fn attempt<T: Into<J>>(r: Result<T, String>) -> J {
    match r {
        Ok(v) => json!({ "ok": v.into() }),
        Err(e) => json!({ "err": e }),
    }
}

fn names(c: &Crawler) -> Vec<String> {
    c.each(|n, _| n.node_name().unwrap())
}

fn extracted(e: Vec<Extracted>) -> J {
    J::Array(
        e.into_iter()
            .map(|x| match x {
                Extracted::One(s) => json!(s),
                Extracted::Many(v) => json!(v),
            })
            .collect(),
    )
}

fn num(f: f64) -> J {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        json!(f as i64)
    } else {
        json!(f)
    }
}

fn eval_value(e: Evaluated) -> J {
    match e {
        Evaluated::Crawler(c) => json!({ "crawler": names(&c) }),
        Evaluated::Values(v) => J::Array(
            v.into_iter()
                .map(|x| match x {
                    Value::Num(n) => json!({ "num": num(n) }),
                    Value::Bool(b) => json!({ "bool": b }),
                    Value::Str(s) => json!({ "str": s }),
                    Value::Nodes(_) => unreachable!(),
                })
                .collect(),
        ),
    }
}

fn opt(o: Option<String>) -> J {
    o.map(J::String).unwrap_or(J::Null)
}

#[test]
#[ignore]
fn compare_with_php() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tools/dom-crawler/cases.json");
    let cases: J = serde_json::from_str(&std::fs::read_to_string(root).unwrap()).unwrap();
    let expected: J = serde_json::from_str(&std::fs::read_to_string(std::env::var("DC_FIXTURE").expect("DC_FIXTURE")).unwrap()).unwrap();
    let s = |v: &J| v.as_str().unwrap().to_string();

    let mut out = serde_json::Map::new();
    let c = Crawler::new(Some(cases["page"].as_str().unwrap()), cases["uri"].as_str(), None).unwrap();
    out.insert("baseHref".into(), opt(c.get_base_href().map(str::to_string)));
    let mut xpaths = serde_json::Map::new();
    for xp in cases["xpaths"].as_array().unwrap() {
        let f = c.filter_xpath(xp.as_str().unwrap());
        let mut r = serde_json::Map::new();
        r.insert("count".into(), json!(f.count()));
        r.insert("nodeName".into(), attempt(f.node_name()));
        r.insert("text".into(), attempt(f.text(None, true)));
        r.insert("textRaw".into(), attempt(f.text(None, false)));
        r.insert("textDefault".into(), attempt(f.text(Some("def"), true)));
        r.insert("innerText".into(), attempt(f.inner_text(true)));
        r.insert("innerTextRaw".into(), attempt(f.inner_text(false)));
        r.insert("html".into(), attempt(f.html(None)));
        r.insert("htmlDefault".into(), attempt(f.html(Some("def"))));
        r.insert("outerHtml".into(), attempt(f.outer_html()));
        r.insert("attrClass".into(), attempt(f.attr("class", None).map(opt)));
        r.insert("attrDefault".into(), attempt(f.attr("nope", Some("d")).map(opt)));
        r.insert("siblings".into(), attempt(f.siblings().map(|x| names(&x))));
        r.insert("nextAll".into(), attempt(f.next_all().map(|x| names(&x))));
        r.insert("previousAll".into(), attempt(f.previous_all().and_then(|x| x.extract(&["_name", "class"])).map(extracted)));
        r.insert("ancestors".into(), attempt(f.ancestors().map(|x| names(&x))));
        r.insert("children".into(), attempt(f.children(None).map(|x| names(&x))));
        r.insert("childrenSel".into(), attempt(f.children(Some("b")).map(|x| names(&x))));
        r.insert("matches".into(), attempt(f.matches("div")));
        r.insert("closest".into(), attempt(f.closest("div").map(|x| x.map(|_| 1).unwrap_or(0))));
        r.insert("filter".into(), attempt(f.filter("div").map(|x| x.count())));
        r.insert("extract1".into(), extracted(f.extract(&["_text"]).unwrap()));
        r.insert("extract3".into(), attempt(f.extract(&["_name", "class", "_text"]).map(extracted)));
        r.insert("first".into(), json!(names(&f.first())));
        r.insert("last".into(), json!(names(&f.last())));
        r.insert("eq1".into(), json!(names(&f.eq(1))));
        r.insert(
            "slice".into(),
            json!([names(&f.slice(1, None)), names(&f.slice(1, Some(1))), names(&f.slice(-2, None)), names(&f.slice(0, Some(-1))), names(&f.slice(10, None))]),
        );
        r.insert("each".into(), json!(f.each(|n, i| format!("{i}:{}", n.node_name().unwrap()))));
        r.insert("reduce".into(), json!(names(&f.reduce(|_, i| i % 2 == 0))));
        r.insert("link".into(), attempt(f.link("post").and_then(|l| Ok(json!([l.get_uri()?, l.get_method()])))));
        r.insert(
            "links".into(),
            attempt(f.links().and_then(|ls| ls.iter().map(|l| Ok(json!([l.get_uri()?, l.get_method()]))).collect::<Result<Vec<J>, String>>())),
        );
        r.insert("image".into(), attempt(f.image().and_then(|l| Ok(json!([l.get_uri()?, l.get_method()])))));
        r.insert("images".into(), attempt(f.images().and_then(|ls| ls.iter().map(|l| l.get_uri()).collect::<Result<Vec<String>, String>>())));
        r.insert("form".into(), attempt(f.form(None, None).and_then(|x| x.get_uri())));
        r.insert("filterInside".into(), json!(names(&f.filter_xpath("descendant::b | //i | self::li | ./text()"))));
        xpaths.insert(s(xp), J::Object(r));
    }
    out.insert("xpaths".into(), J::Object(xpaths));
    let mut selects = vec![];
    for sel in cases["selects"].as_array().unwrap() {
        let v = s(&sel[1]);
        let f = match sel[0].as_str().unwrap() {
            "link" => c.select_link(&v),
            "image" => c.select_image(&v),
            _ => c.select_button(&v),
        };
        selects.push(extracted(f.extract(&["_name", "id", "name"]).unwrap()));
    }
    out.insert("selects".into(), J::Array(selects));
    let li = c.filter_xpath("//li");
    out.insert("evals".into(), J::Array(cases["evals"].as_array().unwrap().iter().map(|e| attempt(li.evaluate(e.as_str().unwrap()).map(eval_value))).collect()));
    out.insert("evalEmpty".into(), attempt(Crawler::new(None, None, None).unwrap().evaluate("1").map(eval_value)));
    out.insert("literals".into(), J::Array(cases["literals"].as_array().unwrap().iter().map(|l| json!(Crawler::xpath_literal(l.as_str().unwrap()))).collect()));
    let mut contents = vec![];
    for case in cases["contents"].as_array().unwrap() {
        let mut x = Crawler::new(None, None, None).unwrap();
        x.add_content(case[0].as_str().unwrap(), case[1].as_str()).unwrap();
        contents.push(json!({
            "count": x.count(),
            "names": names(&x),
            "items": extracted(x.filter_xpath("//item | //p").extract(&["_text", "_name", "a"]).unwrap()),
            "html": attempt(x.html(None)),
        }));
    }
    out.insert("contents".into(), J::Array(contents));
    let mut bases = vec![];
    for case in cases["bases"].as_array().unwrap() {
        bases.push(attempt(Crawler::new(case[0].as_str(), case[1].as_str(), case[2].as_str()).map(|b| {
            json!([
                opt(b.get_base_href().map(str::to_string)),
                attempt(b.filter_xpath("//a").link("get").and_then(|l| l.get_uri())),
                attempt(b.filter_xpath("//img").image().and_then(|l| l.get_uri())),
            ])
        })));
    }
    out.insert("bases".into(), J::Array(bases));
    let mut two = Crawler::new(Some("<p>a</p>"), None, None).unwrap();
    out.insert("twoDocs".into(), attempt(two.add_html_content("<p>b</p>", "UTF-8").map(|_| J::Null)));
    let mut x = Crawler::new(Some("<p>a</p>"), None, None).unwrap();
    x.clear();
    x.add_html_content("<i>b</i>", "UTF-8").unwrap();
    out.insert("clear".into(), json!(names(&x)));

    let got = J::Object(out);
    let mut diffs = vec![];
    diff("", &expected, &got, &mut diffs);
    assert!(diffs.is_empty(), "{} differences:\n{}", diffs.len(), diffs.join("\n"));
}

fn diff(path: &str, a: &J, b: &J, out: &mut Vec<String>) {
    match (a, b) {
        (J::Object(x), J::Object(y)) => {
            for (k, v) in x {
                diff(&format!("{path}/{k}"), v, y.get(k).unwrap_or(&J::String("<missing>".into())), out);
            }
        }
        (J::Array(x), J::Array(y)) if x.len() == y.len() => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                diff(&format!("{path}/{i}"), v, w, out);
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{path}: php {a} rust {b}")),
    }
}
