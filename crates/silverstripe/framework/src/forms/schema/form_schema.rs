//! `SilverStripe\Forms\Schema\FormSchema` – the JSON form schema / state used by the React admin.

use super::super::form::Form;
use super::super::field_list::FieldList;
use super::super::form_field::FieldRc;
use super::super::validation::{ValidationResult, CAST_HTML};
use crate::php_serialize::PhpValue;

/// `FormSchema::PART_SCHEMA`: the schema part of a multipart schema.
pub const PART_SCHEMA: &str = "schema";
/// `FormSchema::PART_STATE`: the state part.
pub const PART_STATE: &str = "state";
/// `FormSchema::PART_ERRORS`: the errors part.
pub const PART_ERRORS: &str = "errors";
/// `FormSchema::PART_AUTO`: the errors when invalid, else the state.
pub const PART_AUTO: &str = "auto";
/// `FormSchema::SCHEMA_HEADER`: the request header naming the schema parts wanted.
pub const SCHEMA_HEADER: &str = "X-Formschema-Request";

/// `FormSchema`: builds the JSON schema/state of a form.
pub struct FormSchema;

impl FormSchema {
    /// FormSchema::getMultipartSchema()
    pub fn get_multipart_schema(schema_parts: &[&str], schema_id: &str, form: Option<&Form>, result: Option<&ValidationResult>) -> Result<PhpValue, String> {
        let want_schema = schema_parts.contains(&PART_SCHEMA);
        let want_state = schema_parts.contains(&PART_STATE);
        let want_errors = schema_parts.contains(&PART_ERRORS);
        let auto = schema_parts.contains(&PART_AUTO);
        if schema_id.is_empty() || schema_id == "0" {
            return Err("schemaID is required".into());
        }
        let mut ret = PhpValue::assoc(vec![("id", PhpValue::str(schema_id))]);
        if let Some(form) = form {
            if want_schema || schema_parts.is_empty() || auto {
                ret.set("schema", Self::get_schema(form)?);
            }
            if want_state || (auto && result.is_none()) {
                ret.set("state", Self::get_state(form));
            }
        }
        if let Some(r) = result {
            if want_errors || auto {
                ret.set("errors", Self::get_errors(r));
            }
        }
        Ok(ret)
    }

    /// FormSchema::getSchema()
    pub fn get_schema(form: &Form) -> Result<PhpValue, String> {
        let actions: Vec<PhpValue> = form.actions().items().iter().map(|a| a.borrow().as_dyn().get_schema_data()).collect();
        let fields: Vec<PhpValue> = form.fields().items().iter().map(|f| f.borrow().as_dyn().get_schema_data()).collect();
        Self::recursively_validate_schema_data(&fields)?;
        Ok(PhpValue::assoc(vec![
            ("name", PhpValue::Str(form.get_name())),
            ("id", PhpValue::Str(form.form_name())),
            ("action", PhpValue::Str(form.form_action())),
            ("method", PhpValue::Str(form.form_method())),
            ("attributes", form.get_attributes()),
            ("data", PhpValue::arr()),
            ("fields", PhpValue::list(fields)),
            ("actions", PhpValue::list(actions)),
        ]))
    }

    fn recursively_validate_schema_data(schema_data: &[PhpValue]) -> Result<(), String> {
        for data in schema_data {
            let falsy = |k: &str| !data.get(k).is_some_and(PhpValue::truthy);
            if falsy("schemaType") && falsy("component") {
                let name = data.get("name").map(PhpValue::to_php_string).unwrap_or_default();
                return Err(format!(
                    "Could not find a react component for field \"{name}\".Replace or remove the field instance from the field list, or update the field class and set the schemaDataType or schemaComponent property."
                ));
            }
            if let Some(children) = data.get("children") {
                Self::recursively_validate_schema_data(&children.values())?;
            }
        }
        Ok(())
    }

    /// FormSchema::getState()
    pub fn get_state(form: &Form) -> PhpValue {
        let mut fields = Self::get_field_states(&form.fields());
        fields.extend(Self::get_field_states(&form.actions()));
        let message = form.get_schema_message();
        let messages = if message.truthy() { vec![message] } else { vec![] };
        PhpValue::assoc(vec![
            ("id", PhpValue::Str(form.form_name())),
            ("fields", PhpValue::list(fields)),
            ("messages", PhpValue::list(messages)),
            ("notifyUnsavedChanges", PhpValue::Bool(form.get_notify_unsaved_changes())),
        ])
    }

    /// FormSchema::getErrors()
    pub fn get_errors(result: &ValidationResult) -> PhpValue {
        let messages = result.get_messages();
        PhpValue::list(messages.values().iter().map(Self::get_schema_for_message).collect())
    }

    /// FormSchema::getSchemaForMessage()
    fn get_schema_for_message(message: &PhpValue) -> PhpValue {
        let mut value = message.get("message").cloned().unwrap_or(PhpValue::Null);
        if message.get("messageCast").and_then(PhpValue::as_str) == Some(CAST_HTML) {
            value = PhpValue::assoc(vec![("html", message.clone())]);
        }
        let field = match message.get("fieldName") {
            Some(f) if f.truthy() => f.clone(),
            _ => PhpValue::Null,
        };
        PhpValue::assoc(vec![
            ("value", value),
            ("type", message.get("messageType").cloned().unwrap_or(PhpValue::Null)),
            ("field", field),
        ])
    }

    /// FormSchema::getFieldStates() (composite fields add their children's states)
    /// getFieldStates() of the (iterable) managed fields of a ChildFieldManager
    fn get_managed_field_states(fields: &[FieldRc]) -> Vec<PhpValue> {
        let mut states = vec![];
        for field in fields {
            let f = field.borrow();
            states.push(f.as_dyn().get_schema_state());
            let children = f.as_composite().map(|c| c.children.clone());
            let managed = f.as_child_field_manager().map(|m| m.get_managed_fields());
            drop(f);
            if let Some(children) = children {
                states.extend(Self::get_field_states(&children));
            }
            if let Some(managed) = managed {
                states.extend(Self::get_managed_field_states(&managed));
            }
        }
        states
    }

    fn get_field_states(fields: &FieldList) -> Vec<PhpValue> {
        let mut states = vec![];
        for field in fields.items() {
            let f = field.borrow();
            states.push(f.as_dyn().get_schema_state());
            let children = f.as_composite().map(|c| c.children.clone());
            let managed = f.as_child_field_manager().map(|m| m.get_managed_fields());
            drop(f);
            if let Some(children) = children {
                states.extend(Self::get_field_states(&children));
            }
            if let Some(managed) = managed {
                states.extend(Self::get_managed_field_states(&managed));
            }
        }
        states
    }
}
