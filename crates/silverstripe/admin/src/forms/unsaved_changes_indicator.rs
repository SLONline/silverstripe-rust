//! `SilverStripe\Admin\Forms\UnsavedChangesIndicator` – the placeholder of the React indicator of unsaved
//! changes in the form actions.

use framework::forms::dataless_field::{self, DatalessField};
use framework::forms::form_field::{self, FieldRc, FormFieldTrait, Props};
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;

/// The PHP class name of UnsavedChangesIndicator.
pub const CLASS: &str = "SilverStripe\\Admin\\Forms\\UnsavedChangesIndicator";
const ANCESTRY: &[&str] = &[CLASS, dataless_field::DATALESS_FIELD, form_field::FORM_FIELD];

/// UnsavedChangesIndicator.minutes
pub const MINUTES: (i64, i64) = (5, 10);

/// `SilverStripe\Admin\Forms\UnsavedChangesIndicator`
#[derive(Clone)]
pub struct UnsavedChangesIndicator {
    /// The DatalessField base.
    pub dataless_field: DatalessField,
}

impl UnsavedChangesIndicator {
    /// UnsavedChangesIndicator::__construct(): the field must be named 'UnsavedChangesIndicator'
    pub fn new() -> UnsavedChangesIndicator {
        let mut dataless_field = DatalessField::parent("UnsavedChangesIndicator", None);
        dataless_field.form_field.schema_component = Some("UnsavedChangesIndicator".into());
        UnsavedChangesIndicator { dataless_field }
    }
}

impl Default for UnsavedChangesIndicator {
    fn default() -> Self {
        Self::new()
    }
}

impl FormFieldTrait for UnsavedChangesIndicator {
    framework::form_field_boilerplate!(dataless_field.form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        form_field::clone_readonly(self)
    }
    fn has_data(&self) -> bool {
        false
    }
    fn type_(&self) -> Option<String> {
        dataless_field::type_()
    }
    /// UnsavedChangesIndicator::getSchemaDataDefaults(): the minutes for the React component (next to `data`)
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut schema = form_field::get_schema_data_defaults(self);
        let mut minutes = PhpValue::arr();
        minutes.set("notice", PhpValue::Int(MINUTES.0));
        minutes.set("warning", PhpValue::Int(MINUTES.1));
        schema.set("minutes", minutes);
        schema
    }
    /// UnsavedChangesIndicator::getAttributes(): `data-minutes` for the entwine initialisation
    fn get_attributes(&self) -> PhpValue {
        let mut a = dataless_field::get_attributes(self);
        a.set("data-minutes", PhpValue::Str(format!("{{\"notice\":{},\"warning\":{}}}", MINUTES.0, MINUTES.1)));
        a
    }
    /// DatalessField::FieldHolder()
    fn field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
    fn small_field_holder(&self, r: &Renderer, props: Props) -> String {
        self.field(r, props)
    }
}
