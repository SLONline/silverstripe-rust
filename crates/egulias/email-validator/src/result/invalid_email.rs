//! `Egulias\EmailValidator\Result\InvalidEmail` – the reason and the token it was found at. Its subclasses
//! MultipleErrors and SpoofEmail are the other kinds of the struct (result/multiple_errors.rs,
//! result/spoof_email.rs).

use super::reason::{empty_reason, Reason};

/// Which class of InvalidEmail
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `InvalidEmail` itself.
    InvalidEmail,
    /// `MultipleErrors`: the reasons keyed by their code, in the order first added
    MultipleErrors(Vec<Reason>),
    /// `SpoofEmail`
    SpoofEmail,
}

/// `InvalidEmail`: an email that is not valid, with the reason and the token.
#[derive(Clone, Debug, PartialEq)]
pub struct InvalidEmail {
    token: String,
    reason: Reason,
    kind: Kind,
}

impl InvalidEmail {
    /// `new InvalidEmail($reason, $token)`.
    pub fn new(reason: Reason, token: &str) -> InvalidEmail {
        InvalidEmail { token: token.to_string(), reason, kind: Kind::InvalidEmail }
    }

    /// new MultipleErrors() (its constructor does not call the parent's)
    pub(crate) fn new_multiple_errors() -> InvalidEmail {
        InvalidEmail { token: String::new(), reason: empty_reason::new(), kind: Kind::MultipleErrors(vec![]) }
    }

    /// new SpoofEmail()
    pub(crate) fn new_spoof_email() -> InvalidEmail {
        InvalidEmail { token: String::new(), reason: super::reason::spoof_email::new(), kind: Kind::SpoofEmail }
    }

    /// the PHP class
    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    /// isValid()
    pub fn is_valid(&self) -> bool {
        false
    }

    /// isInvalid()
    pub fn is_invalid(&self) -> bool {
        true
    }

    /// description(); MultipleErrors: every reason's description followed by PHP_EOL
    pub fn description(&self) -> String {
        match &self.kind {
            Kind::MultipleErrors(reasons) => reasons.iter().map(|r| format!("{}\n", r.description())).collect(),
            _ => format!("{} in char {}", self.reason.description(), self.token),
        }
    }

    /// code(); MultipleErrors: 0
    pub fn code(&self) -> i32 {
        match &self.kind {
            Kind::MultipleErrors(_) => 0,
            _ => self.reason.code(),
        }
    }

    /// reason(); MultipleErrors: the first reason, else EmptyReason
    pub fn reason(&self) -> &Reason {
        match &self.kind {
            Kind::MultipleErrors(reasons) => reasons.first().unwrap_or(&self.reason),
            _ => &self.reason,
        }
    }

    /// MultipleErrors::addReason($reason): `$this->reasons[$reason->code()] = $reason`
    pub fn add_reason(&mut self, reason: Reason) {
        if let Kind::MultipleErrors(reasons) = &mut self.kind {
            match reasons.iter_mut().find(|r| r.code() == reason.code()) {
                Some(r) => *r = reason,
                None => reasons.push(reason),
            }
        }
    }

    /// MultipleErrors::getReasons()
    pub fn get_reasons(&self) -> &[Reason] {
        match &self.kind {
            Kind::MultipleErrors(reasons) => reasons,
            _ => &[],
        }
    }
}
