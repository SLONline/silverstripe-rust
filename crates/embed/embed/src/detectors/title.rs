//! `Embed\Detectors\Title`: oEmbed title, the title metas, else `<head><title>`

use crate::extractor::Extractor;
use crate::http::HttpError;

/// Detects the title (`Title::detect()`).
pub fn detect(extractor: &Extractor) -> Result<Option<String>, HttpError> {
    if let Some(r) = extractor.oembed_str("title")?.filter(|r| !r.trim().is_empty()) {
        return Ok(Some(r));
    }
    let metas = ["og:title", "twitter:title", "lp:title", "dcterms.title", "article:title", "headline", "article.headline", "parsely-title"];
    if let Some(r) = extractor.metas_str(&metas).filter(|r| !r.trim().is_empty()) {
        return Ok(Some(r));
    }
    Ok(extractor.get_document().select_head_title().str(None))
}
