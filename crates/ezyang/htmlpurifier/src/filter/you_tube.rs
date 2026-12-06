//! `HTMLPurifier_Filter_YouTube`

use std::sync::OnceLock;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::filter::Filter;

/// `HTMLPurifier_Filter_YouTube`
#[derive(Default)]
pub struct YouTube;

impl YouTube {
    /// Armor a URL against the HTML comment it ends up in
    fn armor_url(url: &str) -> String {
        url.replace("--", "-&#45;")
    }

    fn post_filter_callback(m: &regex::Captures) -> String {
        let url = Self::armor_url(&m[1]);
        format!(
            "<object width=\"425\" height=\"350\" type=\"application/x-shockwave-flash\" data=\"//www.youtube.com/{url}\"><param name=\"movie\" value=\"//www.youtube.com/{url}\"></param><!--[if IE]><embed src=\"//www.youtube.com/{url}\"type=\"application/x-shockwave-flash\"wmode=\"transparent\" width=\"425\" height=\"350\" /><![endif]--></object>"
        )
    }
}

impl Filter for YouTube {
    fn name(&self) -> &str {
        "YouTube"
    }
    fn pre_filter(&self, html: String, _config: &Config, _context: &Context) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        let re = R.get_or_init(|| {
            Regex::new(r"(?s)<object[^>]+>.+?(?:http:)?//www.youtube.com/((?:v|cp)/[A-Za-z0-9\-_=]+).+?</object>").unwrap()
        });
        re.replace_all(&html, "<span class=\"youtube-embed\">${1}</span>").into_owned()
    }
    fn post_filter(&self, html: String, _config: &Config, _context: &Context) -> String {
        static R: OnceLock<Regex> = OnceLock::new();
        let re = R.get_or_init(|| Regex::new(r#"<span class="youtube-embed">((?:v|cp)/[A-Za-z0-9\-_=]+)</span>"#).unwrap());
        re.replace_all(&html, |c: &regex::Captures| Self::post_filter_callback(c)).into_owned()
    }
}
