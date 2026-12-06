//! GridFieldDetailForm (framework/src/Forms/GridField/GridFieldDetailForm.php) – the `item/<ID>`
//! URL handler. The request handling (handleItem()) is done by the admin controller that knows the
//! records; the item request itself is GridFieldDetailForm_ItemRequest.

use std::any::Any;

use super::grid_field::GridFieldComponent;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldDetailForm`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldDetailForm";

/// `GridFieldDetailForm`: the `item/<ID>` handler settings.
pub struct GridFieldDetailForm {
    /// showPagination (GridFieldDetailForm_ItemRequest.formActions.showPagination)
    pub show_pagination: Option<bool>,
    /// showAdd (GridFieldDetailForm_ItemRequest.formActions.showAdd)
    pub show_add: Option<bool>,
}

/// GridFieldDetailForm_ItemRequest.formActions (framework/_config/buttons.yml)
const FORM_ACTIONS_SHOW_PAGINATION: bool = true;
const FORM_ACTIONS_SHOW_ADD: bool = true;

impl GridFieldDetailForm {
    /// GridFieldDetailForm::__construct($name = null, $showPagination = null, $showAdd = null)
    pub fn new(show_pagination: Option<bool>, show_add: Option<bool>) -> GridFieldDetailForm {
        GridFieldDetailForm { show_pagination, show_add }
    }

    /// getShowPagination()
    pub fn get_show_pagination(&self) -> bool {
        self.show_pagination.unwrap_or(FORM_ACTIONS_SHOW_PAGINATION)
    }

    /// getShowAdd()
    pub fn get_show_add(&self) -> bool {
        self.show_add.unwrap_or(FORM_ACTIONS_SHOW_ADD)
    }
}

impl Default for GridFieldDetailForm {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl GridFieldComponent for GridFieldDetailForm {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
