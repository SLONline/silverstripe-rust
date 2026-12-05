//! Port of embed/embed 4.x (oscarotero/Embed) as SilverStripe uses it: `Embed::get($url)` and the
//! code, image, title, url and redirect of the extractor. SilverStripe gives the crawler a Guzzle
//! client (no redirects, no status errors). Not ported: the adapters other than Youtube and
//! Vimeo, the other detectors (authorName, feeds, …), CurlClient and getMulti().

pub mod api_trait;
pub mod detectors;
pub mod document;
#[allow(clippy::module_inception)]
pub mod embed;
pub mod embed_code;
mod entities401;
pub mod extractor;
pub mod extractor_factory;
pub mod functions;
pub mod http;
pub mod json;
pub mod json_ld;
pub mod linked_data;
pub mod metas;
pub mod o_embed;
pub mod query_result;
mod resources;

pub use embed::Embed;
pub use extractor::Extractor;
