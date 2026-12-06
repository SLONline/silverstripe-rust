//! PHP intl's `\Spoofchecker` with the check SpoofCheckValidation sets: SINGLE_SCRIPT, which is ICU's
//! USPOOF_RESTRICTION_LEVEL (16). PHP 8.5 here is built on ICU 57, where the restriction level comes from
//! IdentifierInfo (UTS #39 section 5.2 of that time) and the limit is the default HIGHLY_RESTRICTIVE (PHP
//! sets no level before ICU 58). The script extensions are those of the icu_properties data (a newer
//! Unicode than ICU 57's 8.0, which only matters for characters whose scripts changed since).

use std::collections::BTreeSet;

use icu_properties::props::GeneralCategory;
use icu_properties::script::ScriptWithExtensions;
use icu_properties::CodePointMapData;

/// Spoofchecker::SINGLE_SCRIPT (USPOOF_SINGLE_SCRIPT = USPOOF_RESTRICTION_LEVEL)
pub const SINGLE_SCRIPT: i32 = 16;

// UScriptCode values
const COMMON: u16 = 0;
const INHERITED: u16 = 1;
const BOPOMOFO: u16 = 5;
const CHEROKEE: u16 = 6;
const CYRILLIC: u16 = 8;
const GREEK: u16 = 14;
const HAN: u16 = 17;
const HANGUL: u16 = 18;
const HIRAGANA: u16 = 20;
const KATAKANA: u16 = 22;
const LATIN: u16 = 25;

/// URestrictionLevel
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RestrictionLevel {
    /// `USPOOF_ASCII`.
    Ascii = 0x1000_0000,
    /// `USPOOF_SINGLE_SCRIPT_RESTRICTIVE`.
    SingleScriptRestrictive = 0x2000_0000,
    /// `USPOOF_HIGHLY_RESTRICTIVE`.
    HighlyRestrictive = 0x3000_0000,
    /// `USPOOF_MODERATELY_RESTRICTIVE`.
    ModeratelyRestrictive = 0x4000_0000,
    /// `USPOOF_MINIMALLY_RESTRICTIVE`.
    MinimallyRestrictive = 0x5000_0000,
    /// `USPOOF_UNRESTRICTIVE`.
    Unrestrictive = 0x6000_0000,
}

type ScriptSet = BTreeSet<u16>;

/// The Common or Inherited code points with script extensions in the icu_properties data that PHP's ICU 57
/// (Unicode 8) still treats as Common: no extensions (found with tools/egulias-scx-icu57.php)
const ICU57_COMMON: &[u32] = &[0x00B7, 0x02BC, 0x02C7, 0x02C9, 0x02CA, 0x02CB, 0x02CD, 0x02D7, 0x02D9, 0x0300, 0x0301, 0x0302, 0x0303, 0x0304, 0x0305, 0x0306, 0x0307, 0x0308, 0x0309, 0x030A, 0x030B, 0x030C, 0x030D, 0x030E, 0x0310, 0x0311, 0x0313, 0x0323, 0x0324, 0x0325, 0x032D, 0x032E, 0x0330, 0x0331, 0x0358, 0x035E, 0x0374, 0x10FB, 0x16EB, 0x16EC, 0x16ED, 0x202F, 0x204F, 0x205A, 0x205D, 0x2E17, 0x2E30, 0x2E31, 0x2E3C, 0x2E41, 0x2FF0, 0x2FF1, 0x2FF2, 0x2FF3, 0x2FF4, 0x2FF5, 0x2FF6, 0x2FF7, 0x2FF8, 0x2FF9, 0x2FFA, 0x2FFB, 0x3244, 0x3245, 0x3246, 0x3247, 0xA700, 0xA701, 0xA702, 0xA703, 0xA704, 0xA705, 0xA706, 0xA707, 0xFD3E, 0xFD3F, 0x1F250, 0x1F251];

/// `\Spoofchecker`: the checks and the restriction level.
pub struct Spoofchecker {
    checks: i32,
    restriction_level: RestrictionLevel,
}

impl Default for Spoofchecker {
    fn default() -> Spoofchecker {
        Spoofchecker::new()
    }
}

impl Spoofchecker {
    /// new Spoofchecker()
    pub fn new() -> Spoofchecker {
        // uspoof_open(): all checks; the restriction level of SpoofImpl's constructor
        Spoofchecker { checks: 0xFFFF, restriction_level: RestrictionLevel::HighlyRestrictive }
    }

    /// setChecks($checks)
    pub fn set_checks(&mut self, checks: i32) {
        self.checks = checks;
    }

    /// isSuspicious($string): only the restriction level check is ported
    pub fn is_suspicious(&self, s: &str) -> bool {
        self.checks & SINGLE_SCRIPT != 0 && IdentifierInfo::new(s).restriction_level() > self.restriction_level
    }
}

/// ICU 57's IdentifierInfo
struct IdentifierInfo {
    identifier: String,
    required_scripts: ScriptSet,
    script_set_set: Vec<ScriptSet>,
    common_among_alternates: Option<ScriptSet>,
    numerics: BTreeSet<u32>,
}

impl IdentifierInfo {
    /// setIdentifier($identifier)
    #[allow(deprecated)]
    fn new(identifier: &str) -> IdentifierInfo {
        let scx = ScriptWithExtensions::new();
        let gc = CodePointMapData::<GeneralCategory>::new();
        let mut required_scripts = ScriptSet::new();
        let mut script_set_set: Vec<ScriptSet> = vec![];
        let mut numerics = BTreeSet::new();
        for c in identifier.chars() {
            // Store a representative character for each kind of decimal digit: its zero
            if gc.get(c) == GeneralCategory::DecimalNumber {
                numerics.insert(c as u32 - digit_value(&gc, c));
            }
            let mut temp: ScriptSet = scx.get_script_extensions_val(c).iter().map(|s| s.to_icu4c_value()).collect();
            if ICU57_COMMON.binary_search(&(c as u32)).is_ok() {
                temp.clear();
            }
            temp.remove(&COMMON);
            temp.remove(&INHERITED);
            match temp.len() {
                0 => {}
                1 => required_scripts.extend(temp),
                _ => {
                    if required_scripts.is_disjoint(&temp) && !script_set_set.contains(&temp) {
                        script_set_set.push(temp);
                    }
                }
            }
        }
        // remove alternates that came before singles ([Kana], [Kana Hira] => [Kana]) and those containing
        // another ([[Arab Syrc Thaa]; [Arab Syrc]] => [[Arab Syrc]]); the commonalities among the alternates
        let mut common: Option<ScriptSet> = None;
        if !script_set_set.is_empty() {
            let all = script_set_set.clone();
            let mut common_set: Option<ScriptSet> = None;
            script_set_set.retain(|next| {
                if !required_scripts.is_disjoint(next) {
                    return false;
                }
                common_set = Some(match common_set.take() {
                    None => next.clone(),
                    Some(c) => c.intersection(next).copied().collect(),
                });
                !all.iter().any(|other| other != next && next.is_superset(other) && required_scripts.is_disjoint(other))
            });
            // setAll() intersected with every alternate
            common = Some(common_set.unwrap_or_default());
        }
        if script_set_set.is_empty() {
            common = None;
        }
        IdentifierInfo { identifier: identifier.to_string(), required_scripts, script_set_set, common_among_alternates: common, numerics }
    }

    /// containsWithAlternates($container, $containee)
    fn contains_with_alternates(&self, container: &ScriptSet) -> bool {
        container.is_superset(&self.required_scripts) && self.script_set_set.iter().all(|alt| !container.is_disjoint(alt))
    }

    /// getRestrictionLevel(): the identifier profile allows every code point
    fn restriction_level(&self) -> RestrictionLevel {
        if self.numerics.len() > 1 {
            return RestrictionLevel::Unrestrictive;
        }
        if self.identifier.is_ascii() {
            return RestrictionLevel::Ascii;
        }
        let common_count = self.common_among_alternates.as_ref().map_or(0, |c| c.len());
        let cardinality_plus = self.required_scripts.len() + if common_count == 0 { self.script_set_set.len() } else { 1 };
        if cardinality_plus < 2 {
            return RestrictionLevel::SingleScriptRestrictive;
        }
        let set = |s: &[u16]| s.iter().copied().collect::<ScriptSet>();
        if self.contains_with_alternates(&set(&[LATIN, HAN, HIRAGANA, KATAKANA]))
            || self.contains_with_alternates(&set(&[LATIN, HAN, BOPOMOFO]))
            || self.contains_with_alternates(&set(&[LATIN, HAN, HANGUL]))
        {
            return RestrictionLevel::HighlyRestrictive;
        }
        if cardinality_plus == 2 && self.required_scripts.contains(&LATIN) && self.required_scripts.is_disjoint(&set(&[CYRILLIC, GREEK, CHEROKEE])) {
            return RestrictionLevel::ModeratelyRestrictive;
        }
        RestrictionLevel::MinimallyRestrictive
    }
}

/// u_getNumericValue() of a decimal digit: decimal digits come in runs of ten from zero
fn digit_value(gc: &icu_properties::CodePointMapDataBorrowed<'static, GeneralCategory>, c: char) -> u32 {
    let mut start = c as u32;
    while start > 0 && char::from_u32(start - 1).is_some_and(|p| gc.get(p) == GeneralCategory::DecimalNumber) {
        start -= 1;
    }
    (c as u32 - start) % 10
}
