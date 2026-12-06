//! `SilverStripe\Forms\ChildFieldManager` – a field (not a CompositeField) that manages child fields itself.
//! FieldList::getDataFields(true) and saveableFields(), FormRequestHandler::handleField() and
//! FormSchema::getFieldStates() include the managed fields.

use super::form_field::FieldRc;

/// `SilverStripe\Forms\ChildFieldManager`: a field that manages child fields without being a CompositeField.
pub trait ChildFieldManager {
    /// ChildFieldManager::isManagedField($fieldName)
    fn is_managed_field(&self, field_name: &str) -> bool;
    /// ChildFieldManager::getManagedFieldByName($fieldName)
    fn get_managed_field_by_name(&self, field_name: &str) -> Option<FieldRc>;
    /// ChildFieldManager::getManagedFields()
    fn get_managed_fields(&self) -> Vec<FieldRc>;
}

/// `is_a($field, ChildFieldManager::class) ? $field->getManagedFields() : null`
pub fn managed_fields(field: &FieldRc) -> Option<Vec<FieldRc>> {
    field.borrow().as_child_field_manager().map(|m| m.get_managed_fields())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::field_list::FieldList;
    use crate::forms::form_field::{self, FormField, FormFieldTrait};
    use crate::forms::literal_field::LiteralField;
    use crate::forms::text_field::TextField;
    use crate::php_serialize::PhpValue;

    /// a FormField that manages its fields (like admin's DependentCompositeField)
    #[derive(Clone)]
    struct Manager {
        form_field: FormField,
        managed: Vec<FieldRc>,
    }

    impl ChildFieldManager for Manager {
        fn is_managed_field(&self, field_name: &str) -> bool {
            self.managed.iter().any(|f| f.borrow().get_name() == field_name)
        }
        fn get_managed_field_by_name(&self, field_name: &str) -> Option<FieldRc> {
            self.managed.iter().find(|f| f.borrow().get_name() == field_name).cloned()
        }
        fn get_managed_fields(&self) -> Vec<FieldRc> {
            self.managed.clone()
        }
    }

    impl FormFieldTrait for Manager {
        crate::form_field_boilerplate!(form_field);
        crate::form_field_clone!();
        fn class_ancestry(&self) -> &'static [&'static str] {
            &["Manager", form_field::FORM_FIELD]
        }
        fn as_child_field_manager(&self) -> Option<&dyn ChildFieldManager> {
            Some(self)
        }
    }

    fn text(name: &str) -> FieldRc {
        form_field::rc(TextField::new(name, None, PhpValue::str(""), None))
    }

    fn names(fields: Vec<(String, FieldRc)>) -> Vec<String> {
        fields.into_iter().map(|(n, _)| n).collect()
    }

    #[test]
    fn managed_fields_in_field_list() {
        let manager = form_field::rc(Manager {
            form_field: FormField::new("Dep", None),
            managed: vec![text("A"), form_field::rc(LiteralField::new("L", "x")), text("B")],
        });
        let list = FieldList::new(vec![text("First"), manager.clone(), text("Last")]);
        assert_eq!(names(list.get_data_fields(false)), ["First", "Dep", "Last"]);
        // the literal field (no data) ends the managed fields of its manager, as in PHP
        assert_eq!(names(list.get_data_fields(true)), ["First", "Dep", "Last", "A"]);
        assert_eq!(list.data_field_names(), ["First", "Dep", "Last", "A"]);
        // saveable: the managed fields before their manager
        assert_eq!(names(list.saveable_fields()), ["First", "A", "B", "Dep", "Last"]);
        assert!(list.data_field_by_name("A").is_none());
        let data = PhpValue::assoc(vec![("A", PhpValue::str("av"))]);
        list.set_values(&data);
        assert_eq!(manager.borrow().as_child_field_manager().unwrap().get_managed_field_by_name("A").unwrap().borrow().get_value(), PhpValue::str("av"));
    }
}
