//! `HTMLPurifier_HTMLModule_Image`: XHTML 1.1 Image Module provides basic image embedding.
//!
//! Note: there is no way to require the alt attribute; an img without an alt is given one by the
//! ImgRequired transformation.

use std::rc::Rc;

use crate::attr_def::uri::URI;
use crate::attr_transform::img_required::ImgRequired;
use crate::attr_transform::AttrTransformRef;
use crate::config::Config;
use crate::element_def::AttrSpec;
use crate::html_module::{HTMLModule, HTMLModuleBase};
use crate::php::PArray;

/// `HTMLPurifier_HTMLModule_Image`
pub struct Image {
    base: HTMLModuleBase,
}

impl Image {
    /// `new HTMLPurifier_HTMLModule_Image()`
    pub fn new() -> Self {
        Image { base: HTMLModuleBase::named("Image") }
    }
}

impl Default for Image {
    fn default() -> Self {
        Self::new()
    }
}

impl HTMLModule for Image {
    crate::html_module_common!();
    fn setup(&mut self, config: &Config) {
        let max = config.get("HTML.MaxImgLength");
        let max_s = max.to_php_string();
        let mut attr = PArray::new();
        attr.set("alt*", AttrSpec::t("Text"));
        // According to the spec, it's Length, but percents can be abused, so we allow only Pixels.
        attr.set("height", AttrSpec::Type(format!("Pixels#{max_s}")));
        attr.set("width", AttrSpec::Type(format!("Pixels#{max_s}")));
        attr.set("longdesc", AttrSpec::t("URI"));
        attr.set("src*", AttrSpec::Def(Rc::new(URI::new(true)))); // embedded
        let img = self.base.add_element("img", Some("Inline"), "Empty".into(), &["Common"], attr);
        if max.is_null() || config.get_bool("HTML.Trusted") {
            img.attr.set("height", AttrSpec::t("Length"));
            img.attr.set("width", AttrSpec::t("Length"));
        }
        // kind of strange, but splitting things up would be inefficient
        let t: AttrTransformRef = Rc::new(ImgRequired);
        img.attr_transform_post.push(t.clone());
        img.attr_transform_pre.push(t);
    }
}
