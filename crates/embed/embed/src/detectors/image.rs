//! `Embed\Detectors\Image` (and the Youtube / Vimeo adapters' Image): oEmbed image or thumbnail,
//! the image metas, `<link rel="image_src">`, the JSON-LD image, else the URI of an image response

use std::sync::OnceLock;

use regex::Regex;

use crate::extractor::{Adapter, Extractor};
use crate::http::uri::Uri;
use crate::http::HttpError;

/// Detects the image URI (`Image::detect()`).
pub fn detect(extractor: &Extractor) -> Result<Option<Uri>, HttpError> {
    let image = detect_base(extractor)?;
    Ok(match extractor.adapter {
        Adapter::Youtube => youtube_max_res(extractor, image.as_ref()).or(image),
        Adapter::Vimeo => match image {
            Some(i) if i.get_host() == "i.vimeocdn.com" => Some(vimeo_full_size(&i)),
            i => i,
        },
        Adapter::Default => image,
    })
}

fn detect_base(extractor: &Extractor) -> Result<Option<Uri>, HttpError> {
    for key in ["image", "thumbnail", "thumbnail_url"] {
        if let Some(r) = extractor.oembed_url(key)? {
            return Ok(Some(r));
        }
    }
    if let Some(r) = extractor.metas_url(&["og:image", "og:image:url", "og:image:secure_url", "twitter:image", "twitter:image:src", "lp:image"]) {
        return Ok(Some(r));
    }
    if let Some(r) = extractor.get_document().link_href("image_src", &[]).and_then(|h| extractor.resolve_uri(&h)) {
        return Ok(Some(r));
    }
    if let Some(r) = extractor.linked_data_url(&["image.url"]) {
        return Ok(Some(r));
    }
    Ok(detect_from_content_type(extractor))
}

fn detect_from_content_type(extractor: &Extractor) -> Option<Uri> {
    let response = extractor.get_response();
    if !response.has_header("content-type") {
        return None;
    }
    let content_type = response.get_header("content-type")[0];
    content_type.starts_with("image/").then(|| extractor.get_uri().clone())
}

/// Youtube: the maxresdefault.jpg of the metas instead of hqdefault.jpg
fn youtube_max_res(extractor: &Extractor, image: Option<&Uri>) -> Option<Uri> {
    let image = image.filter(|i| i.get_host() == "i.ytimg.com")?;
    static R: OnceLock<Regex> = OnceLock::new();
    let m = R.get_or_init(|| Regex::new(r"^/vi/([^/]+)/hqdefault\.jpg$").unwrap()).captures(image.get_path())?;
    for key in ["og:image", "twitter:image"] {
        if let Some(url) = extractor.metas_url(&[key]) {
            if url.get_host() == "i.ytimg.com" && url.get_path() == format!("/vi/{}/maxresdefault.jpg", &m[1]) {
                return Some(url);
            }
        }
    }
    None
}

/// Vimeo Image::fullSize(): without the size suffix
pub fn vimeo_full_size(image: &Uri) -> Uri {
    static R: OnceLock<Regex> = OnceLock::new();
    match R.get_or_init(|| Regex::new(r"(?i)^(/video/[^/_]+)_\d+(?:x\d+)?(\.[a-z]+)?$").unwrap()).captures(image.get_path()) {
        Some(m) => image.with_path(&format!("{}{}", &m[1], m.get(2).map_or("", |x| x.as_str()))),
        None => image.clone(),
    }
}
