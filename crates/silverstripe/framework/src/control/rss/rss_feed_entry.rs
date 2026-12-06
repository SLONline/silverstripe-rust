//! SilverStripe\Control\RSS\RSSFeed_Entry – an item of an RSS feed: the record as failover, with the
//! title, description and author fields of the feed

use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `SilverStripe\Control\RSS\RSSFeed_Entry`: an item of an RSS feed.
pub struct RSSFeedEntry {
    failover: Value,
    title_field: Option<String>,
    description_field: Option<String>,
    author_field: Option<String>,
}

impl RSSFeedEntry {
    /// __construct($entry, $titleField, $descriptionField, $authorField)
    pub fn new(entry: Value, title_field: Option<&str>, description_field: Option<&str>, author_field: Option<&str>) -> Self {
        RSSFeedEntry {
            failover: entry,
            title_field: title_field.map(str::to_string),
            description_field: description_field.map(str::to_string),
            author_field: author_field.map(str::to_string),
        }
    }

    /// Title()
    pub fn title(&self, r: &Renderer) -> Value {
        self.rss_field(self.title_field.as_deref(), r)
    }

    /// Description(): HTML fields need links re-written (AbsoluteLinks)
    pub fn description(&self, r: &Renderer) -> Value {
        let description = self.rss_field(self.description_field.as_deref(), r);
        if let Value::Html(_) = description {
            return description.call("absolutelinks", &[], r).unwrap_or(description);
        }
        description
    }

    /// Author()
    pub fn author(&self, r: &Renderer) -> Value {
        self.rss_field(self.author_field.as_deref(), r)
    }

    /// rssField($fieldName): `$this->failover->obj($fieldName)`
    pub fn rss_field(&self, field_name: Option<&str>, r: &Renderer) -> Value {
        match field_name.filter(|f| !f.is_empty()) {
            Some(f) => self.failover.call(&f.to_lowercase(), &[], r).unwrap_or(Value::Null),
            None => Value::Null,
        }
    }

    /// AbsoluteLink(): the record's AbsoluteLink(), else Director::absoluteURL() of its Link()
    pub fn absolute_link(&self, r: &Renderer) -> Result<String, String> {
        if let Some(l) = self.failover.call("absolutelink", &[], r) {
            return Ok(l.raw(r));
        }
        if let Some(l) = self.failover.call("link", &[], r) {
            let link = l.raw(r);
            return Ok(crate::control::director::Director::absolute_url(&link, crate::control::director::Director::BASE).unwrap_or(link));
        }
        Err("object has neither an AbsoluteLink nor a Link method. Can't put a link in the RSS feed".into())
    }
}

impl ViewData for RSSFeedEntry {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "title" => Some(self.title(r)),
            "description" => Some(self.description(r)),
            "author" => Some(self.author(r)),
            "absolutelink" => self.absolute_link(r).ok().map(Value::text),
            "rssfield" => Some(self.rss_field(args.first().map(|a| a.raw(r)).as_deref(), r)),
            // ModelData failover
            _ => self.failover.call(name, args, r),
        }
    }
}
