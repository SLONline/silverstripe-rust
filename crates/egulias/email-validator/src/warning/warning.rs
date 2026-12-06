//! `Egulias\EmailValidator\Warning\Warning` – the message, RFC number and code of a warning. The
//! PHP subclasses are the constructor functions of the sibling modules.

/// A warning found while parsing an email.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// static::CODE
    code: i64,
    message: String,
    rfc_number: i32,
}

impl Warning {
    /// A warning with its code, message and RFC number (the PHP subclasses pass their own).
    pub fn new(code: i64, message: String, rfc_number: i32) -> Warning {
        Warning { code, message, rfc_number }
    }

    /// message()
    pub fn message(&self) -> &str {
        &self.message
    }

    /// code(): `self::CODE`, the base class's 0 in PHP
    pub fn code(&self) -> i64 {
        0
    }

    /// static::CODE
    pub fn static_code(&self) -> i64 {
        self.code
    }

    /// RFCNumber()
    pub fn rfc_number(&self) -> i32 {
        self.rfc_number
    }
}

impl std::fmt::Display for Warning {
    /// __toString()
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} rfc: {}internal code: {}", self.message, self.rfc_number, self.code)
    }
}

/// A PHP array of warnings: `$warnings[Warning::CODE] = …` sets a key, `[...$a, ...$b]` renumbers
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Warnings(Vec<(i64, Warning)>);

impl Warnings {
    /// No warnings.
    pub fn new() -> Warnings {
        Warnings::default()
    }

    /// `$this->warnings[$code] = $warning`
    pub fn set(&mut self, code: i64, warning: Warning) {
        match self.0.iter_mut().find(|(k, _)| *k == code) {
            Some(slot) => slot.1 = warning,
            None => self.0.push((code, warning)),
        }
    }

    /// `[...$a, ...$b]`: the values of both, renumbered from 0
    pub fn spread(a: &Warnings, b: &Warnings) -> Warnings {
        Warnings(a.0.iter().chain(b.0.iter()).enumerate().map(|(i, (_, w))| (i as i64, w.clone())).collect())
    }

    /// Whether there are no warnings.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// the warnings with their keys
    pub fn entries(&self) -> &[(i64, Warning)] {
        &self.0
    }

    /// The warnings in order.
    pub fn values(&self) -> Vec<Warning> {
        self.0.iter().map(|(_, w)| w.clone()).collect()
    }
}
