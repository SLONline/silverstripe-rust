//! `HTMLPurifier_URIFilter_Munge`

use crate::config::Config;
use crate::context::Context;
use crate::php;
use crate::uri::URI;
use crate::uri_filter::URIFilter;
use crate::uri_parser::URIParser;

/// `HTMLPurifier_URIFilter_Munge`
#[derive(Clone, Default)]
pub struct Munge {
    target: String,
    parser: URIParser,
    do_embed: bool,
    secret_key: Option<String>,
    /// the replacements, kept between calls as in PHP
    replace: Vec<(String, String)>,
}

impl Munge {
    /// `new HTMLPurifier_URIFilter_Munge()`
    pub fn new() -> Self {
        Munge::default()
    }

    fn set_replace(&mut self, k: &str, v: String) {
        match self.replace.iter_mut().find(|(key, _)| key == k) {
            Some(e) => e.1 = v,
            None => self.replace.push((k.to_string(), v)),
        }
    }

    fn make_replace(&mut self, uri: &URI, _config: &Config, context: &Context) {
        let string = uri.to_string();
        // always available
        self.set_replace("%s", string.clone());
        let r = if context.embedded_uri.try_get().unwrap_or(false) { "1" } else { "" };
        self.set_replace("%r", r.to_string());
        let token = context.current_token.try_get().flatten();
        self.set_replace("%n", token.map(|t| t.borrow().name.clone()).unwrap_or_default());
        let m = context.current_attr.try_get().flatten().filter(|s| !s.is_empty() && s != "0").unwrap_or_default();
        self.set_replace("%m", m);
        let p = context.current_css_property.try_get().flatten().filter(|s| !s.is_empty() && s != "0").unwrap_or_default();
        self.set_replace("%p", p);
        // not always available
        if let Some(key) = &self.secret_key {
            let t = php::hash_hmac_sha256(&string, key);
            self.set_replace("%t", t);
        }
    }
}

impl URIFilter for Munge {
    fn name(&self) -> &str {
        "Munge"
    }
    fn post(&self) -> bool {
        true
    }
    fn prepare(&mut self, config: &Config) -> bool {
        self.target = config.get("URI.Munge").to_php_string();
        self.parser = URIParser::new();
        self.do_embed = config.get_bool("URI.MungeResources");
        let key = config.get("URI.MungeSecretKey");
        self.secret_key = if key.truthy() { Some(key.to_php_string()) } else { None };
        true
    }
    fn filter(&mut self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        if context.embedded_uri.try_get().unwrap_or(false) && !self.do_embed {
            return true;
        }
        let scheme_obj = match uri.get_scheme_obj(config, context) {
            None => return true, // ignore unknown schemes, maybe another postfilter did it
            Some(s) => s,
        };
        if !scheme_obj.props().browsable {
            return true; // ignore non-browseable schemes, since we can't munge those in a reasonable way yet
        }
        if uri.is_benign(config, context) {
            return true; // don't redirect if a benign URL
        }
        self.make_replace(uri, config, context);
        for e in self.replace.iter_mut() {
            e.1 = php::rawurlencode(&e.1);
        }
        let pairs: Vec<(&str, &str)> = self.replace.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let new_uri = php::strtr(&self.target, &pairs);
        let new_uri = self.parser.parse(&new_uri);
        // don't redirect if the target host is the same as the starting host
        if let Some(n) = &new_uri {
            if uri.host == n.host {
                return true;
            }
        } else if uri.host.is_none() {
            return true;
        }
        if let Some(n) = new_uri {
            *uri = n; // overwrite
        }
        true
    }
}
