//! SilverStripe\ORM\FieldType\DBMoney (template methods) – composite of Currency (Varchar(3)) and
//! Amount (Decimal(19,4)), formatted with ICU NumberFormatter::CURRENCY data from `locale_data`.

use std::rc::Rc;

use super::{is_numeric, php_float_to_string, to_float, DBDecimal};
use crate::view::dbfield::raw2xml;
use crate::view::i18n::{locale_data, CurrencyFormat, LocaleData};
use crate::view::locale_data::REGION_CURRENCY;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `DBMoney` as a template value: amount, currency and the locale used for formatting.
#[derive(Clone, Debug, Default)]
pub struct DBMoney {
    amount: Option<f64>,
    currency: Option<String>,
    locale: Option<String>,
}

impl DBMoney {
    /// A DBMoney of `amount` in `currency`.
    pub fn new(amount: Option<f64>, currency: Option<&str>) -> Self {
        DBMoney { amount, currency: currency.map(str::to_string), locale: None }
    }

    /// From the `<Name>Amount` / `<Name>Currency` columns; setAmount() casts to float
    pub fn from_str(amount: Option<&str>, currency: Option<&str>) -> Self {
        DBMoney::new(amount.filter(|a| is_numeric(a)).map(to_float), currency)
    }

    /// The template value (`Value::Obj`).
    pub fn value(self) -> Value {
        Value::Obj(Rc::new(self))
    }

    /// `DBMoney::getAmount()`
    pub fn get_amount(&self) -> Option<f64> {
        self.amount
    }

    /// `DBMoney::getCurrency()`
    pub fn get_currency(&self) -> Option<&str> {
        self.currency.as_deref()
    }

    /// `DBMoney::setLocale()`: the locale used for formatting.
    pub fn set_locale(&mut self, locale: &str) -> &mut Self {
        self.locale = Some(locale.to_string());
        self
    }

    /// getLocale()
    pub fn get_locale<'a>(&'a self, r: &'a Renderer) -> &'a str {
        self.locale.as_deref().filter(|l| !l.is_empty()).unwrap_or_else(|| r.engine.locale())
    }

    /// getValue() – "amount currency"
    pub fn get_value(&self) -> Option<String> {
        let amount = php_float_to_string(self.amount?);
        match self.currency.as_deref() {
            None | Some("") | Some("0") => Some(amount),
            Some(c) => Some(format!("{amount} {c}")),
        }
    }

    /// exists() – is_numeric($amount)
    pub fn exists(&self) -> bool {
        self.amount.is_some()
    }

    /// hasAmount()
    pub fn has_amount(&self) -> bool {
        self.amount.is_some_and(|a| a != 0.0)
    }

    /// getFormatter(): NumberFormatter::CURRENCY for `locale@currency=…`
    fn formatter(&self, r: &Renderer) -> (&'static LocaleData, Formatter) {
        self.formatter_for(self.get_locale(r))
    }

    fn formatter_for(&self, locale: &str) -> (&'static LocaleData, Formatter) {
        let ld = locale_data(locale);
        let code = match self.currency.as_deref().filter(|c| !c.is_empty()) {
            Some(c) => c.to_string(),
            None => region(locale)
                .and_then(|reg| REGION_CURRENCY.iter().find(|(r, _)| *r == reg))
                .map(|(_, c)| c.to_string())
                .unwrap_or_default(),
        };
        let f = match ld.currencies.iter().find(|c| c.code == code) {
            Some(c) => Formatter::from(c),
            // currency without generated data: the generic pattern with the ISO code as symbol
            None => {
                let g = ld.currencies.iter().find(|c| c.code.is_empty()).expect("generic currency format");
                let rep = |s: &str| s.replace(g.symbol, &code);
                Formatter { symbol: code.clone(), digits: g.digits, pos: (rep(g.pos.0), rep(g.pos.1)), neg: (rep(g.neg.0), rep(g.neg.1)) }
            }
        };
        (ld, f)
    }

    /// Nice()
    pub fn nice(&self, r: &Renderer) -> String {
        self.nice_in(self.get_locale(r))
    }

    /// Nice() in the given locale (`setLocale()`)
    pub fn nice_in(&self, locale: &str) -> String {
        let Some(amount) = self.amount else { return String::new() };
        let (ld, f) = self.formatter_for(locale);
        let num = format_number(amount.abs(), f.digits as usize, ld);
        let (pre, suf) = if amount < 0.0 { &f.neg } else { &f.pos };
        format!("{pre}{num}{suf}")
    }

    /// getSymbol()
    pub fn get_symbol(&self, r: &Renderer) -> String {
        self.formatter(r).1.symbol
    }

    /// getSymbol() in the given locale
    pub fn symbol_in(&self, locale: &str) -> String {
        self.formatter_for(locale).1.symbol
    }
}

/// Currency affixes resolved for one amount
struct Formatter {
    symbol: String,
    digits: u8,
    pos: (String, String),
    neg: (String, String),
}

impl From<&CurrencyFormat> for Formatter {
    fn from(c: &CurrencyFormat) -> Self {
        Formatter {
            symbol: c.symbol.to_string(),
            digits: c.digits,
            pos: (c.pos.0.to_string(), c.pos.1.to_string()),
            neg: (c.neg.0.to_string(), c.neg.1.to_string()),
        }
    }
}

/// Locale::getRegion()
fn region(locale: &str) -> Option<String> {
    locale.split(['_', '-']).skip(1).find_map(|p| {
        let p = p.split('@').next().unwrap_or(p);
        let ok = (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
            || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()));
        ok.then(|| p.to_ascii_uppercase())
    })
}

/// ICU decimal formatting of a non-negative double: shortest decimal digits rounded half-even to
/// `frac` places, grouped and written with the locale's symbols and digits.
pub fn format_number(v: f64, frac: usize, ld: &LocaleData) -> String {
    let (int, fr) = round_half_even(v, frac);
    let sym = &ld.number;
    let mut out = String::new();
    let n = int.len();
    let g1 = sym.group1 as usize;
    let g2 = if sym.group2 == 0 { g1 } else { sym.group2 as usize };
    for (i, c) in int.chars().enumerate() {
        out.push(c);
        let rem = n - i - 1;
        if g1 > 0 && rem > 0 && (rem == g1 || (rem > g1 && (rem - g1) % g2 == 0)) {
            out.push_str(sym.group);
        }
    }
    if frac > 0 {
        out.push_str(sym.decimal);
        out.push_str(&fr);
    }
    native_digits(&out, sym.zero)
}

fn native_digits(s: &str, zero: &str) -> String {
    let z = zero.chars().next().unwrap_or('0');
    if z == '0' {
        return s.to_string();
    }
    s.chars()
        .map(|c| if c.is_ascii_digit() { char::from_u32(z as u32 + (c as u32 - '0' as u32)).unwrap_or(c) } else { c })
        .collect()
}

/// (integer digits, `frac` fraction digits) of `v` rounded half-even on its shortest decimal form
fn round_half_even(v: f64, frac: usize) -> (String, String) {
    if v == 0.0 || !v.is_finite() {
        return ("0".into(), "0".repeat(frac));
    }
    let s = format!("{v:e}");
    let (mant, exp) = s.split_once('e').unwrap();
    let digits: Vec<u8> = mant.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    let decpt = exp.parse::<i64>().unwrap() + 1;
    // all digits: position p has weight 10^(decpt-1-p); keep `decpt + frac` leading digits
    let keep = decpt + frac as i64;
    let mut kept: Vec<u8>;
    if keep < 0 {
        kept = vec![];
    } else if keep as usize >= digits.len() {
        kept = digits.clone();
        kept.resize(keep as usize, 0);
    } else {
        let k = keep as usize;
        kept = digits[..k].to_vec();
        let first = digits[k];
        let rest_nonzero = digits[k + 1..].iter().any(|d| *d != 0);
        let up = first > 5 || (first == 5 && rest_nonzero) || (first == 5 && !rest_nonzero && kept.last().is_some_and(|d| d % 2 == 1));
        if up {
            let mut i = kept.len();
            loop {
                if i == 0 {
                    kept.insert(0, 1);
                    break;
                }
                i -= 1;
                if kept[i] == 9 {
                    kept[i] = 0;
                } else {
                    kept[i] += 1;
                    break;
                }
            }
        }
    }
    // kept digits represent the value * 10^frac
    let total = kept.len();
    let mut all: Vec<u8> = if total < frac + 1 { let mut z = vec![0; frac + 1 - total]; z.extend(kept); z } else { kept };
    let int_len = all.len() - frac;
    let fr: String = all.split_off(int_len).iter().map(|d| (b'0' + d) as char).collect();
    let mut int: String = all.iter().map(|d| (b'0' + d) as char).collect();
    let trimmed = int.trim_start_matches('0');
    int = if trimmed.is_empty() { "0".into() } else { trimmed.to_string() };
    (int, fr)
}

impl ViewData for DBMoney {
    fn lookup(&self, name: &str, _args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "nice" => Value::text(self.nice(r)),
            "currency" | "getcurrency" => Value::opt_varchar(&self.currency),
            // castingHelper('Amount') – Decimal(19,4)
            "amount" | "getamount" => match self.amount {
                Some(a) => DBDecimal::new(Some(a), 19, 4).value(),
                None => Value::Null,
            },
            "symbol" | "getsymbol" => Value::text(self.get_symbol(r)),
            "hasamount" => Value::Bool(self.has_amount()),
            "exists" => Value::Bool(self.exists()),
            "value" | "getvalue" => self.get_value().map(Value::text).unwrap_or(Value::Null),
            "locale" | "getlocale" => Value::text(self.get_locale(r)),
            _ => return crate::view::dbfield::field_method(&self.get_value().unwrap_or_default(), name),
        })
    }
    fn for_template(&self, _r: &Renderer) -> String {
        raw2xml(&self.get_value().unwrap_or_default())
    }
    fn raw_value(&self, _r: &Renderer) -> Option<String> {
        Some(self.get_value().unwrap_or_default())
    }
    fn exists(&self) -> bool {
        DBMoney::exists(self)
    }
}
