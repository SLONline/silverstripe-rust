//! GridFieldImportButton (framework/src/Forms/GridField/GridFieldImportButton.php) – the "Import CSV" button
//! that opens a modal with the import form (or an iframe).

use std::any::Any;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::forms::form::Form;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};
use super::grid_field_form_action::GridFieldFormAction;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldImportButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldImportButton";

/// `GridFieldImportButton`: the "Import CSV" button and its modal.
pub struct GridFieldImportButton {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
    /// setImportForm()
    pub import_form: Option<Rc<Form>>,
    /// setModalTitle()
    pub modal_title: Option<String>,
    /// setImportIframe()
    pub import_iframe: Option<String>,
    /// getHTMLFragments() rendered the import form: Form::forTemplate() clears the form state in the session
    pub rendered: Cell<bool>,
}

impl GridFieldImportButton {
    /// `GridFieldImportButton::__construct($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldImportButton {
        GridFieldImportButton { target_fragment: target_fragment.to_string(), import_form: None, modal_title: None, import_iframe: None, rendered: Cell::new(false) }
    }
}

impl GridFieldComponent for GridFieldImportButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let modal_id = format!("{}_ImportModal", gf.id());
        // Check for form message prior to rendering form (which clears session messages)
        let has_message = self.import_form.as_ref().is_some_and(|f| !f.message.borrow().get_message().is_empty());
        // Render modal
        let form_html = self.import_form.as_ref().map(|f| {
            self.rendered.set(true);
            f.for_template(r)
        });
        let viewer = ArrayData::new([
            ("ImportModalTitle", self.modal_title.clone().map(Value::text).unwrap_or(Value::Null)),
            ("ImportModalID", Value::text(modal_id.clone())),
            ("ImportIframe", self.import_iframe.clone().map(Value::text).unwrap_or(Value::Null)),
            ("ImportForm", form_html.map(Value::html).unwrap_or(Value::Null)),
        ]);
        let modal = render_with(r, &[&format!("{CLASS}_Modal")], viewer.value(), HashMap::new());

        // Build action button
        let title = r.engine.translate("SilverStripe\\Forms\\GridField\\GridField.CSVIMPORT", "Import CSV");
        let mut button = GridFieldFormAction::new("import", &title, "import", PhpValue::Null)
            .add_extra_class("btn btn-secondary btn--icon-large action_import")
            .set_attribute("data-toggle", "modal")
            .set_attribute("aria-controls", &modal_id)
            .set_attribute("data-target", &format!("#{modal_id}"))
            .set_attribute("data-modal", &modal);
        button.icon = Some("upload".into());
        button.form_id = Some(gf.form_id.clone());
        // If form has a message, trigger it to automatically open
        if has_message {
            button = button.set_attribute("data-state", "open");
        }
        Some(vec![(self.target_fragment.clone(), button.field(gf, r))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
