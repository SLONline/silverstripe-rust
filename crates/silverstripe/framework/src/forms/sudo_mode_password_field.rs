//! `SilverStripe\Forms\SudoModePasswordField` – the password field of the sudo mode React component on a
//! form that is read-only until sudo mode is activated.

use std::time::{SystemTime, UNIX_EPOCH};

use super::form_field::{self, FieldRc, FormFieldTrait};
use super::password_field::{self, PasswordField};
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Forms\SudoModePasswordField`.
pub const SUDO_MODE_PASSWORD_FIELD: &str = "SilverStripe\\Forms\\SudoModePasswordField";
const ANCESTRY: &[&str] = &[SUDO_MODE_PASSWORD_FIELD, password_field::PASSWORD_FIELD, super::text_field::TEXT_FIELD, form_field::FORM_FIELD];

/// SudoModePasswordField::FIELD_NAME
pub const FIELD_NAME: &str = "SudoModePasswordField";

/// PHP uniqid()
pub fn uniqid() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{:8x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `SudoModePasswordField`: the password field of the sudo mode React component on a form that is read-only until
/// sudo mode is activated.
#[derive(Clone)]
pub struct SudoModePasswordField {
    /// The parent class part (`PasswordField`); PHP inheritance is modelled by embedding.
    pub password_field: PasswordField,
    /// `$initiallyCollapsed`: the React component starts collapsed.
    pub initially_collapsed: bool,
    /// `$forGridField`: the field belongs to a GridField.
    pub for_grid_field: bool,
    /// `$sectionTitle`: the title of the sudo mode section.
    pub section_title: String,
}

impl SudoModePasswordField {
    /// SudoModePasswordField::__construct()
    pub fn new() -> SudoModePasswordField {
        let mut password_field = PasswordField::new(&format!("{FIELD_NAME}-{}", uniqid()), None, PhpValue::str(""));
        password_field.text_field.form_field.schema_component = Some("SudoModePasswordField".into());
        let mut f = SudoModePasswordField { password_field, initially_collapsed: false, for_grid_field: false, section_title: String::new() };
        // Set title to empty string to avoid rendering a label before the react component has loaded
        f.set_title(PhpValue::str(""));
        f.base_mut().add_extra_class("SudoModePasswordField no-change-track");
        f
    }
}

impl Default for SudoModePasswordField {
    fn default() -> Self {
        Self::new()
    }
}

impl FormFieldTrait for SudoModePasswordField {
    crate::form_field_boilerplate!(password_field.text_field.form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// SudoModePasswordField::performReadonlyTransformation(): not applied
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.base().this()
    }
    /// SudoModePasswordField::extraClass()
    fn extra_class(&self) -> String {
        let mut arr = vec![form_field::extra_class(self)];
        if self.initially_collapsed {
            arr.push(format!("{FIELD_NAME}--initially-collapsed"));
        }
        arr.join(" ")
    }
    fn type_(&self) -> Option<String> {
        self.password_field.type_()
    }
    fn get_attributes(&self) -> PhpValue {
        let mut attributes = PhpValue::arr();
        if !self.password_field.allow_value_postback {
            attributes.set("value", PhpValue::Null);
        }
        attributes.set("autocomplete", PhpValue::str(if password_field::AUTOCOMPLETE { "on" } else { "off" }));
        let mut sudo = PhpValue::arr();
        sudo.set("data-initially-collapsed", PhpValue::Bool(self.initially_collapsed));
        sudo.set("data-for-gridfield", PhpValue::Bool(self.for_grid_field));
        sudo.set("data-section-title", PhpValue::str(self.section_title.as_str()));
        super::text_field::get_attributes(self, &self.password_field.text_field).merge(&attributes).merge(&sudo)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        super::text_field::get_schema_data_defaults(self, &self.password_field.text_field)
    }
    fn get_schema_validation(&self) -> PhpValue {
        super::text_field::get_schema_validation(self, &self.password_field.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<crate::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        super::text_field::validator_arg(&self.password_field.text_field, method)
    }
}
