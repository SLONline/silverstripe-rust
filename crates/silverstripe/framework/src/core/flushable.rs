//! `SilverStripe\Core\Flushable` (interface) – classes that clear their own caches when the kernel
//! is flushed (`?flush`, dev/build)

/// `SilverStripe\Core\Flushable`: a class whose caches are cleared on flush.
pub trait Flushable {
    /// flush(): triggered early in the request if the kernel gets flushed
    fn flush();
}

/// `$class::flush()` by class name: the Rust functions of the Flushable classes (the framework's
/// registered on first use; other crates add theirs with `register`)
static REGISTRY: std::sync::RwLock<Vec<(String, fn())>> = std::sync::RwLock::new(Vec::new());

/// registers `flush` as `$class::flush()`
pub fn register(class: &str, flush: fn()) {
    let mut r = REGISTRY.write().unwrap();
    r.retain(|(c, _)| !c.eq_ignore_ascii_case(class));
    r.push((class.to_string(), flush));
}

fn register_defaults() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register("SilverStripe\\Core\\ClassInfo", <crate::core::class_info::ClassInfo as Flushable>::flush);
        register(crate::security::inherited_permission_flusher::CLASS, <crate::security::inherited_permission_flusher::InheritedPermissionFlusher as Flushable>::flush);
        register(crate::dev::install::database_adapter_registry::CLASS, <crate::dev::install::database_adapter_registry::DatabaseAdapterRegistry as Flushable>::flush);
    });
}

/// `$class::flush()`: false when the class has no Rust flush
pub fn flush_class(class: &str) -> bool {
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
