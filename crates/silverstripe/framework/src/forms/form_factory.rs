//! `SilverStripe\Forms\FormFactory` – builds a form for a controller from a context (the record and other
//! keys the factory requires).

use std::rc::Rc;

use crate::forms::form::Form;
use crate::orm::data_object::{DataObject, OrmError};
use crate::php_serialize::PhpValue;

/// FormFactory::DEFAULT_NAME
pub const DEFAULT_NAME: &str = "Form";

/// `$context`: the `Record` and other named values
#[derive(Default)]
pub struct FormFactoryContext<'a> {
    /// `$context['Record']`.
    pub record: Option<&'a DataObject>,
    /// The other context values by name.
    pub values: Vec<(String, PhpValue)>,
}

impl FormFactoryContext<'_> {
    /// isset($context[$key])
    pub fn has(&self, key: &str) -> bool {
        match key {
            "Record" => self.record.is_some(),
            _ => self.values.iter().any(|(k, v)| k == key && !v.is_null()),
        }
    }

    /// `$context[$key]` of the non-record values.
    pub fn get(&self, key: &str) -> Option<&PhpValue> {
        self.values.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// `SilverStripe\Forms\FormFactory`: builds a form from a context.
pub trait FormFactory {
    /// getForm($controller, $name, $context); `controller_link` is the controller's Link()
    fn get_form(&self, controller_link: Option<&str>, name: &str, context: &FormFactoryContext) -> Result<Rc<Form>, OrmError>;

    /// getRequiredContext()
    fn get_required_context(&self) -> Vec<&'static str>;

    /// the context check of getForm(): "Missing required context $required"
    fn check_context(&self, context: &FormFactoryContext) -> Result<(), OrmError> {
        for required in self.get_required_context() {
            if !context.has(required) {
                return Err(OrmError::invalid_argument(format!("Missing required context {required}")));
            }
        }
        Ok(())
    }
}
