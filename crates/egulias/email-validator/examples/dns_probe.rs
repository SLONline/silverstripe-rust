//! DNSCheckValidation over the live DNS: `cargo run --example dns_probe -- postmaster@example.com …`
use egulias_email_validator::validation::DNSCheckValidation;
use egulias_email_validator::EmailValidator;

fn main() {
    for email in std::env::args().skip(1) {
        let mut v = EmailValidator::new();
        let ok = v.is_valid(&email, &mut DNSCheckValidation::new(None));
        let w: Vec<String> = v.get_warnings().iter().map(|w| w.static_code().to_string()).collect();
        println!("{email} {ok} {:?} {:?}", v.get_error().map(|e| e.code()), w);
    }
}
