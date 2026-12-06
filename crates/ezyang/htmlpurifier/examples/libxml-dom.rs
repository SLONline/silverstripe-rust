//! Rust side of tools/htmlpurifier-libxml-compare.sh: the tree of every case of the cases file
//! (`<options>\t<JSON HTML>` per line) as tools/htmlpurifier/libxml-dom-php.php prints it.
use std::io::Write;

fn main() {
    let path = std::env::args().nth(1).expect("cases file");
    let cases = std::fs::read_to_string(path).expect("read cases");
    let mut out = std::io::stdout().lock();
    for line in cases.split('\n') {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (options, html) = line.split_once('\t').expect("case line");
        let html: String = serde_json::from_str(html).expect("JSON HTML");
        let options: u32 = options.trim().parse().unwrap_or(0);
        writeln!(out, "=== {}\n{}", line, htmlpurifier::libxml::dump_html(&html, options)).unwrap();
    }
}
