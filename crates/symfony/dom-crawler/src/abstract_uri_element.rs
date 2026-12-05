//! `Symfony\Component\DomCrawler\AbstractUriElement` – an element with a URI (a link or a form), resolved
//! against the URI of its page

use super::uri_resolver::{has_scheme, UriResolver};

/// the check of __construct(): a relative element URI needs an absolute base URI
pub fn check_base(raw_uri: &str, current_uri: Option<&str>) -> Result<(), String> {
    let element_uri_is_relative = !has_scheme(raw_uri.trim());
    let base_uri_is_absolute = current_uri.is_some_and(|u| matches!(u.get(..4).map(str::to_ascii_lowercase).as_deref(), Some("http" | "file")));
    if element_uri_is_relative && !base_uri_is_absolute {
        return Err(format!(
            "The URL of the element is relative, so you must define its base URI passing an absolute URL to the constructor of the \"Symfony\\Component\\DomCrawler\\AbstractUriElement\" class (\"{}\" was passed).",
            current_uri.unwrap_or("")
        ));
    }
    Ok(())
}

/// getUri()
pub fn get_uri(raw_uri: &str, current_uri: Option<&str>) -> Result<String, String> {
    UriResolver::resolve(raw_uri, current_uri)
}

/// canonicalizePath($path): the "." and ".." segments of the path resolved
pub fn canonicalize_path(path: &str) -> String {
    if path.is_empty() || path == "/" {
        return path.to_string();
    }
    let mut path = path.to_string();
    if path.ends_with('.') {
        path.push('/');
    }
    let mut output: Vec<&str> = vec![];
    for segment in path.split('/') {
        if segment == ".." {
            output.pop();
        } else if segment != "." {
            output.push(segment);
        }
    }
    output.join("/")
}

/// the method of __construct(): `$method ? strtoupper($method) : null`, and getMethod()'s 'GET' for none
pub fn method(method: Option<&str>) -> Option<String> {
    method.filter(|m| !m.is_empty() && *m != "0").map(str::to_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalize() {
        assert_eq!(canonicalize_path("/a/b/../c/./d/."), "/a/c/d/");
        assert_eq!(canonicalize_path("/.."), "");
        assert_eq!(canonicalize_path("a/.."), "");
        assert_eq!(canonicalize_path("/"), "/");
    }
}
