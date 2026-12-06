//! `SilverStripe\Forms\PopoverField` – a FieldGroup shown as a popover menu (React PopoverField), e.g. the
//! "Other actions" menu of the file edit form.

use std::rc::Weak;

use super::composite_field::{self, CompositeField, COMPOSITE_FIELD};
use super::field_group::{FieldGroup, FIELD_GROUP};
use super::form::Form;
use super::form_field::{self, FieldRc, FormFieldTrait};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\PopoverField`.
pub const POPOVER_FIELD: &str = "SilverStripe\\Forms\\PopoverField";
const ANCESTRY: &[&str] = &[POPOVER_FIELD, FIELD_GROUP, COMPOSITE_FIELD, form_field::FORM_FIELD];

/// `PopoverField`: a FieldGroup shown as a popover menu (React PopoverField).
#[derive(Clone)]
pub struct PopoverField {
    /// The parent class part (`FieldGroup`); PHP inheritance is modelled by embedding.
    pub field_group: FieldGroup,
    /// `$popoverTitle` (cast HTMLText)
    pub popover_title: Option<String>,
    /// `$placement`
    pub placement: &'static str,
    /// `$buttonTooltip`
    pub button_tooltip: Option<String>,
}

impl PopoverField {
    /// PopoverField::create($children): FieldGroup::__construct() with the fields
    pub fn new(fields: Vec<FieldRc>) -> PopoverField {
        let mut field_group = FieldGroup::new(None, fields);
        field_group.composite_field.form_field.schema_component = Some("PopoverField".into());
        PopoverField { field_group, popover_title: None, placement: "bottom", button_tooltip: None }
    }

    /// PopoverField::setPlacement(): top, right, bottom or left (another value is an InvalidArgumentException)
    pub fn set_placement(&mut self, placement: &'static str) -> Result<(), String> {
        if !["top", "right", "bottom", "left"].contains(&placement) {
            return Err("Invalid placement value. Valid: top, left, bottom, right".into());
        }
        self.placement = placement;
        Ok(())
    }

    fn composite(&self) -> &CompositeField {
        &self.field_group.composite_field
    }
}

impl FormFieldTrait for PopoverField {
    crate::form_field_boilerplate!(field_group.composite_field.form_field);
    crate::form_field_clone!();
    fn perform_readonly_transformation(&self) -> FieldRc {
        composite_field::perform_readonly_transformation(self)
    }
    fn perform_disabled_transformation(&self) -> FieldRc {
        composite_field::perform_disabled_transformation(self)
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn after_construct(&self) -> fn(&FieldRc) {
        composite_field::after_construct
    }
    fn as_composite(&self) -> Option<&CompositeField> {
        Some(self.composite())
    }
    fn as_composite_mut(&mut self) -> Option<&mut CompositeField> {
        Some(&mut self.field_group.composite_field)
    }
    fn get_name(&self) -> String {
        self.field_group.get_name()
    }
    fn extra_class(&self) -> String {
        composite_field::extra_class(self)
    }
    fn get_attributes(&self) -> PhpValue {
        composite_field::get_attributes(self)
    }
    fn is_composite(&self) -> bool {
        true
    }
    fn has_data(&self) -> bool {
        false
    }
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        composite_field::set_form_children(&mut self.field_group.composite_field, form)
    }
    fn set_disabled(&mut self, disabled: bool) {
        composite_field::set_disabled(&mut self.field_group.composite_field, disabled)
    }
    fn set_readonly(&mut self, readonly: bool) {
        composite_field::set_readonly(&mut self.field_group.composite_field, readonly)
    }
    fn message_text(&self) -> String {
        self.field_group.message_text()
    }
    fn message_type(&self) -> String {
        self.field_group.message_type()
    }
    fn get_value_for_validation(&self) -> PhpValue {
        PhpValue::Null
    }
    /// PopoverField::getSchemaDataDefaults(); `$inputType` is null
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut schema = composite_field::get_schema_data_defaults(self);
        schema.set("type", PhpValue::Null);
        let mut data = schema.get("data").cloned().unwrap_or_else(PhpValue::arr);
        data.set("popoverTitle", self.popover_title.clone().into());
        data.set("placement", PhpValue::str(self.placement));
        data.set("buttonTooltip", self.button_tooltip.clone().into());
        schema.set("data", data);
        schema
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        self.field_group.get_schema_state_defaults()
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "popovertitle" | "getpopovertitle" => Some(self.popover_title.as_deref().map(Value::html).unwrap_or(Value::Null)),
            "placement" | "getplacement" => Some(Value::text(self.placement)),
            "buttontooltip" | "getbuttontooltip" => Some(self.button_tooltip.as_deref().map(Value::text).unwrap_or(Value::Null)),
            _ => self.field_group.lookup(name, args, r),
        }
    }
}
