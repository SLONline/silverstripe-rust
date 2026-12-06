//! GridState_Component (framework/src/Forms/GridField/GridState_Component.php) – renders the
//! GridState hidden field into the `before` fragment.

use std::any::Any;

use crate::forms::raw2htmlid;
use crate::view::render::Renderer;

use super::grid_field::{create_tag, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridState_Component`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridState_Component";

/// `GridState_Component`: renders the GridState hidden field.
pub struct GridStateComponent;

impl GridFieldComponent for GridStateComponent {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, _r: &Renderer) -> Option<Vec<(String, String)>> {
        // GridState (a HiddenField without a form): HiddenField template
        let name = format!("{}[GridState]", gf.name);
        let input = create_tag(
            "input",
            &[
                ("type", Some("hidden".into())),
                ("name", Some(name.clone())),
                ("value", Some(gf.state_value())),
                ("class", Some("gridstate".into())),
                ("id", Some(raw2htmlid(&name))),
            ],
            "",
        );
        Some(vec![("before".into(), input.replacen('>', " />", 1))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
