//! `donatj\UserAgent\UserAgentParser` and `donatj\UserAgent\parse_user_agent()` (src/UserAgentParser.php)

use std::sync::OnceLock;

use regex::Regex;

use crate::user_agent::UserAgent;

/// `donatj\UserAgent\UserAgentParser`: parses a User-Agent string into a [`UserAgent`].
pub struct UserAgentParser;

impl UserAgentParser {
    /// UserAgentParser::parse()
    pub fn parse(&self, u_agent: &str) -> UserAgent {
        let (platform, browser, version) = parse_user_agent(u_agent);
        UserAgent::new(platform, browser, version)
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("regex"))
}

/// is_numeric() of a one-character string
fn is_digit_start(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// parse_user_agent(): (platform, browser, version)
pub fn parse_user_agent(u_agent: &str) -> (Option<String>, Option<String>, Option<String>) {
    static PARENT: OnceLock<Regex> = OnceLock::new();
    static PLATFORM: OnceLock<Regex> = OnceLock::new();
    static ANDROID: OnceLock<Regex> = OnceLock::new();
    static BROWSER: OnceLock<Regex> = OnceLock::new();
    static BOT_CONTACT: OnceLock<Regex> = OnceLock::new();
    static BOT_START: OnceLock<Regex> = OnceLock::new();
    static BOT: OnceLock<Regex> = OnceLock::new();
    static RV: OnceLock<Regex> = OnceLock::new();
    static PLAYSTATION: OnceLock<Regex> = OnceLock::new();

    let mut platform: Option<String> = None;
    let mut browser: Option<String>;
    let mut version: Option<String>;

    // if( !$u_agent ): '' and '0' are empty
    if u_agent.is_empty() || u_agent == "0" {
        return (None, None, None);
    }

    if let Some(parent) = re(&PARENT, r"(?m)\((.*?)\)").captures(u_agent) {
        let pattern = r"(?im)(?P<platform>BB\d+;|Android|Adr|Symbian|Sailfish|CrOS|Fuchsia|Tizen|iPhone|iPad|iPod|Linux|(?:Open|Net|Free)BSD|Macintosh|Windows(?: Phone)?|Silk|linux-gnu|BlackBerry|PlayBook|X11|(?:New )?Nintendo (?:WiiU?|3?DS|Switch)|Xbox(?: One)?)(?: [^;]*)?(?:;|$)";
        let mut found: Vec<String> = vec![];
        for c in re(&PLATFORM, pattern).captures_iter(&parent[1]) {
            let p = c["platform"].to_string();
            // array_unique()
            if !found.contains(&p) {
                found.push(p);
            }
        }
        let priority = ["Xbox One", "Xbox", "Windows Phone", "Tizen", "Android", "FreeBSD", "NetBSD", "OpenBSD", "CrOS", "Fuchsia", "X11", "Sailfish"];
        if found.len() > 1 {
            platform = priority.iter().find(|p| found.iter().any(|f| f == *p)).map(|p| p.to_string()).or_else(|| found.first().cloned());
        } else if let Some(p) = found.first() {
            platform = Some(p.clone());
        }
    }

    match platform.as_deref() {
        Some("linux-gnu") | Some("X11") => platform = Some("Linux".into()),
        Some("CrOS") => platform = Some("Chrome OS".into()),
        Some("Adr") => platform = Some("Android".into()),
        None => {
            if let Some(c) = re(&ANDROID, r"(?i)(?P<platform>Android)[:/ ]").captures(u_agent) {
                platform = Some(c["platform"].to_string());
            }
        }
        _ => {}
    }

    let pattern = r"(?i)(?P<prev>.)?(?P<browser>Camino|Kindle(?: Fire)?|Firefox|Iceweasel|IceCat|Safari|MSIE|Trident|AppleWebKit|TizenBrowser|(?:Headless)?Chrome|YaBrowser|Vivaldi|IEMobile|Opera|OPR|Silk|Midori|(?-i:Edge)|EdgA?|CriOS|UCBrowser|Puffin|OculusBrowser|SamsungBrowser|SailfishBrowser|XiaoMi/MiuiBrowser|YaApp_Android|Whale|Applebot|Facebot|Googlebot|YandexBot|bingbot|Lynx|Version|Valve Steam Tenfoot|Mastodon|NintendoBrowser|PLAYSTATION (?:\d|Vita)+)\)?;?(?:[:/ ](?P<version>[0-9A-Z.]+)|/[A-Z]*)";
    let mut prevs: Vec<String> = vec![];
    let mut browsers: Vec<String> = vec![];
    let mut versions: Vec<String> = vec![];
    for c in re(&BROWSER, pattern).captures_iter(u_agent) {
        prevs.push(c.name("prev").map(|m| m.as_str().to_string()).unwrap_or_default());
        browsers.push(c["browser"].to_string());
        versions.push(c.name("version").map(|m| m.as_str().to_string()).unwrap_or_default());
    }

    // If nothing matched, check for simple bot patterns
    if browsers.is_empty() {
        // Try: bot/version with contact info "site.com botname/1.0 (+contact)"
        let bot_contact = r"(?i)(?P<browser>[A-Z0-9\-]+)[/ ](?P<version>[0-9A-Z.]+)\s*\(\+(?:https?:|[a-z0-9._-]+@[a-z0-9._-]+)";
        if let Some(g) = re(&BOT_CONTACT, bot_contact).captures(u_agent) {
            return (platform, Some(g["browser"].to_string()), Some(g["version"].to_string()));
        }
        // Try: simple bot at start "BotName/version" (not Mozilla): ^(?!Mozilla)
        let not_mozilla = !u_agent.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mozilla"));
        if not_mozilla {
            if let Some(g) = re(&BOT_START, r"(?i)^(?P<browser>[A-Z0-9\-]+)([/ :](?P<version>[0-9A-Z.]+))?").captures(u_agent) {
                let v = g.name("version").map(|m| m.as_str().to_string()).filter(|v| !v.is_empty() && v != "0");
                return (platform, Some(g["browser"].to_string()), v);
            }
        }
    }

    if browsers.is_empty() || !prevs[0].is_empty() {
        let bot = r"(?i)[(;]\s*(?P<browser>[^(/;]+)(?:[:/ ]v?(?P<version>[0-9A-Z.]+)[^;)\s]*)?;?(?:\s*robot;)?\s*\+(?:https?:|[a-z0-9._-]+@[a-z0-9._-]+)";
        if let Some(b) = re(&BOT, bot).captures(u_agent) {
            let v = b.name("version").map(|m| m.as_str().to_string()).filter(|v| !v.is_empty() && v != "0");
            return (platform, Some(b["browser"].trim_matches(|c| " \t\n\r\0\x0B".contains(c)).to_string()), v);
        }
    }

    if browsers.is_empty() {
        return (platform, None, None);
    }

    let rv_result: Option<String> = re(&RV, r"(?i)rv:(?P<version>[0-9A-Z.]+)").captures(u_agent).map(|c| c["version"].to_string());

    browser = Some(browsers[0].clone());
    version = Some(versions[0].clone());

    let lower: Vec<String> = browsers.iter().map(|b| b.to_lowercase()).collect();
    // $find(): the first search value present (case-insensitively); its index in the matches and the search value
    let find = |search: &[&str]| -> Option<(usize, String)> {
        search.iter().find_map(|val| {
            let l = val.to_lowercase();
            lower.iter().position(|b| *b == l).map(|k| (k, val.to_string()))
        })
    };

    let mut key = 0usize;
    let mapped = [
        ("OPR", "Opera"),
        ("Facebot", "iMessageBot"),
        ("UCBrowser", "UC Browser"),
        ("YaBrowser", "Yandex"),
        ("YaApp_Android", "Yandex"),
        ("Iceweasel", "Firefox"),
        ("Icecat", "Firefox"),
        ("CriOS", "Chrome"),
        ("Edg", "Edge"),
        ("EdgA", "Edge"),
        ("XiaoMi/MiuiBrowser", "MiuiBrowser"),
    ];
    let keys: Vec<&str> = mapped.iter().map(|(k, _)| *k).collect();
    if let Some((k, v)) = find(&keys) {
        browser = mapped.iter().find(|(m, _)| *m == v).map(|(_, b)| b.to_string());
        version = Some(versions[k].clone()).filter(|v| is_digit_start(v));
    } else if find(&["Playstation Vita"]).is_some() {
        platform = Some("PlayStation Vita".into());
        browser = Some("Browser".into());
    } else if let Some((k, val)) = find(&["Kindle Fire", "Silk"]) {
        browser = Some(if val == "Silk" { "Silk" } else { "Kindle" }.into());
        platform = Some("Kindle Fire".into());
        let v = versions[k].clone();
        // if( !($version = ...) || !is_numeric($version[0]) )
        version = if v.is_empty() || v == "0" || !is_digit_start(&v) {
            let i = browsers.iter().position(|b| b == "Version").unwrap_or(0);
            Some(versions[i].clone())
        } else {
            Some(v)
        };
    } else if let Some(k) = find(&["NintendoBrowser"]).map(|(k, _)| k).or_else(|| (platform.as_deref() == Some("Nintendo 3DS")).then_some(key)) {
        browser = Some("NintendoBrowser".into());
        version = Some(versions[k].clone());
    } else if let Some((k, _)) = find(&["Kindle"]) {
        platform = Some("Kindle".into());
        browser = Some(browsers[k].clone());
        version = Some(versions[k].clone());
    } else if let Some((k, _)) = find(&["Opera"]) {
        browser = Some("Opera".into());
        key = k;
        if let Some((k2, _)) = find(&["Version"]) {
            key = k2;
        }
        version = Some(versions[key].clone());
    } else if let Some((k, _)) = find(&["Puffin"]) {
        browser = Some("Puffin".into());
        let mut v = versions[k].clone();
        if v.len() > 3 {
            let part = v[v.len() - 2..].to_string();
            // ctype_upper()
            if part.chars().all(|c| c.is_ascii_uppercase()) {
                v.truncate(v.len() - 2);
                let flags = [("IP", "iPhone"), ("IT", "iPad"), ("AP", "Android"), ("AT", "Android"), ("WP", "Windows Phone"), ("WT", "Windows")];
                if let Some((_, p)) = flags.iter().find(|(f, _)| *f == part) {
                    platform = Some(p.to_string());
                }
            }
        }
        version = Some(v);
    } else if let Some((k, v)) = find(&[
        "Googlebot",
        "Applebot",
        "IEMobile",
        "Edge",
        "Midori",
        "Whale",
        "Vivaldi",
        "OculusBrowser",
        "SamsungBrowser",
        "Valve Steam Tenfoot",
        "Chrome",
        "HeadlessChrome",
        "SailfishBrowser",
    ]) {
        browser = Some(v);
        version = Some(versions[k].clone());
    } else if rv_result.as_deref().is_some_and(|r| !r.is_empty() && r != "0") && find(&["Trident"]).is_some() {
        browser = Some("MSIE".into());
        version = rv_result;
    } else if browser.as_deref() == Some("AppleWebKit") {
        if platform.as_deref() == Some("Android") {
            browser = Some("Android Browser".into());
        } else if platform.as_deref().is_some_and(|p| p.starts_with("BB")) {
            browser = Some("BlackBerry Browser".into());
            platform = Some("BlackBerry".into());
        } else if matches!(platform.as_deref(), Some("BlackBerry") | Some("PlayBook")) {
            browser = Some("BlackBerry Browser".into());
        } else if let Some((k, v)) = find(&["Safari"]).or_else(|| find(&["TizenBrowser"])) {
            key = k;
            browser = Some(v);
            version = Some(versions[k].clone());
        } else if !browsers.is_empty() {
            key = browsers.len() - 1;
            browser = Some(browsers[key].clone());
            version = Some(versions[key].clone());
        }
        if let Some((k, _)) = find(&["Version"]) {
            let _ = key;
            version = Some(versions[k].clone());
        }
    } else if let Some(p) = browsers.iter().find(|b| re(&PLAYSTATION, r"(?i)playstation \d").is_match(b)) {
        platform = Some(format!("PlayStation {}", p.chars().filter(|c| c.is_ascii_digit()).collect::<String>()));
        browser = Some("NetFront".into());
    }

    (platform, browser, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_agents() {
        let p = |s: &str| parse_user_agent(s);
        assert_eq!(
            p("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"),
            (Some("Macintosh".into()), Some("Chrome".into()), Some("120.0.0.0".into()))
        );
        assert_eq!(p("curl/8.7.1"), (None, Some("curl".into()), Some("8.7.1".into())));
        assert_eq!(p(""), (None, None, None));
    }
}
