//! `HTMLPurifier_UnitConverter`: class for converting between different unit-lengths as specified by
//! CSS.
//!
//! PHP uses bcmath when it is loaded (it is on the reference installation), so the arithmetic here is
//! bcmath's: arbitrary precision decimal strings, truncated to the requested scale.

use crate::length::Length;
use crate::php;

/// Units information array. Units are grouped into measuring systems (English, Metric), and are assigned
/// an integer representing the conversion factor between that unit and the smallest unit in the system.
/// Numeric indexes are actually magical constants that encode conversion data from one system to the
/// next, with a O(n^2) footprint (ENGLISH = 1, METRIC = 2).
fn units(state: u8) -> &'static [(&'static str, &'static str)] {
    match state {
        // This is the base unit, all conversions use this as base: 'px' => 3 (pixels are 1/72 inch)
        1 => &[("px", "3"), ("pt", "4"), ("pc", "48"), ("in", "288")],
        2 => &[("mm", "1"), ("cm", "10")],
        _ => &[],
    }
}
/// the conversion to the other system: (unit, factor, unit in the other system)
fn bridge(state: u8) -> (&'static str, &'static str, &'static str) {
    match state {
        1 => ("pt", "0.352777778", "mm"),
        _ => ("mm", "2.83464567", "pt"),
    }
}
fn unit_factor(state: u8, unit: &str) -> Option<&'static str> {
    units(state).iter().find(|(u, _)| *u == unit).map(|(_, f)| *f)
}

/// `HTMLPurifier_UnitConverter`
#[derive(Clone, Debug)]
pub struct UnitConverter {
    /// Minimum bcmath precision for output.
    output_precision: i64,
    /// Bcmath precision for internal calculations.
    internal_precision: i64,
}

impl Default for UnitConverter {
    fn default() -> Self {
        UnitConverter::new(4, 10)
    }
}

impl UnitConverter {
    /// `new HTMLPurifier_UnitConverter($output_precision, $internal_precision)`
    pub fn new(output_precision: i64, internal_precision: i64) -> Self {
        UnitConverter { output_precision, internal_precision }
    }

    /// Converts a length object of one unit into another unit.
    ///
    /// About precision: this conversion function pays very special attention to the incoming precision of
    /// values and attempts to maintain a number of significant figure. Results are fairly accurate up to
    /// nine digits. Some caveats:
    ///   - If a number is zero-padded as a result of this significant figure tracking, the zeroes will be
    ///     eliminated.
    ///   - If a number contains less than four sigfigs ($outputPrecision) and this causes some decimals to
    ///     be excluded, those decimals will be added on.
    pub fn convert(&self, length: &Length, to_unit: Option<&str>) -> Option<Length> {
        if !length.is_valid() {
            return None;
        }
        let mut n = length.get_n();
        let mut unit = length.get_unit();
        if n == "0" || unit.is_none() {
            return Some(Length::new("0", None));
        }
        let mut u = unit.clone().unwrap();
        let mut state = 0u8;
        let mut dest_state = 0u8;
        for k in [1u8, 2u8] {
            if unit_factor(k, &u).is_some() {
                state = k;
            }
            if let Some(t) = to_unit {
                if unit_factor(k, t).is_some() {
                    dest_state = k;
                }
            }
        }
        if state == 0 || dest_state == 0 {
            return None;
        }
        let to_unit = to_unit.unwrap();
        // Some calculations about the initial precision of the number; this will be useful when we need to do
        // final rounding.
        let mut sigfigs = self.get_sig_figs(&n);
        if sigfigs < self.output_precision {
            sigfigs = self.output_precision;
        }
        // BCMath's internal precision deals only with decimals. Use our default if the initial number has no
        // decimals, or increase it by how ever many decimals, thus, the number of guard digits will always be
        // greater than or equal to internalPrecision.
        let log = php::to_float(&n).abs().log10().floor();
        let log = php::float_to_int(log);
        let cp = if log < 0 { self.internal_precision - log } else { self.internal_precision }; // internal precision

        for i in 0..2 {
            // Determine what unit IN THIS SYSTEM we need to convert to
            let dest_unit = if dest_state == state { to_unit } else { bridge(state).0 };
            // Convert to the destination unit IN THIS SYSTEM
            if dest_unit != u {
                let factor = bc::div(unit_factor(state, &u).unwrap(), unit_factor(state, dest_unit).unwrap(), cp);
                n = bc::mul(&n, &factor, cp);
                u = dest_unit.to_string();
            }
            // Output was zero, so bail out early. Shouldn't ever happen.
            if n.is_empty() {
                n = "0".into();
                u = to_unit.to_string();
                break;
            }
            // It was a simple conversion, so bail out
            if dest_state == state {
                break;
            }
            if i != 0 {
                // Conversion failed! Apparently, the system we forwarded to didn't have this unit. This should
                // never happen!
                return None;
            }
            // Pre-condition: $i == 0
            // Perform conversion to next system of units
            let (_, f, next_unit) = bridge(state);
            n = bc::mul(&n, f, cp);
            u = next_unit.to_string();
            state = dest_state;
            // One more loop around!
        }
        unit = Some(u);
        // Post-condition: $unit == $to_unit
        if unit.as_deref() != Some(to_unit) {
            return None;
        }
        // Useful for debugging:
        let mut n = self.round(&n, sigfigs);
        if n.contains('.') {
            n = php::rtrim_chars(&n, "0").to_string();
        }
        let n = php::rtrim_chars(&n, ".").to_string();
        Some(Length::new(&n, unit.as_deref()))
    }

    /// Returns the number of significant figures in a string number.
    pub fn get_sig_figs(&self, n: &str) -> i64 {
        let n = php::ltrim_chars(n, "0+-");
        match n.find('.') {
            // Number of decimal places
            None => php::rtrim_chars(n, "0").len() as i64,
            Some(dp) => {
                let mut sigfigs = php::ltrim_chars(n, "0.").len() as i64; // eliminate extra decimal character
                if dp != 0 {
                    sigfigs -= 1;
                }
                sigfigs
            }
        }
    }

    /// Rounds a number according to the number of sigfigs it should have, using arbitrary precision when
    /// available.
    fn round(&self, n: &str, sigfigs: i64) -> String {
        let new_log = php::float_to_int(php::to_float(n).abs().log10().floor()); // Number of digits left of decimal - 1
        let rp = sigfigs - new_log - 1; // Number of decimal places needed
        let neg = if php::to_float(n) < 0.0 { "-" } else { "" }; // Negative sign
        if rp >= 0 {
            let n = bc::add(n, &format!("{neg}0.{}5", php::str_repeat("0", rp)), rp + 1);
            bc::div(&n, "1", rp)
        } else {
            // This algorithm partially depends on the standardized form of numbers that comes out of bcmath.
            let n = bc::add(n, &format!("{neg}5{}", php::str_repeat("0", new_log - sigfigs)), 0);
            let take = (sigfigs + neg.len() as i64).max(0);
            format!("{}{}", php::substr(&n, 0, Some(take)), php::str_repeat("0", new_log - sigfigs + 1))
        }
    }
}

/// bcmath's `bcadd`, `bcmul` and `bcdiv` on decimal strings
mod bc {
    /// little-endian decimal digits
    type Mag = Vec<u8>;

    fn trim(m: &mut Mag) {
        while m.len() > 1 && *m.last().unwrap() == 0 {
            m.pop();
        }
        if m.is_empty() {
            m.push(0);
        }
    }
    fn is_zero(m: &Mag) -> bool {
        m.iter().all(|d| *d == 0)
    }
    /// a well-formed bcmath number: (negative, magnitude scaled by 10^scale, scale)
    fn parse(s: &str) -> (bool, Mag, usize) {
        let s = s.trim();
        let (neg, s) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        let mut m: Mag = int.bytes().chain(frac.bytes()).filter(|c| c.is_ascii_digit()).map(|c| c - b'0').collect();
        m.reverse();
        trim(&mut m);
        (neg, m, frac.len())
    }
    fn shift(m: &Mag, n: usize) -> Mag {
        let mut out = vec![0u8; n];
        out.extend_from_slice(m);
        let mut out = out;
        trim(&mut out);
        out
    }
    fn cmp(a: &Mag, b: &Mag) -> std::cmp::Ordering {
        let (mut a, mut b) = (a.clone(), b.clone());
        trim(&mut a);
        trim(&mut b);
        a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
    }
    fn add_mag(a: &Mag, b: &Mag) -> Mag {
        let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
        let mut carry = 0u8;
        for i in 0..a.len().max(b.len()) {
            let s = a.get(i).unwrap_or(&0) + b.get(i).unwrap_or(&0) + carry;
            out.push(s % 10);
            carry = s / 10;
        }
        if carry > 0 {
            out.push(carry);
        }
        trim(&mut out);
        out
    }
    /// a - b for a >= b
    fn sub_mag(a: &Mag, b: &Mag) -> Mag {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow = 0i8;
        for i in 0..a.len() {
            let mut d = a[i] as i8 - *b.get(i).unwrap_or(&0) as i8 - borrow;
            if d < 0 {
                d += 10;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(d as u8);
        }
        trim(&mut out);
        out
    }
    fn mul_mag(a: &Mag, b: &Mag) -> Mag {
        let mut out = vec![0u32; a.len() + b.len()];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                out[i + j] += (*x as u32) * (*y as u32);
            }
        }
        let mut carry = 0u32;
        let mut res = Vec::with_capacity(out.len() + 1);
        for v in out {
            let s = v + carry;
            res.push((s % 10) as u8);
            carry = s / 10;
        }
        while carry > 0 {
            res.push((carry % 10) as u8);
            carry /= 10;
        }
        trim(&mut res);
        res
    }
    fn div_mag(a: &Mag, b: &Mag) -> Mag {
        let mut q: Vec<u8> = Vec::with_capacity(a.len());
        let mut r: Mag = vec![0];
        for d in a.iter().rev() {
            r.insert(0, *d);
            trim(&mut r);
            let mut digit = 0u8;
            while cmp(&r, b) != std::cmp::Ordering::Less {
                r = sub_mag(&r, b);
                digit += 1;
            }
            q.push(digit);
        }
        q.reverse();
        trim(&mut q);
        q
    }
    /// formats a magnitude at `scale` decimals (truncating `from` decimals down to `scale`)
    fn format(neg: bool, m: &Mag, from: usize, scale: usize) -> String {
        let m = if from > scale {
            let mut x: Mag = m.iter().skip(from - scale).cloned().collect();
            trim(&mut x);
            x
        } else {
            shift(m, scale - from)
        };
        let mut digits: Vec<u8> = m.clone();
        while digits.len() < scale + 1 {
            digits.push(0);
        }
        let mut s = String::new();
        if neg && !is_zero(&m) {
            s.push('-');
        }
        for (i, d) in digits.iter().enumerate().rev() {
            s.push((b'0' + d) as char);
            if i == scale && scale > 0 {
                s.push('.');
            }
        }
        s
    }
    fn scale_of(scale: i64) -> usize {
        scale.max(0) as usize
    }
    /// `bcadd($a, $b, $scale)`
    pub fn add(a: &str, b: &str, scale: i64) -> String {
        let (na, ma, sa) = parse(a);
        let (nb, mb, sb) = parse(b);
        let s = sa.max(sb);
        let ma = shift(&ma, s - sa);
        let mb = shift(&mb, s - sb);
        let (neg, m) = if na == nb {
            (na, add_mag(&ma, &mb))
        } else if cmp(&ma, &mb) != std::cmp::Ordering::Less {
            (na, sub_mag(&ma, &mb))
        } else {
            (nb, sub_mag(&mb, &ma))
        };
        format(neg, &m, s, scale_of(scale))
    }
    /// `bcmul($a, $b, $scale)`
    pub fn mul(a: &str, b: &str, scale: i64) -> String {
        let (na, ma, sa) = parse(a);
        let (nb, mb, sb) = parse(b);
        format(na != nb, &mul_mag(&ma, &mb), sa + sb, scale_of(scale))
    }
    /// `bcdiv($a, $b, $scale)`
    pub fn div(a: &str, b: &str, scale: i64) -> String {
        let (na, ma, sa) = parse(a);
        let (nb, mb, sb) = parse(b);
        if is_zero(&mb) {
            crate::php::throw("DivisionByZeroError", "Division by zero");
        }
        let sc = scale_of(scale);
        let num = shift(&ma, sb + sc);
        let den = shift(&mb, sa);
        format(na != nb, &div_mag(&num, &den), sc, sc)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn bcmath() {
            assert_eq!(super::add("1.5", "2.25", 3), "3.750");
            assert_eq!(super::add("1.5", "-2.25", 1), "-0.7");
            assert_eq!(super::mul("3", "0.352777778", 10), "1.0583333340");
            assert_eq!(super::div("3", "288", 10), "0.0104166666");
            assert_eq!(super::div("10", "1", 0), "10");
            assert_eq!(super::add("-0.01", "0", 1), "0.0");
        }
    }
}
