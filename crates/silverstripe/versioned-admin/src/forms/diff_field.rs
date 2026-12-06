//! `SilverStripe\VersionedAdmin\Forms\DiffField` – a readonly field showing the difference between two versions
//! of a field's value

use framework::forms::form_field::{FieldRc, FormFieldTrait};
use framework::forms::html_editor::html_editor_field_readonly::HTML_EDITOR_FIELD_READONLY;
use framework::forms::html_readonly_field::{self, HTMLReadonlyField, HTML_READONLY_FIELD};
use framework::forms::readonly_field::{self, READONLY_FIELD};
use framework::forms::form_field::FORM_FIELD;
use framework::php_serialize::PhpValue;
use framework::view::parsers::html_diff;
use framework::view::render::Renderer;
use framework::view::value::Value;

/// The PHP class name of DiffField.
pub const DIFF_FIELD: &str = "SilverStripe\\VersionedAdmin\\Forms\\DiffField";
const ANCESTRY: &[&str] = &[DIFF_FIELD, HTML_READONLY_FIELD, READONLY_FIELD, FORM_FIELD];

/// `DiffField`: a readonly field showing the HTML diff of the field's value against the comparison field.
#[derive(Clone)]
pub struct DiffField {
    /// The HTMLReadonlyField this field extends.
    pub html_readonly_field: HTMLReadonlyField,
    /// the field of the newer version (setComparisonField(), also the failover)
    comparison_field: Option<FieldRc>,
}

impl DiffField {
    /// `DiffField::create($name)`.
    pub fn new(name: &str) -> DiffField {
        DiffField { html_readonly_field: HTMLReadonlyField::new(name, None, PhpValue::Null), comparison_field: None }
    }

    /// setComparisonField()
    pub fn set_comparison_field(&mut self, field: FieldRc) {
        self.comparison_field = Some(field);
    }

    fn comparison_field(&self) -> &FieldRc {
        self.comparison_field.as_ref().expect("DiffField without a comparison field")
    }

    /// getOutdatedField(): a copy of the comparison field with this field's (older) value
    fn outdated_field(&self) -> FieldRc {
        let field = self.comparison_field().borrow().clone_field();
        field.borrow_mut().set_value(self.base().value.clone());
        field
    }
}

impl FormFieldTrait for DiffField {
    framework::form_field_boilerplate!(html_readonly_field.readonly_field.form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field(&self, r: &Renderer, _props: framework::forms::form_field::Props) -> String {
        html_readonly_field::field(self, r)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        self.clone_field()
    }
    fn type_(&self) -> Option<String> {
        Some("readonly".into())
    }

    /// getFormattedValue(): HtmlDiff::compareHtml() of the old and the new formatted value
    fn get_formatted_value(&self) -> PhpValue {
        let mut old_value = self.outdated_field().borrow().get_formatted_value().to_php_string();
        let mut new_value = self.comparison_field().borrow().get_formatted_value().to_php_string();
        // Escape content from everything except HTMLEditorFields
        let mut escape = !self.comparison_field().borrow().is_a(HTML_EDITOR_FIELD_READONLY);
        // Ensure that the empty placeholder value is not escaped
        let empty_placeholder = readonly_field::get_formatted_value(&framework::forms::readonly_field::ReadonlyField::new("na", None, PhpValue::Null), None).to_php_string();
        if old_value == new_value && new_value == empty_placeholder {
            // if both the old and new values are empty, let the surrounding <i> tags render as HTML
            escape = false;
        } else if old_value == empty_placeholder {
            // if either value is the empty placeholder, strip the surrounding <i> tags and escape it
            old_value = strip_tags(&empty_placeholder);
        } else if new_value == empty_placeholder {
            new_value = strip_tags(&empty_placeholder);
        }
        PhpValue::Str(html_diff::compare_html(&old_value, &new_value, escape))
    }

    /// getSchemaDataDefaults(): the comparison field's, overridden by HTMLReadonlyField's
    fn get_schema_data_defaults(&self) -> PhpValue {
        let own = framework::forms::form_field::get_schema_data_defaults(self);
        self.comparison_field().borrow().get_schema_data_defaults().merge(&own)
    }

    /// getSchemaStateDefaults(): the formatted diff as the value, the two values as `data.diff`
    fn get_schema_state_defaults(&self) -> PhpValue {
        let from_value = self.outdated_field().borrow().get_formatted_value();
        let to_value = self.comparison_field().borrow().get_formatted_value();
        let to_state = self.comparison_field().borrow().get_schema_state_defaults();
        let mut state = to_state
            .merge(&readonly_field::get_schema_state_defaults(self))
            .merge(&PhpValue::assoc(vec![("value", self.get_formatted_value())]));
        let mut data = state.get("data").cloned().filter(|d| matches!(d, PhpValue::Array(_))).unwrap_or_else(PhpValue::arr);
        data.set("diff", PhpValue::assoc(vec![("from", from_value), ("to", to_value)]));
        state.set("data", data);
        state
    }

    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        html_readonly_field::lookup(self, &self.html_readonly_field.readonly_field, name, args, r)
    }
}

/// strip_tags() of the placeholder (no attributes or comments in it)
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}
