//! `SilverStripe\Core\Resettable` (interface) – classes whose static state is reset between tests

/// `SilverStripe\Core\Resettable`: a class whose static state can be reset.
pub trait Resettable {
    /// reset(): reset the object or class to its initial state
    fn reset();
}

/// `$class::reset()` by class name: the Rust functions of the Resettable classes (the framework's
/// registered on first use; other crates add theirs with `register`)
static REGISTRY: std::sync::RwLock<Vec<(String, fn())>> = std::sync::RwLock::new(Vec::new());

/// registers `reset` as `$class::reset()`
pub fn register(class: &str, reset: fn()) {
    let mut r = REGISTRY.write().unwrap();
    r.retain(|(c, _)| !c.eq_ignore_ascii_case(class));
    r.push((class.to_string(), reset));
}

fn register_defaults() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register(crate::security::permission::CLASS, crate::security::permission::Permission::reset);
        register(crate::orm::field_type::db_enum::DB_ENUM, crate::orm::field_type::db_enum::reset);
        register(crate::control::middleware::http_cache_control_middleware::CLASS, crate::control::middleware::http_cache_control_middleware::HTTPCacheControlMiddleware::reset);
    });
}

/// `$class::reset()`: false when the class has no Rust reset
pub fn reset_class(class: &str) -> bool {
    register_defaults();
    let f = REGISTRY.read().unwrap().iter().find(|(c, _)| c.eq_ignore_ascii_case(class)).map(|(_, f)| *f);
    match f {
        Some(f) => {
            f();
            true
        }
        None => false,
    }
}
