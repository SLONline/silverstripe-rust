//! `Embed\Detectors\Code` (and the Youtube adapter's Code): the oEmbed html (or photo), the
//! Open Graph video, the Twitter player, else a tag for a media response

use std::sync::OnceLock;

use regex::Regex;

use crate::embed_code::EmbedCode;
use crate::extractor::{Adapter, Extractor};
use crate::functions::{html, html_entity_decode, Attr};
use crate::http::uri::parse_str;
use crate::http::HttpError;
use crate::json::Json;

const HLS_TYPES: [&str; 2] = ["application/x-mpegurl", "application/vnd.apple.mpegurl"];

/// Detects the embed code (`Code::detect()`).
pub fn detect(extractor: &Extractor) -> Result<Option<EmbedCode>, HttpError> {
    let code = detect_base(extractor)?;
    if extractor.adapter != Adapter::Youtube {
        return Ok(code);
    }
    let Some(code) = code else { return Ok(None) };
    let mut times: Vec<(&str, i64)> = vec![];
    if let Some(t) = detect_time(extractor, &["start", "t"]) {
        times.push(("start", t));
    }
    if let Some(t) = detect_time(extractor, &["end"]) {
        times.push(("end", t));
    }
    if times.is_empty() {
        return Ok(Some(code));
    }
    Ok(Some(with_times(code, &times)))
}

fn detect_base(extractor: &Extractor) -> Result<Option<EmbedCode>, HttpError> {
    if let Some(r) = detect_from_embed(extractor)? {
        return Ok(Some(r));
    }
    if let Some(r) = detect_from_open_graph(extractor) {
        return Ok(Some(r));
    }
    if let Some(r) = detect_from_twitter(extractor) {
        return Ok(Some(r));
    }
    Ok(detect_from_content_type(extractor))
}

fn detect_from_embed(extractor: &Extractor) -> Result<Option<EmbedCode>, HttpError> {
    let Some(html_code) = extractor.oembed_html("html")? else {
        return detect_from_oembed_photo(extractor);
    };
    if extractor.get_setting("mastodon:iframe") == Some(&Json::Bool(true)) {
        if let Some(iframe) = detect_mastodon_iframe(extractor, &html_code, extractor.oembed_int("width")?) {
            return Ok(Some(iframe));
        }
    }
    Ok(Some(EmbedCode::new(html_code, extractor.oembed_int("width")?, extractor.oembed_int("height")?)))
}

fn detect_mastodon_iframe(extractor: &Extractor, html_code: &str, width: Option<i64>) -> Option<EmbedCode> {
    static TAG: OnceLock<Regex> = OnceLock::new();
    static SRC: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new(r#"(?i)<blockquote\b[^>]*\bclass="[^"]*\bmastodon-embed\b[^"]*"[^>]*>"#).unwrap()).find(html_code)?;
    let m = SRC.get_or_init(|| Regex::new(r#"(?i)\bdata-embed-url="([^"]+)""#).unwrap()).captures(tag.as_str())?;
    let src = html_entity_decode(&m[1]);
    let parts = crate::http::uri::Uri::parse(&src).ok()?;
    if parts.get_scheme() != "https"
        || parts.get_host().is_empty()
        || parts.get_host().to_lowercase() != extractor.get_uri().get_host().to_lowercase()
        || !parts.get_path().ends_with("/embed")
    {
        return None;
    }
    let width = width.filter(|w| *w > 0).unwrap_or(400);
    let code = html(
        "iframe",
        &[
            ("src", Attr::Str(src)),
            ("class", "mastodon-embed".into()),
            ("style", "max-width: 100%; border: 0".into()),
            ("width", Attr::Int(width)),
            ("sandbox", "allow-scripts allow-same-origin allow-popups allow-popups-to-escape-sandbox".into()),
            ("allowfullscreen", "allowfullscreen".into()),
            ("loading", "lazy".into()),
        ],
        None,
    );
    Some(EmbedCode::new(code, Some(width), None))
}

fn detect_from_oembed_photo(extractor: &Extractor) -> Result<Option<EmbedCode>, HttpError> {
    if extractor.oembed_str("type")?.as_deref() != Some("photo") {
        return Ok(None);
    }
    let Some(url) = extractor.oembed_url("url")? else { return Ok(None) };
    let width = extractor.oembed_int("width")?;
    let height = extractor.oembed_int("height")?;
    let code = html("img", &[("src", Attr::Str(url.to_string())), ("alt", extractor.oembed_str("title")?.into()), ("width", width.into()), ("height", height.into())], None);
    Ok(Some(EmbedCode::new(code, width, height)))
}

/// pathinfo($path, PATHINFO_EXTENSION)
fn extension(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or("");
    file.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default()
}

fn detect_from_open_graph(extractor: &Extractor) -> Option<EmbedCode> {
    let url = extractor.metas_url(&["og:video:secure_url", "og:video:url", "og:video"])?;
    let mut ty = Some(extension(url.get_path()));
    if ty.as_deref() == Some("") {
        ty = extractor.metas_str(&["og:video_type"]);
    }
    // HLS playlists cannot be used as an iframe src
    let declared = extractor.metas_str(&["og:video:type"]).unwrap_or_default().to_lowercase();
    let lower = ty.as_deref().map(str::to_lowercase);
    if lower.as_deref() == Some("m3u8") || HLS_TYPES.contains(&declared.as_str()) {
        return None;
    }
    let width = extractor.metas_int(&["twitter:player:width"]);
    let height = extractor.metas_int(&["twitter:player:height"]);
    let code = match lower.as_deref() {
        Some("swf" | "application/x-shockwave-flash") => return None,
        Some("application/x-mpegurl" | "application/vnd.apple.mpegurl") => return None,
        Some("mp4" | "ogg" | "ogv" | "webm" | "application/mp4" | "video/mp4" | "video/ogg" | "video/ogv" | "video/webm") => {
            html("video", &[("src", Attr::Str(url.to_string())), ("width", width.into()), ("height", height.into())], None)
        }
        _ => html(
            "iframe",
            &[
                ("src", Attr::Str(url.to_string())),
                ("frameborder", Attr::Int(0)),
                ("width", width.into()),
                ("height", height.into()),
                ("allowTransparency", "true".into()),
            ],
            None,
        ),
    };
    Some(EmbedCode::new(code, width, height))
}

fn detect_from_twitter(extractor: &Extractor) -> Option<EmbedCode> {
    let url = extractor.metas_url(&["twitter:player"])?;
    let width = extractor.metas_int(&["twitter:player:width"]);
    let height = extractor.metas_int(&["twitter:player:height"]);
    let code = html(
        "iframe",
        &[
            ("src", Attr::Str(url.to_string())),
            ("frameborder", Attr::Int(0)),
            ("width", width.into()),
            ("height", height.into()),
            ("allowTransparency", "true".into()),
        ],
        None,
    );
    Some(EmbedCode::new(code, width, height))
}

fn detect_from_content_type(extractor: &Extractor) -> Option<EmbedCode> {
    let response = extractor.get_response();
    if !response.has_header("content-type") {
        return None;
    }
    let content_type = response.get_header("content-type")[0].to_string();
    let lower = content_type.to_lowercase();
    if lower.contains("text") || lower.contains("html") || lower.contains("json") {
        return None;
    }
    let url = extractor.get_uri().to_string();
    let code = if content_type.starts_with("video/") || content_type == "application/mp4" {
        html("video", &[("src", Attr::Str(url)), ("controls", Attr::Bool(true))], None)
    } else if content_type.starts_with("audio/") {
        html("audio", &[("src", Attr::Str(url)), ("controls", Attr::Bool(true))], None)
    } else if content_type.starts_with("image/") {
        html("img", &[("src", Attr::Str(url))], None)
    } else {
        return None;
    };
    Some(EmbedCode::new(code, None, None))
}

/// Youtube Code::detectTime(): the start / end of the request or page URL query
fn detect_time(extractor: &Extractor, names: &[&str]) -> Option<i64> {
    for uri in [extractor.get_request().get_uri(), extractor.get_uri()] {
        let query = parse_str(uri.get_query());
        for name in names {
            if let Some((_, v)) = query.iter().find(|(k, _)| k == name) {
                if let Some(t) = parse_time(v) {
                    return Some(t);
                }
            }
        }
    }
    None
}

/// Youtube Code::parseTime(): seconds, or 1h2m3s
pub fn parse_time(time: &str) -> Option<i64> {
    static R: OnceLock<Regex> = OnceLock::new();
    let seconds = if !time.is_empty() && time.bytes().all(|c| c.is_ascii_digit()) {
        time.parse::<i64>().unwrap_or(i64::MAX)
    } else if !time.is_empty() {
        let m = R.get_or_init(|| Regex::new(r"^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?$").unwrap()).captures(time)?;
        let n = |i: usize| m.get(i).and_then(|x| x.as_str().parse::<i64>().ok()).unwrap_or(0);
        n(1) * 3600 + n(2) * 60 + n(3)
    } else {
        return None;
    };
    (seconds > 0).then_some(seconds)
}

/// Youtube Code::withTimes(): the times on the first youtube embed iframe src
fn with_times(code: EmbedCode, times: &[(&str, i64)]) -> EmbedCode {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| Regex::new(r#"(?i)(<iframe\b[^>]*?\bsrc=")(https://www\.youtube(?:-nocookie)?\.com/embed/[^"]*)(")"#).unwrap());
    let html_code = re
        .replacen(&code.html, 1, |m: &regex::Captures| {
            let mut src = m[2].to_string();
            for (name, value) in times {
                if Regex::new(&format!("[?&](?:amp;)?{name}=")).unwrap().is_match(&src) {
                    continue;
                }
                src.push(if src.contains('?') { '&' } else { '?' });
                src.push_str(&format!("{name}={value}"));
            }
            format!("{}{}{}", &m[1], src, &m[3])
        })
        .into_owned();
    if html_code == code.html {
        return code;
    }
    EmbedCode::new(html_code, code.width, code.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_times() {
        assert_eq!(parse_time("90"), Some(90));
        assert_eq!(parse_time("1m30s"), Some(90));
        assert_eq!(parse_time("0"), None);
        assert_eq!(parse_time("x"), None);
        let c = EmbedCode::new("<iframe width=\"200\" src=\"https://www.youtube.com/embed/abc?feature=oembed\"></iframe>".into(), Some(200), Some(113));
        assert_eq!(with_times(c, &[("start", 90)]).html, "<iframe width=\"200\" src=\"https://www.youtube.com/embed/abc?feature=oembed&start=90\"></iframe>");
    }
}
