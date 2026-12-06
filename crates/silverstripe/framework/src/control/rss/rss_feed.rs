//! SilverStripe\Control\RSS\RSSFeed – an RSS 2.0 feed of a list of records, rendered with the
//! `SilverStripe\Control\RSS\RSSFeed` template

use std::collections::HashMap;
use std::rc::Rc;

use super::rss_feed_entry::RSSFeedEntry;
use crate::control::controller::Controller;
use crate::control::director::Director;
use crate::control::http_response::HTTPResponse;
use crate::control::middleware::http_cache_control_middleware::HTTPCacheControlMiddleware;
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value, ViewData};

/// PHP class name of `RSSFeed` (template name).
pub const CLASS: &str = "SilverStripe\\Control\\RSS\\RSSFeed";

/// `SilverStripe\Control\RSS\RSSFeed`: an RSS 2.0 feed of a list of records.
pub struct RSSFeed {
    entries: Option<Vec<Value>>,
    title: Option<String>,
    description: Option<String>,
    link: String,
    title_field: Option<String>,
    description_field: Option<String>,
    author_field: Option<String>,
    last_modified: Option<i64>,
    etag: Option<String>,
    template: Option<String>,
}

impl RSSFeed {
    /// __construct($entries, $link, $title, $description, $titleField = "Title",
    /// $descriptionField = "Content", $authorField, $lastModified, $etag)
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        entries: Vec<Value>,
        link: &str,
        title: Option<&str>,
        description: Option<&str>,
        title_field: Option<&str>,
        description_field: Option<&str>,
        author_field: Option<&str>,
        last_modified: Option<i64>,
        etag: Option<&str>,
    ) -> Self {
        RSSFeed {
            entries: Some(entries),
            title: title.map(str::to_string),
            description: description.map(str::to_string),
            link: link.to_string(),
            title_field: title_field.map(str::to_string),
            description_field: description_field.map(str::to_string),
            author_field: author_field.map(str::to_string),
            last_modified,
            etag: etag.map(str::to_string),
            template: None,
        }
    }

    /// The constructor's defaults: `Title` and `Content` fields, no author
    pub fn with_defaults(entries: Vec<Value>, link: &str, title: Option<&str>, description: Option<&str>) -> Self {
        Self::new(entries, link, title, description, Some("Title"), Some("Content"), None, None, None)
    }

    /// linkToFeed($url, $title): the alternate link in the page head
    pub fn link_to_feed(r: &Renderer, url: &str, title: Option<&str>) {
        let title = raw2xml(title.unwrap_or(""));
        r.requirements.borrow_mut().insert_head_tags(format!("<link rel=\"alternate\" type=\"application/rss+xml\" title=\"{title}\" href=\"{url}\" />"), None);
    }

    /// Entries()
    pub fn entries(&self) -> Vec<Value> {
        self.entries
            .iter()
            .flatten()
            .map(|e| {
                Value::Obj(Rc::new(RSSFeedEntry::new(e.clone(), self.title_field.as_deref(), self.description_field.as_deref(), self.author_field.as_deref())))
            })
            .collect()
    }

    /// Title()
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Link($action = null)
    pub fn link(&self, action: Option<&str>) -> String {
        let base = Director::absolute_url(&self.link, Director::BASE).unwrap_or_default();
        Controller::join_links(&[&base, action.unwrap_or("")])
    }

    /// Description()
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// outputToBrowser(): the feed with its Last-Modified, ETag and Content-Type headers on `response`
    /// (Controller::curr()->getResponse())
    pub fn output_to_browser(self: &Rc<Self>, r: &Renderer, response: &mut HTTPResponse) -> String {
        if let Some(lm) = self.last_modified {
            HTTPCacheControlMiddleware::with_singleton(|m| {
                m.register_modification_date(&lm.to_string());
            });
            let date = chrono::DateTime::from_timestamp(lm, 0).map(|t| t.format("%a, %d %b %Y %H:%M:%S").to_string()).unwrap_or_default();
            response.add_header("Last-Modified", &format!("{date} GMT"));
        }
        if let Some(etag) = self.etag.as_deref().filter(|e| !e.is_empty() && *e != "0") {
            response.add_header("ETag", &format!("\"{etag}\""));
        }
        response.add_header("Content-Type", "application/rss+xml; charset=utf-8");
        let templates = self.get_templates();
        let candidates: Vec<&str> = templates.iter().map(String::as_str).collect();
        match r.engine.find_template(&candidates, None) {
            Some(tpl) => r.process(&tpl, Value::Obj(self.clone()), HashMap::new()),
            None => String::new(),
        }
    }

    /// setTemplate($template)
    pub fn set_template(&mut self, template: Option<&str>) {
        self.template = template.map(str::to_string);
    }

    /// getTemplate()
    pub fn get_template(&self) -> Option<&str> {
        self.template.as_deref()
    }

    /// getTemplates(): SSViewer::get_templates_by_class(static::class, '', RSSFeed), a custom template first
    pub fn get_templates(&self) -> Vec<String> {
        let mut templates = vec![CLASS.to_string()];
        if let Some(t) = self.get_template().filter(|t| !t.is_empty()) {
            templates.insert(0, t.to_string());
        }
        templates
    }
}

impl ViewData for RSSFeed {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        // $casting: Title, Description and Link are Varchar
        let varchar = |s: Option<&str>| s.map(Value::varchar).unwrap_or(Value::Null);
        match name {
            "entries" => Some(Value::List(Rc::new(self.entries()))),
            "title" => Some(varchar(self.title())),
            "description" => Some(varchar(self.description())),
            "link" => Some(Value::varchar(self.link(args.first().map(|a| a.raw(r)).as_deref()))),
            _ => None,
        }
    }
}
