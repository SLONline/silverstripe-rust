//! The PHP functions the DSN parsers use (parse_url(), parse_str(), rawurldecode(), filter_var()).

/// rawurldecode()
pub fn rawurldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// urldecode() (parse_str)
pub fn urldecode(s: &str) -> String {
    rawurldecode(&s.replace('+', " "))
}

/// parse_str() for the DSN query: plain values, and `host[<h:p>]=<weight>` as the only array
pub fn parse_query(q: &str) -> (Vec<(String, String)>, Option<Vec<(String, String)>>) {
    let mut plain: Vec<(String, String)> = vec![];
    let mut hosts: Option<Vec<(String, String)>> = None;
    for pair in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k = urldecode(k);
        let v = urldecode(v);
        if let Some(open) = k.find('[') {
            let name = k[..open].replace(['.', ' '], "_");
            let sub = k[open + 1..].split(']').next().unwrap_or("").to_string();
            if name == "host" {
                let hs = hosts.get_or_insert_with(Vec::new);
                match hs.iter_mut().find(|(h, _)| *h == sub) {
                    Some(e) => e.1 = v,
                    None => hs.push((sub, v)),
                }
            }
            continue;
        }
        let name = k.replace(['.', ' '], "_");
        if name == "host" {
            hosts = None;
            plain.retain(|(n, _)| n != "host");
            plain.push((name, v));
            continue;
        }
        match plain.iter_mut().find(|(n, _)| *n == name) {
            Some(e) => e.1 = v,
            None => plain.push((name, v)),
        }
    }
    (plain, hosts)
}

/// the `name[sub]=value` pairs of a query, as the array parse_str() makes of them (None without any)
pub fn parse_query_array(q: &str, name: &str) -> Option<Vec<(String, String)>> {
    let mut out: Option<Vec<(String, String)>> = None;
    for pair in q.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k = urldecode(k);
        let Some(open) = k.find('[') else {
            // a plain `name=` replaces the array
            if k.replace(['.', ' '], "_") == name {
                out = None;
            }
            continue;
        };
        if k[..open].replace(['.', ' '], "_") != name {
            continue;
        }
        let sub = k[open + 1..].split(']').next().unwrap_or("").to_string();
        let o = out.get_or_insert_with(Vec::new);
        let v = urldecode(v);
        match o.iter_mut().find(|(s, _)| *s == sub) {
            Some(e) => e.1 = v,
            None => o.push((sub, v)),
        }
    }
    out
}

/// parse_url() of the "file:…" a DSN becomes: host, port, path, query (Err: false)
pub fn parse_url(url: &str) -> Result<(Option<String>, Option<u16>, Option<String>, Option<String>), String> {
    let rest = url.strip_prefix("file:").ok_or("")?;
    let (rest, query) = match rest.split_once('?') {
        Some((a, q)) => (a, Some(q.split('#').next().unwrap_or("").to_string())),
        None => (rest.split('#').next().unwrap_or(""), None),
    };
    let (mut host, mut port, mut path) = (None, None, None);
    if let Some(auth_path) = rest.strip_prefix("//") {
        let (auth, p) = match auth_path.find('/') {
            Some(i) => (&auth_path[..i], Some(auth_path[i..].to_string())),
            None => (auth_path, None),
        };
        path = p;
        if !auth.is_empty() {
            let (h, pt) = if auth.starts_with('[') {
                match auth.find(']') {
                    Some(i) => (&auth[..=i], auth[i + 1..].strip_prefix(':')),
                    None => (auth, None),
                }
            } else {
                match auth.rsplit_once(':') {
                    Some((h, p)) => (h, Some(p)),
                    None => (auth, None),
                }
            };
            if let Some(pt) = pt.filter(|p| !p.is_empty()) {
                let n: u32 = pt.parse().map_err(|_| String::new())?;
                if n > 65535 {
                    return Err(String::new());
                }
                port = Some(n as u16);
            }
            if !h.is_empty() {
                host = Some(h.to_string());
            }
        }
    } else if !rest.is_empty() {
        path = Some(rest.to_string());
    }
    Ok((host, port, path, query))
}

/// FILTER_VALIDATE_BOOL with FILTER_NULL_ON_FAILURE
pub fn filter_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" | "" => Some(false),
        _ => None,
    }
}

/// FILTER_VALIDATE_INT with FILTER_NULL_ON_FAILURE
pub fn filter_int(v: &str) -> Option<i64> {
    let t = v.trim();
    let digits = t.strip_prefix(['-', '+']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) || (digits.len() > 1 && digits.starts_with('0')) {
        return None;
    }
    t.parse().ok()
}

/// (int) $string
pub fn filter_int_loose(s: &str) -> u32 {
    s.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}
