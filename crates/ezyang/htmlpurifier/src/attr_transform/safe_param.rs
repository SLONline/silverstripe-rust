//! `HTMLPurifier_AttrTransform_SafeParam`: validates name/value pairs in param tags to be used in safe
//! objects. This will only allow name values it recognizes, and pre-fill certain attributes with required
//! values.
//!
//! This class only supports Flash. In the future, Quicktime support may be added.
//!
//! This class expects an injector to add the necessary parameters tags.

use crate::attr_def::r#enum::Enum;
use crate::attr_def::uri::URI;
use crate::attr_transform::{value_str, AttrTransform, ATTR_FALSE, ATTR_NULL};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrTransform_SafeParam`
#[derive(Clone)]
pub struct SafeParam {
    uri: URI,
    /// the wmode validator
    pub wmode: Enum,
}

impl Default for SafeParam {
    fn default() -> Self {
        SafeParam::new()
    }
}

impl SafeParam {
    /// `$name`
    pub const NAME: &'static str = "SafeParam";
    /// `new HTMLPurifier_AttrTransform_SafeParam()`
    pub fn new() -> Self {
        SafeParam { uri: URI::new(true), wmode: Enum::new(["window", "opaque", "transparent"], false) } // embedded
    }
}

impl AttrTransform for SafeParam {
    fn transform(&self, mut attr: PArray<String>, config: &Config, context: &Context) -> PArray<String> {
        // If we add support for other objects, we'll need to alter the transforms.
        let name = attr.get_s("name").map(|s| value_str(s).to_string()).unwrap_or_default();
        let value = attr.get_s("value").map(|s| value_str(s).to_string()).unwrap_or_default();
        match name.as_str() {
            // application/x-shockwave-flash
            // Keep this synchronized with Injector/SafeObject.php
            "allowScriptAccess" => attr.set("value", "never".to_string()),
            "allowNetworking" => attr.set("value", "internal".to_string()),
            "allowFullScreen" => {
                if config.get_bool("HTML.FlashAllowFullScreen") {
                    attr.set("value", if php::loose_eq_str(&value, "true") { "true" } else { "false" }.to_string());
                } else {
                    attr.set("value", "false".to_string());
                }
            }
            "wmode" => attr.set("value", self.wmode.validate_enum(&value).unwrap_or_else(|| ATTR_FALSE.to_string())),
            "movie" | "src" => {
                attr.set("name", "movie".to_string());
                attr.set("value", self.uri.validate_uri(&value, config, context).unwrap_or_else(|| ATTR_FALSE.to_string()));
            }
            "flashvars" => {
                // we're going to allow arbitrary inputs to the SWF, on the reasoning that it could only hack
                // the SWF, not us.
            }
            // add other cases to support other param name/value pairs
            _ => {
                attr.set("name", ATTR_NULL.to_string());
                attr.set("value", ATTR_NULL.to_string());
            }
        }
        attr
    }
}
