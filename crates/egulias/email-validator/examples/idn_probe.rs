fn main() {
    for d in std::env::args().skip(1) {
        let d = d.replace("\\u200d", "\u{200d}");
        let (a, e) = egulias_email_validator::idn::name_to_ascii(&d);
        println!("{:?} => {:?} {}", d, egulias_email_validator::idn::idn_to_ascii(&d), if e == 0 { a } else { e.to_string() });
    }
}
