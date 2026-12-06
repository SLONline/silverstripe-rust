//! `Egulias\EmailValidator\Result\Reason\Reason` (and DetailedReason): the code and description of a
//! reason. The PHP subclasses are the constructor functions of the sibling modules.

/// A reason an email is invalid.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    code: i32,
    description: String,
}

impl Reason {
    /// A reason with its code and description (the PHP subclasses pass their own).
    pub fn new(code: i32, description: String) -> Reason {
        Reason { code, description }
    }

    /// Code for user land to act upon
    pub fn code(&self) -> i32 {
        self.code
    }

    /// Short description of the result, human readable
    pub fn description(&self) -> &str {
        &self.description
    }
}
