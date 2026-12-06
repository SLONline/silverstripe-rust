//! `Egulias\EmailValidator\Validation\Exception\EmptyValidationList` (an \InvalidArgumentException)

/// `EmptyValidationList`: MultipleValidationWithAnd was given no validations.
#[derive(Clone, Debug, PartialEq)]
pub struct EmptyValidationList;

impl EmptyValidationList {
    /// getMessage()
    pub fn get_message(&self) -> &'static str {
        "Empty validation list is not allowed"
    }
}

impl std::fmt::Display for EmptyValidationList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.get_message())
    }
}

impl std::error::Error for EmptyValidationList {}
