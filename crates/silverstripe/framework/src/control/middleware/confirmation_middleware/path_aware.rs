//! SilverStripe\Control\Middleware\ConfirmationMiddleware\PathAware – a URL path with a trailing slash

/// PathAware::normalisePath()
pub fn normalise_path(path: &str) -> String {
    if path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    }
}
