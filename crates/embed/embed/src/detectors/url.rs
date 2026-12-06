//! `Embed\Detectors\Url`: the oEmbed url or web_page, else the extractor's URI

use crate::extractor::Extractor;
use crate::http::uri::Uri;
use crate::http::HttpError;

/// Detects the canonical URL (`Url::detect()`).
pub fn detect(extractor: &Extractor) -> Result<Uri, HttpError> {
    if let Some(r) = extractor.oembed_url("url")? {
        return Ok(r);
    }
    if let Some(r) = extractor.oembed_url("web_page")? {
        return Ok(r);
    }
    Ok(extractor.get_uri().clone())
}
