//! `Egulias\EmailValidator\Validation\MultipleValidationWithAnd` – valid when every validation is; the
//! warnings of all of them and their errors' reasons in a MultipleErrors.

use super::email_validation::EmailValidation;
use super::exception::EmptyValidationList;
use crate::email_lexer::EmailLexer;
use crate::result::{multiple_errors, InvalidEmail};
use crate::warning::Warning;

/// Stop after the first validation that fails
pub const STOP_ON_ERROR: i32 = 0;
/// Run every validation
pub const ALLOW_ALL_ERRORS: i32 = 1;

/// `MultipleValidationWithAnd`.
pub struct MultipleValidationWithAnd {
    validations: Vec<Box<dyn EmailValidation>>,
    mode: i32,
    warnings: Vec<Warning>,
    error: Option<InvalidEmail>,
}

impl MultipleValidationWithAnd {
    /// __construct($validations, $mode = ALLOW_ALL_ERRORS)
    pub fn new(validations: Vec<Box<dyn EmailValidation>>, mode: i32) -> Result<MultipleValidationWithAnd, EmptyValidationList> {
        if validations.is_empty() {
            return Err(EmptyValidationList);
        }
        Ok(MultipleValidationWithAnd { validations, mode, warnings: vec![], error: None })
    }

    /// processError($validation)
    fn process_error(error: &mut Option<InvalidEmail>, validation: &dyn EmailValidation) {
        if let Some(e) = validation.get_error() {
            // initErrorStorage()
            error.get_or_insert_with(multiple_errors::new).add_reason(e.reason().clone());
        }
    }

    /// shouldStop($result)
    fn should_stop(&self, result: bool) -> bool {
        !result && self.mode == STOP_ON_ERROR
    }
}

impl EmailValidation for MultipleValidationWithAnd {
    fn is_valid(&mut self, email: &str, email_lexer: &mut EmailLexer) -> bool {
        let mut result = true;
        for i in 0..self.validations.len() {
            email_lexer.reset();
            let validation = &mut self.validations[i];
            let validation_result = validation.is_valid(email, email_lexer);
            result = result && validation_result;
            self.warnings.extend(validation.get_warnings());
            if !validation_result {
                Self::process_error(&mut self.error, validation.as_ref());
            }
            if self.should_stop(result) {
                break;
            }
        }
        result
    }

    fn get_error(&self) -> Option<InvalidEmail> {
        self.error.clone()
    }

    fn get_warnings(&self) -> Vec<Warning> {
        self.warnings.clone()
    }
}
