//! Rust side of tools/htmlpurifier-compare.sh: the output of tools/htmlpurifier/purify-php.php for each
//! case line (`<JSON config>\t<JSON HTML>`): the purified HTML, the E_USER_* errors triggered, the raw
//! errors of the error collector and the exception thrown, if any.

use std::panic::{AssertUnwindSafe, catch_unwind};

use htmlpurifier::php::{self, Key, PArray, Value};
use htmlpurifier::{Config, ConfigInput, HTMLPurifier};

fn to_value(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap_or(0.0)),
        },
        serde_json::Value::String(s) => Value::s(s),
        serde_json::Value::Array(a) => Value::Arr(PArray::from_list(a.iter().map(to_value))),
        serde_json::Value::Object(o) => Value::Arr(PArray::from_pairs(o.iter().map(|(k, v)| (Key::from_str(k), to_value(v))))),
    }
}

fn json(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: purify-cases <cases file> [default lexer]");
    let lexer = args.next();
    let cases = std::fs::read_to_string(path).expect("cases file");
    std::panic::set_hook(Box::new(|_| {}));
    for line in cases.split('\n') {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (conf, html) = line.split_once('\t').expect("tab");
        let directives: serde_json::Map<String, serde_json::Value> = serde_json::from_str(conf).unwrap_or_default();
        let input: String = serde_json::from_str(html).expect("html");
        println!("=== {line}");
        php::take_triggered_errors();
        let r = catch_unwind(AssertUnwindSafe(|| {
            let config = Config::create_default();
            if let Some(l) = &lexer {
                if !directives.contains_key("Core.LexerImpl") {
                    config.set("Core.LexerImpl", Value::s(l));
                }
            }
            for (k, v) in &directives {
                config.set(k, to_value(v));
            }
            let config = std::rc::Rc::new(config);
            let mut purifier = HTMLPurifier::new(ConfigInput::Config(config.clone()));
            let out = purifier.purify(&input, None);
            println!("OUT {}", json(&out));
            if config.get_bool("Core.CollectErrors") {
                let ctx = purifier.context.clone().unwrap();
                let e = ctx.error_collector.get();
                for err in e.borrow().get_raw() {
                    let line = match err.line {
                        Some(l) => l.to_string(),
                        None => "null".to_string(),
                    };
                    println!("COLLECT [{},{},{}]", line, err.severity, json(&err.message));
                }
            }
        }));
        if let Err(p) = r {
            match p.downcast_ref::<php::Exception>() {
                Some(e) => println!("EXC {}: {}", e.class, e.message),
                None => {
                    let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
                    println!("EXC panic: {}", msg.unwrap_or_default());
                }
            }
        }
        for (level, msg) in php::take_triggered_errors() {
            if matches!(level, php::Level::UserError | php::Level::UserWarning | php::Level::UserNotice) {
                println!("ERR {} {}", level as i64, msg);
            }
        }
    }
}
