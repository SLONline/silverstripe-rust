//! `Embed\Extractor` – the response of a URL and the values detected from it (code, image,
//! title, url, redirect …), each detected once. The adapters of some sites (Youtube, Vimeo)
//! replace detectors.

use std::cell::OnceCell;
use std::sync::Arc;

use crate::document::Document;
use crate::embed_code::EmbedCode;
use crate::http::crawler::Crawler;
use crate::http::uri::Uri;
use crate::http::{HttpError, Request, Response};
use crate::json::Json;
use crate::o_embed::OEmbedData;

/// Extractor classes of ExtractorFactory (the other adapters of embed/embed are not ported: those
/// hosts use the default extractor)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    /// `Embed\Extractor` (the default extractor).
    Default,
    /// `Embed\Adapters\Youtube\Extractor`.
    Youtube,
    /// `Embed\Adapters\Vimeo\Extractor`.
    Vimeo,
}

/// `Embed\Extractor`: a fetched URL and the values detected from it.
pub struct Extractor {
    /// The extractor class of the URL's host.
    pub adapter: Adapter,
    uri: Uri,
    request: Request,
    response: Response,
    crawler: Arc<Crawler>,
    /// setSettings()
    settings: Vec<(String, Json)>,
    document: OnceCell<Document>,
    oembed: OnceCell<Result<OEmbedData, HttpError>>,
    metas: OnceCell<Json>,
    linked_data: OnceCell<Option<Vec<Json>>>,
    code: OnceCell<Result<Option<EmbedCode>, HttpError>>,
    image: OnceCell<Result<Option<Uri>, HttpError>>,
    title: OnceCell<Result<Option<String>, HttpError>>,
    url: OnceCell<Result<Uri, HttpError>>,
    redirect: OnceCell<Option<Uri>>,
}

impl Extractor {
    /// `new Extractor($uri, $request, $response, $crawler)` of the adapter's class.
    pub fn new(adapter: Adapter, uri: Uri, request: Request, response: Response, crawler: Arc<Crawler>) -> Extractor {
        Extractor {
            adapter,
            uri,
            request,
            response,
            crawler,
            settings: vec![],
            document: OnceCell::new(),
            oembed: OnceCell::new(),
            metas: OnceCell::new(),
            linked_data: OnceCell::new(),
            code: OnceCell::new(),
            image: OnceCell::new(),
            title: OnceCell::new(),
            url: OnceCell::new(),
            redirect: OnceCell::new(),
        }
    }

    /// `setSettings()`.
    pub fn set_settings(&mut self, settings: Vec<(String, Json)>) {
        self.settings = settings;
    }

    /// `getSettings()`.
    pub fn get_settings(&self) -> &[(String, Json)] {
        &self.settings
    }

    /// getSetting($key)
    pub fn get_setting(&self, key: &str) -> Option<&Json> {
        self.settings.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// the `oembed:query_parameters` setting when it is an array
    pub fn query_parameters_setting(&self) -> Vec<(String, String)> {
        match self.get_setting("oembed:query_parameters") {
            Some(Json::Map(m)) => m.iter().map(|(k, v)| (k.clone(), crate::api_trait::scalar_string(v).unwrap_or_default())).collect(),
            Some(Json::List(l)) => l.iter().enumerate().map(|(i, v)| (i.to_string(), crate::api_trait::scalar_string(v).unwrap_or_default())).collect(),
            _ => vec![],
        }
    }

    /// `getDocument()`: the response body parsed (once).
    pub fn get_document(&self) -> &Document {
        self.document.get_or_init(|| Document::new(&self.response.body_string()))
    }

    /// getOEmbed()->all(): the oEmbed data (an uncaught client error of its request)
    pub fn oembed(&self) -> Result<&Json, HttpError> {
        match self.oembed.get_or_init(|| crate::o_embed::fetch_data(self)) {
            Ok(d) => Ok(&d.data),
            Err(e) => Err(e.clone()),
        }
    }

    /// getOEmbed()->getEndpoint()
    pub fn oembed_endpoint(&self) -> Option<&Uri> {
        self.oembed.get().and_then(|r| r.as_ref().ok()).and_then(|d| d.endpoint.as_ref())
    }

    /// getMetas()->all()
    pub fn metas(&self) -> &Json {
        self.metas.get_or_init(|| crate::metas::fetch_data(self.get_document()))
    }

    /// getLinkedData(): its expanded graph
    pub fn linked_data(&self) -> Option<&Vec<Json>> {
        self.linked_data
            .get_or_init(|| {
                let data = crate::linked_data::fetch_data(self.get_document(), &self.uri.to_string());
                crate::linked_data::graph(&data)
            })
            .as_ref()
    }

    /// `getRequest()`.
    pub fn get_request(&self) -> &Request {
        &self.request
    }

    /// `getResponse()`.
    pub fn get_response(&self) -> &Response {
        &self.response
    }

    /// `getUri()`.
    pub fn get_uri(&self) -> &Uri {
        &self.uri
    }

    /// `getCrawler()`.
    pub fn get_crawler(&self) -> &Crawler {
        &self.crawler
    }

    /// resolveUri($uri): a string must be http(s); relative to the page URI (null on errors, as the
    /// callers catch them)
    pub fn resolve_uri(&self, uri: &str) -> Option<Uri> {
        if !crate::functions::is_http(uri) {
            return None;
        }
        let uri = self.crawler.create_uri(uri).ok()?;
        Some(crate::functions::resolve_uri(&self.uri, &uri))
    }

    /// `$extractor->code`
    pub fn code(&self) -> Result<Option<EmbedCode>, HttpError> {
        self.code.get_or_init(|| crate::detectors::code::detect(self)).clone()
    }

    /// `$extractor->image`
    pub fn image(&self) -> Result<Option<Uri>, HttpError> {
        self.image.get_or_init(|| crate::detectors::image::detect(self)).clone()
    }

    /// `$extractor->title`
    pub fn title(&self) -> Result<Option<String>, HttpError> {
        self.title.get_or_init(|| crate::detectors::title::detect(self)).clone()
    }

    /// `$extractor->url`
    pub fn url(&self) -> Result<Uri, HttpError> {
        self.url.get_or_init(|| crate::detectors::url::detect(self)).clone()
    }

    /// `$extractor->redirect`
    pub fn redirect(&self) -> Option<Uri> {
        self.redirect.get_or_init(|| crate::detectors::redirect::detect(self)).clone()
    }

    // ApiTrait reads of the APIs

    /// getOEmbed()->get(...)
    pub fn oembed_get(&self, keys: &[&str]) -> Result<Option<Json>, HttpError> {
        Ok(crate::api_trait::get_path(self.oembed()?, keys))
    }

    /// `getOEmbed()->str($key)`.
    pub fn oembed_str(&self, key: &str) -> Result<Option<String>, HttpError> {
        Ok(crate::api_trait::str_of(self.oembed_get(&[key])?))
    }

    /// `getOEmbed()->html($key)`.
    pub fn oembed_html(&self, key: &str) -> Result<Option<String>, HttpError> {
        Ok(crate::api_trait::html_of(self.oembed_get(&[key])?))
    }

    /// `getOEmbed()->int($key)`.
    pub fn oembed_int(&self, key: &str) -> Result<Option<i64>, HttpError> {
        Ok(crate::api_trait::int_of(self.oembed_get(&[key])?))
    }

    /// `getOEmbed()->url($key)`: resolved against the page URI.
    pub fn oembed_url(&self, key: &str) -> Result<Option<Uri>, HttpError> {
        Ok(crate::api_trait::raw_url_of(self.oembed_get(&[key])?).and_then(|u| self.resolve_uri(&u)))
    }

    /// getMetas()->str(...$keys)
    pub fn metas_str(&self, keys: &[&str]) -> Option<String> {
        crate::api_trait::str_of(crate::metas::get(self.metas(), keys))
    }

    /// `getMetas()->int(...$keys)`.
    pub fn metas_int(&self, keys: &[&str]) -> Option<i64> {
        crate::api_trait::int_of(crate::metas::get(self.metas(), keys))
    }

    /// `getMetas()->url(...$keys)`: resolved against the page URI.
    pub fn metas_url(&self, keys: &[&str]) -> Option<Uri> {
        crate::api_trait::raw_url_of(crate::metas::get(self.metas(), keys)).and_then(|u| self.resolve_uri(&u))
    }

    /// getLinkedData()->url(...$keys)
    pub fn linked_data_url(&self, keys: &[&str]) -> Option<Uri> {
        crate::api_trait::raw_url_of(crate::linked_data::get(self.linked_data(), keys)).and_then(|u| self.resolve_uri(&u))
    }
}
