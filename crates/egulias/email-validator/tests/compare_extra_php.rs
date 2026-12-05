//! MessageIDValidation, MultipleValidationWithAnd (RFC + MessageID in both modes), SpoofCheckValidation and
//! DNSCheckValidation over faked DNS records, in the format of tools/egulias-extra-php.php
//! (tools/egulias-extra-compare.sh): EXTRA_IN (a JSON string per line), EXTRA_DNS (the DNS table) → EXTRA_OUT.

use egulias_email_validator::result::invalid_email::Kind;
use egulias_email_validator::validation::dns_get_record_wrapper::DNSGetRecord;
use egulias_email_validator::validation::dns_records::{DNSRecords, DnsRecord};
use egulias_email_validator::validation::extra::SpoofCheckValidation;
use egulias_email_validator::validation::multiple_validation_with_and::{MultipleValidationWithAnd, ALLOW_ALL_ERRORS, STOP_ON_ERROR};
use egulias_email_validator::validation::{DNSCheckValidation, EmailValidation, MessageIDValidation, NoRFCWarningsValidation, RFCValidation};
use egulias_email_validator::EmailValidator;
use serde_json::{json, Value};

struct FakeDns(Value);

impl DNSGetRecord for FakeDns {
    fn get_records(&self, host: &str, type_: i32) -> DNSRecords {
        let e = &self.0[format!("{host}|{type_}")];
        let records = e["records"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| DnsRecord {
                        host: r["host"].as_str().unwrap_or("").into(),
                        type_: r["type"].as_str().map(str::to_string),
                        target: r["target"].as_str().map(str::to_string),
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        DNSRecords::new(records, e["error"].as_bool().unwrap_or(false))
    }
}

fn row(v: &EmailValidator, ok: bool) -> Value {
    let e = v.get_error();
    let class = e.map(|e| match e.kind() {
        Kind::InvalidEmail => "Egulias\\EmailValidator\\Result\\InvalidEmail",
        Kind::MultipleErrors(_) => "Egulias\\EmailValidator\\Result\\MultipleErrors",
        Kind::SpoofEmail => "Egulias\\EmailValidator\\Result\\SpoofEmail",
    });
    let w: Vec<String> = v.get_warnings().iter().map(|w| format!("{}:{}", w.static_code(), w.message())).collect();
    json!([ok, e.map(|e| e.code()), e.map(|e| e.description()), class, e.map(|e| e.reason().code()), w])
}

#[test]
#[ignore]
fn compare_extra_with_php() {
    let input = std::fs::read_to_string(std::env::var("EXTRA_IN").unwrap()).unwrap();
    let table: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("EXTRA_DNS").unwrap()).unwrap()).unwrap();
    let mut out = String::new();
    let e = MultipleValidationWithAnd::new(vec![], ALLOW_ALL_ERRORS).err().unwrap();
    out.push_str(&format!("{}\n", json!(["empty", "Egulias\\EmailValidator\\Validation\\Exception\\EmptyValidationList", e.get_message()])));
    for line in input.lines() {
        let email: String = serde_json::from_str(line).unwrap();
        let mut o = serde_json::Map::new();
        let makers: Vec<(&str, Box<dyn Fn() -> Box<dyn EmailValidation>>)> = vec![
            ("norfc", Box::new(|| Box::new(NoRFCWarningsValidation::new()))),
            ("msgid", Box::new(|| Box::new(MessageIDValidation::new()))),
            ("all", Box::new(|| Box::new(MultipleValidationWithAnd::new(vec![Box::new(RFCValidation::new()), Box::new(MessageIDValidation::new())], ALLOW_ALL_ERRORS).unwrap()))),
            ("stop", Box::new(|| Box::new(MultipleValidationWithAnd::new(vec![Box::new(RFCValidation::new()), Box::new(MessageIDValidation::new())], STOP_ON_ERROR).unwrap()))),
            ("spoof", Box::new(|| Box::new(SpoofCheckValidation::new()))),
            ("dns", Box::new(|| Box::new(DNSCheckValidation::new(Some(Box::new(FakeDns(table.clone()))))))),
        ];
        for (name, make) in makers {
            let mut v = EmailValidator::new();
            let ok = v.is_valid(&email, make().as_mut());
            o.insert(name.into(), row(&v, ok));
        }
        out.push_str(&Value::Object(o).to_string());
        out.push('\n');
    }
    std::fs::write(std::env::var("EXTRA_OUT").unwrap(), out).unwrap();
}
