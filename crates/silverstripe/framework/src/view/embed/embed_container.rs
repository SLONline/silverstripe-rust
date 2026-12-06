//! `SilverStripe\View\Embed\EmbedContainer`: the Embeddable of a URL, read by the `Embed\Embed` service
//! (the embed/embed library: oEmbed, Open Graph and the page's metadata of the URL).
//!
//! The service is the embed/embed crate ([`LibraryEmbedService`]), or the one of [`set_embed_service`].
//! Its extractor's detectors (url, title, image, code) are read when the extractor is created: an exception
//! of a detector (an oEmbed request) is the exception of getExtractor().

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::RwLock;

use crate::manifest::module_resource_loader::ModuleResourceLoader;
use crate::php_serialize::PhpValue;
use crate::view::simple_resource_url_generator::SimpleResourceURLGenerator;

use super::embeddable::Embeddable;

/// The PHP class name `SilverStripe\View\Embed\EmbedContainer`.
pub const CLASS: &str = "SilverStripe\\View\\Embed\\EmbedContainer";

/// `Embed\EmbedCode`: the HTML code of the media and its size
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmbedCode {
    /// the HTML code of the media
    pub html: String,
    /// width of the media, if known
    pub width: Option<i64>,
    /// height of the media, if known
    pub height: Option<i64>,
}

/// What EmbedContainer reads of an `Embed\Extractor` (its detectors)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extractor {
    /// `$extractor->url` (the canonical URL of the media)
    pub url: String,
    /// `$extractor->title`
    pub title: Option<String>,
    /// `$extractor->image` (the thumbnail URL)
    pub image: Option<String>,
    /// `$extractor->code`
    pub code: Option<EmbedCode>,
}

/// `Embed\Http\NetworkException` / `RequestException` of reading a URL (code, message)
#[derive(Clone, Debug, PartialEq)]
pub struct EmbedError {
    /// the exception code
    pub code: i64,
    /// the exception message
    pub message: String,
}

/// The `Embed\Embed` service: `get($url)`
pub trait EmbedService: Send + Sync {
    /// `Embed::get($url)`: the extractor of the URL.
    fn get(&self, url: &str) -> Result<Extractor, EmbedError>;
}

static SERVICE: RwLock<Option<&'static dyn EmbedService>> = RwLock::new(None);

/// `EmbedContainer::$dependencies` `embed`: the service that reads the URLs
pub fn set_embed_service(service: &'static dyn EmbedService) {
    *SERVICE.write().unwrap() = Some(service);
}

/// `Embed\Embed` of the embed/embed crate
pub struct LibraryEmbedService;

impl EmbedService for LibraryEmbedService {
    fn get(&self, url: &str) -> Result<Extractor, EmbedError> {
        let err = |e: embed::http::HttpError| EmbedError { code: 0, message: e.to_string() };
        let extractor = embed::embed::Embed::default().get(url).map_err(err)?;
        Ok(Extractor {
            url: extractor.url().map_err(err)?.to_string(),
            title: extractor.title().map_err(err)?,
            image: extractor.image().map_err(err)?.map(|u| u.to_string()),
            code: extractor.code().map_err(err)?.map(|c| EmbedCode { html: c.html, width: c.width, height: c.height }),
        })
    }
}

/// `EmbedContainer`: the Embeddable of a URL; the extractor is read lazily from the embed service.
pub struct EmbedContainer {
    url: String,
    options: Vec<(String, PhpValue)>,
    extractor: RefCell<Option<Rc<Extractor>>>,
}

impl EmbedContainer {
    /// `new EmbedContainer($url)`: the extractor is read when first needed.
    pub fn new(url: &str) -> EmbedContainer {
        EmbedContainer { url: url.to_string(), options: vec![], extractor: RefCell::new(None) }
    }

    /// An EmbedContainer with the extractor already read
    pub fn with_extractor(url: &str, extractor: Extractor) -> EmbedContainer {
        EmbedContainer { url: url.to_string(), options: vec![], extractor: RefCell::new(Some(Rc::new(extractor))) }
    }

    /// getOptions()
    pub fn get_options(&self) -> &[(String, PhpValue)] {
        &self.options
    }

    /// setOptions()
    pub fn set_options(&mut self, options: Vec<(String, PhpValue)>) {
        self.options = options;
    }

    /// getExtractor(): `$this->embed->get($this->url)`, once
    pub fn get_extractor(&self) -> Result<Rc<Extractor>, EmbedError> {
        if let Some(e) = self.extractor.borrow().as_ref() {
            return Ok(e.clone());
        }
        let service = *SERVICE.read().unwrap();
        let extractor = match service {
            Some(s) => Rc::new(s.get(&self.url)?),
            None => Rc::new(LibraryEmbedService.get(&self.url)?),
        };
        *self.extractor.borrow_mut() = Some(extractor.clone());
        Ok(extractor)
    }
}

impl Embeddable for EmbedContainer {
    fn get_width(&self) -> Result<i64, EmbedError> {
        let code = self.get_extractor()?.code.clone();
        Ok(code.and_then(|c| c.width).filter(|w| *w != 0).unwrap_or(100))
    }

    fn get_height(&self) -> Result<i64, EmbedError> {
        let code = self.get_extractor()?.code.clone();
        Ok(code.and_then(|c| c.height).filter(|h| *h != 0).unwrap_or(100))
    }

    fn get_preview_url(&self, generator: &SimpleResourceURLGenerator) -> Result<String, EmbedError> {
        let extractor = self.get_extractor()?;
        // Use thumbnail url
        if let Some(image) = extractor.image.as_ref().filter(|i| !i.is_empty()) {
            return Ok(image.clone());
        }
        // Default media
        Ok(ModuleResourceLoader::resource_url("silverstripe/asset-admin:client/dist/images/icon_file.png", generator)
            .ok()
            .flatten()
            .unwrap_or_default())
    }

    fn get_name(&self) -> Result<String, EmbedError> {
        let extractor = self.get_extractor()?;
        if let Some(title) = extractor.title.as_ref().filter(|t| !t.is_empty() && *t != "0") {
            return Ok(title.clone());
        }
        // basename($extractor->url->getPath())
        let path = crate::php_ops::parse_url(&extractor.url).and_then(|u| u.path).unwrap_or_default();
        Ok(path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string())
    }

    fn get_type(&self) -> Result<&'static str, EmbedError> {
        let extractor = self.get_extractor()?;
        let html = extractor.code.as_ref().map(|c| c.html.as_str()).unwrap_or("");
        Ok(embed_type(html))
    }

    fn validate(&self) -> Result<bool, EmbedError> {
        let html = self.get_extractor()?.code.as_ref().map(|c| c.html.clone()).unwrap_or_default();
        Ok(!html.is_empty() && html != "0")
    }
}

/// getType() of the HTML code
pub fn embed_type(html: &str) -> &'static str {
    if html.contains("<video") {
        return "video";
    }
    if html.contains("<audio") {
        return "audio";
    }
    for rich_tag in ["iframe", "blockquote", "pre", "script", "style"] {
        if html.contains(&format!("<{rich_tag}")) {
            return "rich";
        }
    }
    if html.contains("<img") {
        return "photo";
    }
    "link"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_of_an_extractor() {
        let c = EmbedContainer::with_extractor(
            "https://example.com/v",
            Extractor {
                url: "https://example.com/watch/clip.mp4".into(),
                title: None,
                image: None,
                code: Some(EmbedCode { html: "<iframe src=\"x\"></iframe>".into(), width: Some(640), height: None }),
            },
        );
        assert_eq!(c.get_width(), Ok(640));
        assert_eq!(c.get_height(), Ok(100));
        assert_eq!(c.get_type(), Ok("rich"));
        assert_eq!(c.get_name(), Ok("clip.mp4".into()));
        assert_eq!(c.validate(), Ok(true));
        assert_eq!(embed_type("<p><img src=a></p>"), "photo");
        assert_eq!(embed_type(""), "link");
    }
}
