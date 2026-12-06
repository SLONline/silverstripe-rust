//! `Embed\ExtractorFactory` – the extractor class of a host (the adapters), with the settings

use std::sync::Arc;

use crate::extractor::{Adapter, Extractor};
use crate::http::crawler::Crawler;
use crate::http::uri::Uri;
use crate::http::{Request, Response};
use crate::json::Json;

/// The adapters of embed/embed by host; only Youtube and Vimeo are ported, the others extract as
/// the default extractor
const ADAPTERS: &[(&str, Option<Adapter>)] = &[
    ("slides.com", None),
    ("pinterest.com", None),
    ("flickr.com", None),
    ("snipplr.com", None),
    ("play.cadenaser.com", None),
    ("ideone.com", None),
    ("gist.github.com", None),
    ("github.com", None),
    ("wikipedia.org", None),
    ("archive.org", None),
    ("facebook.com", None),
    ("instagram.com", None),
    ("imageshack.com", None),
    ("youtube.com", Some(Adapter::Youtube)),
    ("vimeo.com", Some(Adapter::Vimeo)),
    ("twitch.tv", None),
    ("kick.com", None),
    ("bandcamp.com", None),
    ("twitter.com", None),
    ("x.com", None),
    ("bilibili.com", None),
    ("youku.com", None),
    ("tudou.com", None),
    ("music.163.com", None),
    ("v.qq.com", None),
    ("drive.google.com", None),
];

/// `Embed\ExtractorFactory`: picks the extractor class of a URL and gives it the settings.
#[derive(Default)]
pub struct ExtractorFactory {
    settings: Vec<(String, Json)>,
}

impl ExtractorFactory {
    /// `new ExtractorFactory($settings)`.
    pub fn new(settings: Vec<(String, Json)>) -> ExtractorFactory {
        ExtractorFactory { settings }
    }

    /// createExtractor()
    pub fn create_extractor(&self, uri: Uri, request: Request, response: Response, crawler: Arc<Crawler>) -> Extractor {
        let adapter = Self::get_class(&uri);
        let mut extractor = Extractor::new(adapter, uri, request, response, crawler);
        extractor.set_settings(self.settings.clone());
        extractor
    }

    /// normalizeUri(): the extractors of the ported adapters keep the URI
    pub fn normalize_uri(&self, uri: Uri) -> Uri {
        uri
    }

    /// getClass(): the adapter of the host or of a parent domain
    pub fn get_class(uri: &Uri) -> Adapter {
        let host = uri.get_host();
        for (adapter_host, adapter) in ADAPTERS {
            if host == *adapter_host || host.ends_with(&format!(".{adapter_host}")) {
                return adapter.unwrap_or(Adapter::Default);
            }
        }
        Adapter::Default
    }

    /// `setSettings()`.
    pub fn set_settings(&mut self, settings: Vec<(String, Json)>) {
        self.settings = settings;
    }
}
