//! SilverStripe\Control\Middleware\AllowedHostsMiddleware – answers 400 "Invalid Host" to a Host
//! header outside SS_ALLOWED_HOSTS (not in the CLI)

use std::sync::OnceLock;

use crate::control::request::HttpRequest;
use crate::control::Response;

static ALLOWED_HOSTS: OnceLock<Vec<String>> = OnceLock::new();

/// `SilverStripe\Control\Middleware\AllowedHostsMiddleware` (allowed hosts are process-wide).
pub struct AllowedHostsMiddleware;

impl AllowedHostsMiddleware {
    /// setAllowedHosts(): a string is split on commas; `*` cannot be mixed with hosts
    pub fn set_allowed_hosts(hosts: Option<&str>) -> Result<(), String> {
        let list: Vec<String> = match hosts {
            None => vec![],
            Some(s) => s.split(',').map(|h| h.trim_matches(' ').to_string()).collect(),
        };
        // preg_split keeps leading/trailing spaces of the whole string
        let list = match hosts {
            Some(s) if !list.is_empty() => {
                let mut l = list;
                let first = s.split(',').next().unwrap_or("").trim_end_matches(' ').to_string();
                l[0] = first;
                if l.len() > 1 {
                    let n = l.len() - 1;
                    l[n] = s.rsplit(',').next().unwrap_or("").trim_start_matches(' ').to_string();
                }
                l
            }
            _ => list,
        };
        if list.len() > 1 && list.iter().any(|h| h == "*") {
            return Err("The wildcard \"*\" cannot be used in conjunction with actual hosts.".into());
        }
        let _ = ALLOWED_HOSTS.set(list);
        Ok(())
    }

    /// `getAllowedHosts()`: the hosts set by `set_allowed_hosts()` (empty if never set).
    pub fn get_allowed_hosts() -> &'static [String] {
        ALLOWED_HOSTS.get().map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// process(): Some(response) stops the request
    pub fn process(req: &HttpRequest) -> Option<Response> {
        let hosts = Self::get_allowed_hosts();
        // `$allowedHosts` is truthy for [''] (SS_ALLOWED_HOSTS set to an empty string is unset in PHP)
        if !hosts.is_empty()
            && !(hosts.len() == 1 && hosts[0] == "*")
            && !crate::orm::db::DB::is_cli()
            && !hosts.iter().any(|h| Some(h.as_str()) == req.header("Host"))
        {
            return Some(Response {
                status: 400,
                headers: vec![("content-type", "text/html; charset=utf-8".into())],
                body: "Invalid Host".into(),
            });
        }
        None
    }
}
