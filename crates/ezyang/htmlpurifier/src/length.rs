//! `HTMLPurifier_Length`: represents a measurable length, with a string numeric magnitude and a unit.

use std::cell::{Cell, RefCell};

use crate::attr_def::css::number::Number;
use crate::php;
use crate::unit_converter::UnitConverter;

/// Array of allowed length units
const ALLOWED_UNITS: &[&str] = &["em", "ex", "px", "in", "cm", "mm", "pt", "pc", "ch", "rem", "vw", "vh", "vmin", "vmax"];

/// `HTMLPurifier_Length`
#[derive(Clone, Debug)]
pub struct Length {
    /// String numeric magnitude.
    n: RefCell<String>,
    /// String unit. None is PHP's false: no unit.
    unit: RefCell<Option<String>>,
    /// Whether or not this length is valid. Null if not calculated yet.
    is_valid: Cell<Option<bool>>,
}

impl Length {
    /// `new HTMLPurifier_Length($n, $u)`
    pub fn new(n: &str, u: Option<&str>) -> Self {
        Length { n: RefCell::new(n.to_string()), unit: RefCell::new(u.map(String::from)), is_valid: Cell::new(None) }
    }

    /// `HTMLPurifier_Length::make($s)`: a length from a string such as "12px"
    pub fn make(s: &str) -> Length {
        let n_length = php::strspn(s, "1234567890.+-", 0);
        let n = php::substr_bytes(s, 0, n_length);
        let unit = php::substr_bytes(s, n_length, s.len());
        Length::new(n, if unit.is_empty() { None } else { Some(unit) })
    }

    /// Validates the number and unit.
    fn validate(&self) -> bool {
        // Special case:
        {
            let mut n = self.n.borrow_mut();
            if *n == "+0" || *n == "-0" {
                *n = "0".into();
            }
        }
        if *self.n.borrow() == "0" && self.unit.borrow().is_none() {
            return true;
        }
        {
            let mut unit = self.unit.borrow_mut();
            let u = unit.clone().unwrap_or_default();
            if unit.is_none() || !php::ctype_lower(&u) {
                *unit = Some(php::strtolower(&u));
            }
        }
        let u = self.unit.borrow().clone().unwrap_or_default();
        if !ALLOWED_UNITS.contains(&u.as_str()) {
            return false;
        }
        // Hack:
        let def = Number::new(false);
        let result = def.validate_number(&self.n.borrow());
        match result {
            None => false,
            Some(r) => {
                *self.n.borrow_mut() = r;
                true
            }
        }
    }

    /// Returns string representation of number. None (PHP false) if it is invalid.
    pub fn to_string(&self) -> Option<String> {
        if !self.is_valid() {
            return None;
        }
        Some(format!("{}{}", self.n.borrow(), self.unit.borrow().clone().unwrap_or_default()))
    }

    /// Retrieves string numeric magnitude.
    pub fn get_n(&self) -> String {
        self.n.borrow().clone()
    }

    /// Retrieves string unit.
    pub fn get_unit(&self) -> Option<String> {
        self.unit.borrow().clone()
    }

    /// Returns true if this length unit is valid.
    pub fn is_valid(&self) -> bool {
        if self.is_valid.get().is_none() {
            let v = self.validate();
            self.is_valid.set(Some(v));
        }
        self.is_valid.get().unwrap()
    }

    /// Compares two lengths, and returns 1 if greater, -1 if less and 0 if equal. None (PHP false) when the
    /// lengths cannot be compared.
    pub fn compare_to(&self, l: Option<&Length>) -> Option<f64> {
        let l = l?;
        let converted;
        let l = if *l.unit.borrow() != *self.unit.borrow() {
            let converter = UnitConverter::default();
            converted = converter.convert(l, self.unit.borrow().as_deref())?;
            &converted
        } else {
            l
        };
        Some(php::to_float(&self.n.borrow()) - php::to_float(&l.n.borrow()))
    }
}
