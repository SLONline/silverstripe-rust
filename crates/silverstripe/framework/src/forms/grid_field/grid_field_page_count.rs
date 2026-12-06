//! GridFieldPageCount (framework/src/Forms/GridField/GridFieldPageCount.php) – "View 1–2 of 2".

use std::any::Any;
use std::collections::HashMap;

use crate::view::render::Renderer;

use super::grid_field::{render_with, GridField, GridFieldComponent};
use super::grid_field_paginator::GridFieldPaginator;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldPageCount`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldPageCount";

/// `GridFieldPageCount`: the "View 1–N of M" text (needs a GridFieldPaginator).
pub struct GridFieldPageCount {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
}

impl GridFieldPageCount {
    /// `GridFieldPageCount::__construct($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldPageCount {
        GridFieldPageCount { target_fragment: target_fragment.to_string() }
    }
}

impl GridFieldComponent for GridFieldPageCount {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let paginator = gf.component::<GridFieldPaginator>()?;
        let p = paginator.as_any().downcast_ref::<GridFieldPaginator>()?;
        let params = p.template_parameters(gf, r)?;
        Some(vec![(self.target_fragment.clone(), render_with(r, &[CLASS], params.value(), HashMap::new()))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
