//! Lists the code points whose script is Common or Inherited but which have script extensions in the
//! icu_properties data (SCX_OUT), for tools/egulias-scx-icu57.php to find those ICU 57 treats as Common.

#[test]
#[ignore]
#[allow(deprecated)]
fn scx_candidates() {
    use icu_properties::script::ScriptWithExtensions;
    let scx = ScriptWithExtensions::new();
    let mut out = String::new();
    for cp in 0..=0x10FFFFu32 {
        let Some(c) = char::from_u32(cp) else { continue };
        let sc = scx.get_script_val(c).to_icu4c_value();
        if sc > 1 {
            continue;
        }
        let set: Vec<u16> = scx.get_script_extensions_val(c).iter().map(|s| s.to_icu4c_value()).filter(|&s| s > 1).collect();
        if !set.is_empty() {
            out.push_str(&format!("{cp}\n"));
        }
    }
    std::fs::write(std::env::var("SCX_OUT").unwrap(), out).unwrap();
}
