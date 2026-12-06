//! GridFieldLazyLoader (framework/src/Forms/GridField/GridFieldLazyLoader.php) – a GridField in a TabSet
//! renders without its records; the client loads them (`X-Pjax: CurrentField`) when its tab is shown.

use std::any::Any;
use std::rc::Rc;

use crate::view::render::Renderer;

use super::grid_field::{GridField, GridFieldComponent, GridRecord};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldLazyLoader`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldLazyLoader";

/// `GridFieldLazyLoader`: defers loading the records of a GridField in a TabSet.
pub struct GridFieldLazyLoader;

impl GridFieldLazyLoader {
    /// isLazy(): not the CurrentField request of the field and inside a TabSet
    fn is_lazy(gf: &GridField) -> bool {
        gf.pjax_header.as_deref() != Some("CurrentField") && gf.in_tab_set
    }
}

impl GridFieldComponent for GridFieldLazyLoader {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_data_manipulator(&self) -> bool {
        true
    }

    /// getManipulatedData(): an empty list when lazy loading (`byIDs([-1])`)
    fn manipulate(&self, gf: &GridField, list: Vec<Rc<dyn GridRecord>>, _r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
        if Self::is_lazy(gf) { vec![] } else { list }
    }

    /// getHTMLFragments(): only the extra class
    fn html_fragments(&self, gf: &GridField, _r: &Renderer) -> Option<Vec<(String, String)>> {
        gf.add_extra_class(if Self::is_lazy(gf) { "grid-field--lazy-loadable" } else { "grid-field--lazy-loaded" });
        Some(vec![])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
