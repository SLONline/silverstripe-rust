//! `Embed\Detectors\Redirect`: the URL of a `<meta http-equiv="refresh" content="…;url=…">`

use std::sync::OnceLock;

use regex::Regex;

use crate::extractor::Extractor;
use crate::http::uri::Uri;

/// Detects the redirect URI (`Redirect::detect()`).
pub fn detect(extractor: &Extractor) -> Option<Uri> {
    let value = extractor.get_document().select("meta", &[("http-equiv", "refresh")]).str(Some("content"))?;
    static R: OnceLock<Regex> = OnceLock::new();
    let m = R.get_or_init(|| Regex::new(r"(?i)url=(.+)$").unwrap()).captures(&value)?;
    extractor.resolve_uri(m[1].trim_matches(|c| c == '\'' || c == '"'))
}
