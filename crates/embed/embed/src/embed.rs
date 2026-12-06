//! `Embed\Embed` – get($url): the extractor of the URL's response, following a
//! `<meta http-equiv="refresh">` once when the page has no oEmbed data

use std::sync::Arc;

use crate::extractor::Extractor;
use crate::extractor_factory::ExtractorFactory;
use crate::http::crawler::Crawler;
use crate::http::uri::Uri;
use crate::http::{HttpError, Request, Response};

/// `Embed\Embed`: fetches a URL with the crawler and makes its extractor.
pub struct Embed {
    crawler: Arc<Crawler>,
    extractor_factory: ExtractorFactory,
}

impl Default for Embed {
    fn default() -> Self {
        Embed::new(Crawler::default(), ExtractorFactory::default())
    }
}

impl Embed {
    /// `new Embed($crawler, $extractorFactory)`.
    pub fn new(crawler: Crawler, extractor_factory: ExtractorFactory) -> Embed {
        Embed { crawler: Arc::new(crawler), extractor_factory }
    }

    /// get($url)
    pub fn get(&self, url: &str) -> Result<Extractor, HttpError> {
        let uri = self.normalize_uri(url)?;
        let request = self.crawler.create_request("GET", uri);
        let response = self.crawler.send_request(&request)?;
        self.extract(request, response, true)
    }

    /// `getCrawler()`.
    pub fn get_crawler(&self) -> &Crawler {
        &self.crawler
    }

    /// `getExtractorFactory()`.
    pub fn get_extractor_factory(&self) -> &ExtractorFactory {
        &self.extractor_factory
    }

    /// normalizeUri(): createUri() throws for a malformed URL (an InvalidArgumentException)
    fn normalize_uri(&self, url: &str) -> Result<Uri, HttpError> {
        let uri = self.crawler.create_uri(url).map_err(|e| HttpError::Client { class: "GuzzleHttp\\Psr7\\Exception\\MalformedUriException".into(), message: e.0 })?;
        Ok(self.extractor_factory.normalize_uri(uri))
    }

    fn extract(&self, request: Request, response: Response, redirect: bool) -> Result<Extractor, HttpError> {
        let uri = self.crawler.get_response_uri(&response).unwrap_or_else(|| request.get_uri().clone());
        let extractor = self.extractor_factory.create_extractor(uri, request, response, self.crawler.clone());
        if !redirect || !self.must_redirect(&extractor)? {
            return Ok(extractor);
        }
        let Some(redirect_uri) = extractor.redirect() else { return Ok(extractor) };
        let request = self.crawler.create_request("GET", redirect_uri);
        let response = match self.crawler.send_request(&request) {
            Ok(r) => r,
            Err(HttpError::Blocked { .. }) => return Ok(extractor),
            Err(e) => return Err(e),
        };
        self.extract(request, response, false)
    }

    /// mustRedirect(): no oEmbed data and a redirect
    fn must_redirect(&self, extractor: &Extractor) -> Result<bool, HttpError> {
        if !extractor.oembed()?.is_empty_array() {
            return Ok(false);
        }
        Ok(extractor.redirect().is_some())
    }
}

#[cfg(test)]
mod php_tests {
    /// EMBED_URLS=<url>|<url>… EMBED_OUT=<file>: the values PHP's Embed gives, one JSON line each
    #[test]
    fn dump_for_php_compare() {
        let (Ok(urls), Ok(out)) = (std::env::var("EMBED_URLS"), std::env::var("EMBED_OUT")) else { return };
        let embed = super::Embed::default();
        let q = |s: Option<String>| s.map_or("null".to_string(), |s| format!("{s:?}"));
        let mut lines = String::new();
        for url in urls.split('|') {
            let line = match embed.get(url).and_then(|e| Ok((e.url()?, e.title()?, e.image()?, e.code()?))) {
                Ok((u, t, i, c)) => format!(
                    "url={} title={} image={} html={} width={:?} height={:?}",
                    u,
                    q(t),
                    q(i.map(|i| i.to_string())),
                    q(c.as_ref().map(|c| c.html.clone())),
                    c.as_ref().and_then(|c| c.width),
                    c.as_ref().and_then(|c| c.height)
                ),
                Err(e) => format!("error={e}"),
            };
            lines.push_str(&line);
            lines.push('\n');
        }
        std::fs::write(out, lines).unwrap();
    }
}
