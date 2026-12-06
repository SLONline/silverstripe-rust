//! `SilverStripe\Forms\FormTemplateHelper` – HTML ids of forms and fields.

use super::form::Form;
use super::form_field::FormFieldTrait;
use crate::core::convert::raw2htmlid;

/// `SilverStripe\Forms\FormTemplateHelper`: the HTML ids of forms and fields.
pub struct FormTemplateHelper;

impl FormTemplateHelper {
    /// FormTemplateHelper::generateFormID()
    pub fn generate_form_id(form: &Form) -> String {
        if let Some(id) = form.get_html_id().filter(|i| !i.is_empty() && i != "0") {
            return raw2htmlid(&id);
        }
        let short_name = form.short_class_name();
        let name = form.get_name().replace(['.', '/'], "");
        raw2htmlid(&format!("{short_name}_{name}"))
    }

    /// FormTemplateHelper::generateFieldHolderID()
    pub fn generate_field_holder_id(field: &dyn FormFieldTrait) -> String {
        format!("{}_Holder", Self::generate_field_id(field))
    }

    /// FormTemplateHelper::generateFieldID()
    pub fn generate_field_id(field: &dyn FormFieldTrait) -> String {
        let name = field.get_name().replace('.', "_");
        match field.base().get_form() {
            Some(form) => format!("{}_{}", Self::generate_form_id(&form), raw2htmlid(&name)),
            None => raw2htmlid(&name),
        }
    }
}
