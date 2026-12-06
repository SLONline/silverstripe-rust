//! GridFieldLazyLoader (framework/src/Forms/GridField/GridFieldLazyLoader.php) – a GridField in a TabSet
//! renders without its records; the client loads them (`X-Pjax: CurrentField`) when its tab is shown.

use std::any::Any;

use crate::view::render::Renderer;

use super::grid_field::{GridField, GridFieldComponent, GridFieldList};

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
    fn manipulate(&self, gf: &GridField, list: GridFieldList, _r: &Renderer) -> GridFieldList {
        if Self::is_lazy(gf) {
            match list {
                // `$dataList->byIDs([-1])`
                GridFieldList::DataList(l, record) => GridFieldList::DataList(l.by_ids(&[-1]), record),
                GridFieldList::ArrayList(_) => GridFieldList::ArrayList(vec![]),
            }
        } else {
            list
        }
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
