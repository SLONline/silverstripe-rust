//! `SilverStripe\Reports\ExternalLinks\Tasks\CurlLinkChecker` – the status code of a link by a curl request
//! (the curl tool runs the request: libcurl as PHP's curl extension, with the same options)

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use regex::Regex;

use super::link_checker::LinkChecker;

/// `CurlLinkChecker`.
pub struct CurlLinkChecker {
    /// `follow_location` config
    pub follow_location: bool,
    /// `bypass_cache` config
    pub bypass_cache: bool,
    /// `headers` config
    pub headers: Vec<String>,
}

impl Default for CurlLinkChecker {
    fn default() -> Self {
        CurlLinkChecker { follow_location: false, bypass_cache: false, headers: vec![] }
    }
}

/// `Psr\SimpleCache\CacheInterface.CurlLinkChecker` (namespace curllinkchecker, no lifetime): kept in the
/// process, like the other caches of ss-rust
fn cache() -> &'static Mutex<HashMap<String, i64>> {
    static CACHE: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

impl CurlLinkChecker {
    /// curl_exec() + curl_getinfo(CURLINFO_HTTP_CODE): 0 when no response was received
    fn request(&self, href: &str) -> i64 {
        let mut cmd = Command::new("curl");
        // CURLOPT_RETURNTRANSFER (the body is discarded), CURLOPT_CONNECTTIMEOUT 5, CURLOPT_TIMEOUT 10
        cmd.args(["-s", "-o", "/dev/null", "-w", "%{http_code}", "--connect-timeout", "5", "--max-time", "10"]);
        if self.follow_location {
            cmd.arg("-L");
        }
        for h in &self.headers {
            cmd.args(["-H", h]);
        }
        // the URL as given (no globbing, no protocol guessing)
        cmd.args(["-g", "--", href]);
        cmd.stdin(Stdio::null()).stderr(Stdio::null());
        match cmd.output() {
            Ok(out) => String::from_utf8_lossy(&out.stdout).trim().parse().unwrap_or(0),
            Err(_) => 0,
        }
    }
}

impl LinkChecker for CurlLinkChecker {
    /// CurlLinkChecker::checkLink()
    fn check_link(&self, href: &str) -> Option<i64> {
        // Skip non-external links
        static EXTERNAL: OnceLock<Regex> = OnceLock::new();
        if !EXTERNAL.get_or_init(|| Regex::new(r"^https?[^:]*://").unwrap()).is_match(href) {
            return None;
        }
        // md5($href) is the cache key
        if !self.bypass_cache {
            if let Some(code) = cache().lock().unwrap().get(href) {
                return Some(*code);
            }
        }
        let http_code = self.request(href);
        if !self.bypass_cache {
            cache().lock().unwrap().insert(href.to_string(), http_code);
        }
        Some(http_code)
    }
}
