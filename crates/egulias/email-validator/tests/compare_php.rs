//! EmailValidator with NoRFCWarningsValidation over a corpus, in the format of the PHP script the
//! results are compared with: EMAILS_IN (JSON string per line) → EMAILS_OUT
//! `[valid, error code, error description, ["CODE:message", …]]` per line.

use egulias_email_validator::validation::NoRFCWarningsValidation;
use egulias_email_validator::EmailValidator;

#[test]
#[ignore]
fn compare_with_php() {
    let input = std::fs::read_to_string(std::env::var("EMAILS_IN").unwrap()).unwrap();
    let mut out = String::new();
    for line in input.lines() {
        let email: String = serde_json::from_str(line).unwrap();
        let mut v = EmailValidator::new();
        let ok = v.is_valid(&email, &mut NoRFCWarningsValidation::new());
        let err = v.get_error();
        let w: Vec<String> = v.get_warnings().iter().map(|w| format!("{}:{}", w.static_code(), w.message())).collect();
        let row = serde_json::json!([ok, err.map(|e| e.code()), err.map(|e| e.description()), w]);
        out.push_str(&row.to_string());
        out.push('\n');
    }
    std::fs::write(std::env::var("EMAILS_OUT").unwrap(), out).unwrap();
}
