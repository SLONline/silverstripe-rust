//! `HTMLPurifier_HTMLModule_Tables`: XHTML 1.1 Tables Module, fully defines accessible table elements.

use std::rc::Rc;

use crate::child_def::table::Table;
use crate::config::Config;
use crate::html_module::{attrs, Contents, HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Tables`
pub struct Tables {
    base: HTMLModuleBase,
}

impl Tables {
    /// `new HTMLPurifier_HTMLModule_Tables()`
    pub fn new() -> Self {
        Tables { base: HTMLModuleBase::named("Tables") }
    }
}

impl Default for Tables {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Tables {
    crate::html_module_common!();
    fn setup(&mut self, _config: &Config) {
        let b = &mut self.base;
        b.add_element("caption", None, "Inline".into(), &["Common"], PArray::new());
        b.add_element(
            "table",
            Some("Block"),
            Contents::Def(Rc::new(Table::new())),
            &["Common"],
            attrs(&[
                ("border", "Pixels"),
                ("cellpadding", "Length"),
                ("cellspacing", "Length"),
                ("frame", "Enum#void,above,below,hsides,lhs,rhs,vsides,box,border"),
                ("rules", "Enum#none,groups,rows,cols,all"),
                ("summary", "Text"),
                ("width", "Length"),
            ]),
        );
        // common attributes
        let cell_align = attrs(&[
            ("align", "Enum#left,center,right,justify,char"),
            ("charoff", "Length"),
            ("valign", "Enum#top,middle,bottom,baseline"),
        ]);
        let cell_t = attrs(&[
            ("abbr", "Text"),
            ("colspan", "Number"),
            ("rowspan", "Number"),
            // Apparently, as of HTML5 this attribute only applies to 'th' elements.
            ("scope", "Enum#row,col,rowgroup,colgroup"),
        ])
        .merge(&cell_align);
        b.add_element("td", None, "Flow".into(), &["Common"], cell_t.clone());
        b.add_element("th", None, "Flow".into(), &["Common"], cell_t);
        b.add_element("tr", None, "Required: td | th".into(), &["Common"], cell_align.clone());
        let cell_col = attrs(&[("span", "Number"), ("width", "MultiLength")]).merge(&cell_align);
        b.add_element("col", None, "Empty".into(), &["Common"], cell_col.clone());
        b.add_element("colgroup", None, "Optional: col".into(), &["Common"], cell_col);
        b.add_element("tbody", None, "Required: tr".into(), &["Common"], cell_align.clone());
        b.add_element("thead", None, "Required: tr".into(), &["Common"], cell_align.clone());
        b.add_element("tfoot", None, "Required: tr".into(), &["Common"], cell_align);
    }
}
