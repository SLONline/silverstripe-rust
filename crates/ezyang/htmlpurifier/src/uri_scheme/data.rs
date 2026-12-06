//! `HTMLPurifier_URIScheme_data`: implements data: URI for base64 encoded images supported by GD.
//!
//! PHP writes the decoded data to a temporary file and asks `exif_imagetype()` for its type; only the
//! three allowed types matter, so the signatures exif_imagetype() checks for them are tested directly.

use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};
use crate::uri::URI;
use crate::uri_scheme::{URIScheme, URISchemeBase};

/// `HTMLPurifier_URIScheme_data`
pub struct Data {
    base: URISchemeBase,
    /// The MIME types accepted.
    pub allowed_types: PArray<bool>,
}

impl Data {
    /// `new HTMLPurifier_URIScheme_data()`
    pub fn new() -> Self {
        Data {
            base: URISchemeBase { browsable: true, may_omit_host: true, ..Default::default() },
            // you better write validation code for other types if you decide to allow them
            allowed_types: PArray::lookup(["image/jpeg", "image/gif", "image/png"]),
        }
    }

    fn allowed(&self, t: &str) -> bool {
        self.allowed_types.get_s(t).copied().unwrap_or(false)
    }
}

/// `image_type_to_mime_type(exif_imagetype($file))` for the image types HTML Purifier allows; any other
/// content gives a type that is not allowed
fn sniff_mime(raw: &[u8]) -> &'static str {
    if raw.starts_with(b"GIF") {
        "image/gif"
    } else if raw.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if raw.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else {
        "application/octet-stream"
    }
}

impl URIScheme for Data {
    fn props(&self) -> &URISchemeBase {
        &self.base
    }
    fn do_validate(&self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        let result: Vec<&str> = uri.path.splitn(2, ',').collect();
        let mut is_base64 = false;
        let mut charset: Option<String> = None;
        let mut content_type: Option<String> = None;
        let data: String;
        if result.len() == 2 {
            let metadata = result[0];
            data = result[1].to_string();
            // do some legwork on the metadata
            let mut metas: std::collections::VecDeque<&str> = metadata.split(';').collect();
            while let Some(cur) = metas.pop_front() {
                if cur == "base64" {
                    is_base64 = true;
                    break;
                }
                if php::substr(cur, 0, Some(8)) == "charset=" {
                    // doesn't match if there are arbitrary spaces, but that's fine
                    if charset.is_some() {
                        continue;
                    } // garbage
                    charset = Some(php::substr(cur, 8, None).to_string()); // not used
                } else {
                    if content_type.is_some() {
                        continue;
                    } // garbage
                    content_type = Some(cur.to_string());
                }
            }
        } else {
            data = result[0].to_string();
        }
        if let Some(ct) = &content_type {
            if !self.allowed(ct) {
                return false;
            }
        }
        let _ = charset; // charset is ignored
        let data = php::rawurldecode(&data);
        let raw_data = if is_base64 { php::base64_decode(&data) } else { data };
        if raw_data.len() < 12 {
            // error; exif_imagetype throws exception with small files, and this likely indicates a corrupt
            // URI/failed parse anyway
            return false;
        }
        let real_content_type = sniff_mime(&raw_data);
        if content_type.as_deref() != Some(real_content_type) {
            // we're nice guys; if the content type is something else we support, change it over
            if !self.allowed(real_content_type) {
                return false;
            }
            content_type = Some(real_content_type.to_string());
        }
        // ok, it's kosher, rewrite what we need
        uri.userinfo = None;
        uri.host = None;
        uri.port = None;
        uri.fragment = None;
        uri.query = None;
        uri.path = format!("{};base64,{}", content_type.unwrap_or_default(), php::base64_encode(&raw_data));
        true
    }
}
