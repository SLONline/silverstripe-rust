//! `SilverStripe\Core\Extensible` (trait) – the static extension registry of a class: the `extensions`
//! config (YAML and private statics, merged down the class hierarchy), add_extension() /
//! remove_extension() through Config::modify(), get_extensions(), has_extension() and
//! get_extra_config_sources().
//!
//! The ORM hooks of the DataObject extensions are Rust trait objects
//! (`orm::data_object::Extension`, registered by name with `register_extension`); which of them a
//! class has is declared in its `ClassSpec`. `ClassSpec::extensions` must agree with the config read
//! here (tools/orm-cases-relations.txt `extensions` compares the config against PHP).
//! The instance part (extend(), invokeWithExtensions(), before/afterExtending(), the extension
//! instances from the Injector and their methods as custom methods) is the [`Extensible`] state an
//! object embeds, reached through [`MethodObject`]; DataObject keeps its own extend() over the ORM
//! hooks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ::config::collections::config_collection_interface::Exclude;
use ::config::value::{ConfigValue, Key, PhpArray};

use crate::core::class_info::ClassInfo;
use crate::core::config::config::Config;
use crate::core::custom_methods::{CustomMethods, MethodObject, PropertyObject};
use crate::core::extension::{Extension, ExtensionInstance, ExtensionService};
use crate::core::injector::injector::Injector;
use crate::php_serialize::PhpValue;

/// One get_extra_config_sources() entry: an extension class, or the config its get_extra_config() adds
#[derive(Clone, Debug, PartialEq)]
pub enum ExtraConfigSource {
    /// An extension class name.
    Class(String),
    /// The config an extension's `get_extra_config()` adds.
    Config(PhpArray),
}

/// A beforeExtending() / afterExtending() callback, called with the extend() arguments
pub type ExtendCallback = Arc<dyn Fn(&mut [PhpValue]) -> PhpValue + Send + Sync>;

/// The trait's per-instance state. Extension classes are named in config with optional
/// constructor arguments: `Class('arg')`
#[derive(Default)]
pub struct Extensible {
    /// `use CustomMethods`
    pub custom: CustomMethods,
    /// protected $extension_instances: name => instance (null until first used)
    extension_instances: Mutex<Option<Vec<(String, Arc<dyn ExtensionInstance>)>>>,
    /// protected $beforeExtendCallbacks
    before_extend_callbacks: Mutex<HashMap<String, Vec<ExtendCallback>>>,
    /// protected $afterExtendCallbacks
    after_extend_callbacks: Mutex<HashMap<String, Vec<ExtendCallback>>>,
}

/// Extensible::$unextendable_classes
pub const UNEXTENDABLE_CLASSES: &[&str] = &["SilverStripe\\Model\\ModelData", "SilverStripe\\Model\\ArrayData", "SilverStripe\\Model\\List\\ArrayList", "SilverStripe\\Model\\List\\ListDecorator"];

/// The `SilverStripe\Core\Extension` class name.
pub const EXTENSION_CLASS: &str = "SilverStripe\\Core\\Extension";

/// is_a($class, $parent)
fn is_a(class: &str, parent: &str) -> bool {
    class.eq_ignore_ascii_case(parent) || Extensible::is_subclass_of(class, parent)
}

/// The `extensions` config of a class as a list of values
fn extensions_config(class: &str, flags: i64) -> Vec<(Key, ConfigValue)> {
    match Config::inst().get(class, Some("extensions"), Exclude::Flags(flags)) {
        Some(ConfigValue::Array(a)) => a.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => vec![],
    }
}

/// `Injector::inst()->get($extension)` as an extension
fn extension_service(extension: &str) -> Result<Arc<dyn ExtensionInstance>, String> {
    let service = Injector::inst().get(extension, true, vec![])?;
    service
        .downcast_ref::<ExtensionService>()
        .map(|s| s.0.clone())
        .ok_or_else(|| format!("Service \"{extension}\" is not an Extension"))
}

/// `$extensions` entry as a string (null stays None)
fn extension_string(v: &ConfigValue) -> Option<String> {
    (!v.is_null()).then(|| v.to_php_string())
}

fn is_unextendable(class: &str) -> bool {
    UNEXTENDABLE_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(class))
}

impl Extensible {
    /// An empty state: no extensions instantiated, no callbacks.
    pub fn new() -> Extensible {
        Extensible::default()
    }

    /// beforeExtending($method, $callback): called before the extensions in the next extend()
    pub fn before_extending(&self, method: &str, callback: ExtendCallback) {
        self.before_extend_callbacks.lock().unwrap().entry(method.to_string()).or_default().push(callback);
    }

    /// afterExtending($method, $callback): called after the extensions in the next extend()
    pub fn after_extending(&self, method: &str, callback: ExtendCallback) {
        self.after_extend_callbacks.lock().unwrap().entry(method.to_string()).or_default().push(callback);
    }

    /// defineMethods(): the custom methods and the extension methods (use it as the object's
    /// MethodObject::define_methods())
    pub fn define_methods(this: &dyn MethodObject, state: &Extensible) {
        CustomMethods::define_methods(this);
        // Define extension methods
        Self::define_extension_methods(this, state);
    }

    /// defineExtensionMethods(): every method of every extension calls that extension of the
    /// object it is called on, with the owner set
    pub fn define_extension_methods(this: &dyn MethodObject, state: &Extensible) {
        let Ok(extensions) = state.get_extension_instances(&this.class()) else { return };
        for (extension_class, extension_instance) in extensions {
            for (_, method) in CustomMethods::find_methods_from(this, &PropertyObject::Extension(extension_instance)) {
                let extension_class = extension_class.clone();
                let m = method.clone();
                CustomMethods::add_callback_method(
                    this,
                    &method,
                    Arc::new(move |inst: &dyn MethodObject, args: &mut Vec<PhpValue>| {
                        let Some(extension) = inst.property_object("extension_instances", Some(&extension_class)) else {
                            return Ok(PhpValue::Null);
                        };
                        let PropertyObject::Extension(extension) = extension else { return Ok(PhpValue::Null) };
                        let owner = inst.as_owner();
                        Ok(extension.extension().with_owner(owner, || extension.call_method(&m, args)).unwrap_or(PhpValue::Null))
                    }),
                );
            }
        }
    }

    /// Extension::get_classname_without_arguments()
    pub fn classname_without_arguments(extension: &str) -> String {
        Extension::get_classname_without_arguments(extension)
    }

    /// unset(self::$extra_methods[...]) for the class and its subclasses
    fn unset_extra_methods(class: &str) {
        let mut subclasses = ClassInfo::subclasses_for(class, true);
        subclasses.push(class.to_string());
        for subclass in subclasses {
            CustomMethods::unset_extra_methods(&subclass);
        }
    }

    /// `is_subclass_of($class, $parent)` over the class manifest
    fn is_subclass_of(class: &str, parent: &str) -> bool {
        let anc = ClassInfo::ancestry(class);
        anc.len() > 1 && anc[..anc.len() - 1].iter().any(|(l, _)| *l == parent.to_lowercase())
    }

    fn strings(v: Option<ConfigValue>) -> Vec<String> {
        match v {
            Some(ConfigValue::Array(a)) => a
                .iter()
                .filter(|(_, v)| !v.is_empty() && !matches!(v, ConfigValue::Bool(false)))
                .map(|(_, v)| v.to_php_string())
                .collect(),
            _ => vec![],
        }
    }

    /// add_extension($class, $extension)
    pub fn add_extension(class: &str, extension: &str) -> Result<bool, String> {
        let extension_class = Self::classname_without_arguments(extension);
        if !ClassInfo::exists(&extension_class) {
            return Err(format!("Object::add_extension() - Can't find extension class for \"{extension_class}\""));
        }
        if !Self::is_subclass_of(&extension_class, EXTENSION_CLASS) {
            return Err(format!("Object::add_extension() - Extension \"{extension_class}\" is not a subclass of Extension"));
        }
        // unset some caches
        Self::unset_extra_methods(class);
        let mut value = PhpArray::new();
        value.push(ConfigValue::Str(extension.to_string()));
        Config::for_class(class).merge("extensions", value);
        Injector::inst().unregister_named_object(class);
        Ok(true)
    }

    /// remove_extension($extension) called on `class`
    pub fn remove_extension(class: &str, extension: &str) {
        let flags = Exclude::Flags(Config::EXCLUDE_EXTRA_SOURCES | Config::UNINHERITED);
        let config = match Config::inst().get(class, Some("extensions"), flags) {
            Some(ConfigValue::Array(a)) => a,
            _ => PhpArray::new(),
        };
        let mut found = false;
        let mut kept = PhpArray::new();
        for (k, candidate) in config.iter() {
            let c = candidate.to_php_string();
            // extensions with parameters will be stored in config as ExtensionName("Param").
            if c.eq_ignore_ascii_case(extension) || c.to_lowercase().starts_with(&format!("{}(", extension.to_lowercase())) {
                found = true;
            } else {
                kept.insert(k.clone(), candidate.clone());
            }
        }
        // Don't dirty cache if no changes
        if !found {
            return;
        }
        Config::for_class(class).set("extensions", ConfigValue::Array(kept));
        // Unset singletons
        let _ = Injector::inst().unregister_objects(&[class]);
        // unset some caches
        Self::unset_extra_methods(class);
    }

    /// get_extensions($class, $includeArgumentString)
    pub fn get_extensions(class: &str, include_argument_string: bool) -> Vec<String> {
        let extensions = Self::strings(Config::inst().get(class, Some("extensions"), Exclude::Flags(Config::EXCLUDE_EXTRA_SOURCES)));
        if include_argument_string {
            return extensions;
        }
        extensions.iter().map(|e| Self::classname_without_arguments(e)).collect()
    }

    /// get_extra_config_sources($class): the extension classes of a class's own `extensions` and
    /// the config their get_extra_config() adds; None for an unextendable class or no extensions
    pub fn get_extra_config_sources(class: &str) -> Result<Option<Vec<ExtraConfigSource>>, String> {
        if is_unextendable(class) {
            return Ok(None);
        }
        let extensions = extensions_config(class, Config::EXCLUDE_EXTRA_SOURCES | Config::UNINHERITED);
        if extensions.is_empty() {
            return Ok(None);
        }
        let mut sources = vec![];
        for (_, extension) in extensions {
            let (extension_class, extension_args) = ClassInfo::parse_class_spec(&extension.to_php_string());
            // Strip service name specifier
            let extension_class = extension_class.split('.').find(|s| !s.is_empty()).unwrap_or("").to_string();
            sources.push(ExtraConfigSource::Class(extension_class.clone()));
            if !ClassInfo::exists(&extension_class) {
                return Err(format!("{class} references nonexistent {extension_class} in $extensions"));
            }
            Extension::add_to_class(class, &extension_class, &extension_args);
            for (_, parent) in ClassInfo::ancestry(&extension_class).into_iter().rev() {
                if let Some(extras) = crate::core::config::middleware::extension_middleware::extra_config_of(&parent, class, &extension_args) {
                    if !extras.is_empty() {
                        sources.push(ExtraConfigSource::Config(extras));
                    }
                }
            }
        }
        Ok(Some(sources))
    }

    /// has_extension($class, $requiredExtension, $strict)
    pub fn has_extension(class: &str, required_extension: &str, strict: bool) -> bool {
        let required = Self::classname_without_arguments(required_extension);
        Self::get_extensions(class, false).iter().any(|e| {
            e.eq_ignore_ascii_case(&required)
                || (!strict && Self::is_subclass_of(e, &required))
                // Injector::inst()->get($extension) instanceof $required: the class itself (no Injector overrides)
                || (!strict && Self::is_subclass_of(&ClassInfo::class_name(e), &required))
        })
    }

    /// invokeWithExtensions($method, &...$arguments): the object's own method and extend()
    pub fn invoke_with_extensions(&self, this: &dyn MethodObject, method: &str, arguments: &mut Vec<PhpValue>) -> Result<Vec<PhpValue>, String> {
        let mut result = vec![];
        if let Some(this_result) = this.call_builtin(method, arguments) {
            let this_result = this_result?;
            if this_result != PhpValue::Null {
                result.push(this_result);
            }
        }
        result.extend(self.extend(this, method, arguments)?);
        Ok(result)
    }

    /// extend($method, &...$arguments): the before callbacks, every extension's
    /// invokeExtension() and the after callbacks; the non-null results. The callbacks run once.
    pub fn extend(&self, this: &dyn MethodObject, method: &str, arguments: &mut [PhpValue]) -> Result<Vec<PhpValue>, String> {
        let mut values = vec![];
        let run = |callbacks: &Mutex<HashMap<String, Vec<ExtendCallback>>>, values: &mut Vec<PhpValue>, arguments: &mut [PhpValue]| {
            let list = callbacks.lock().unwrap().get(method).cloned().unwrap_or_default();
            if list.is_empty() {
                return;
            }
            for callback in list.iter().rev() {
                let value = callback(arguments);
                if value != PhpValue::Null {
                    values.push(value);
                }
            }
            callbacks.lock().unwrap().insert(method.to_string(), vec![]);
        };
        run(&self.before_extend_callbacks, &mut values, arguments);
        for (_, instance) in self.get_extension_instances(&this.class())? {
            // Prefer `extend` prefixed methods
            let value = instance.invoke_extension(this.as_owner(), method, arguments);
            if value != PhpValue::Null {
                values.push(value);
            }
        }
        run(&self.after_extend_callbacks, &mut values, arguments);
        Ok(values)
    }

    /// getExtensionInstance($extension): by name, else the instance that is_a() it (an Injector
    /// replacement)
    pub fn get_extension_instance(&self, class: &str, extension: &str) -> Result<Option<Arc<dyn ExtensionInstance>>, String> {
        let instances = self.get_extension_instances(class)?;
        if let Some((_, i)) = instances.iter().find(|(n, _)| n == extension) {
            return Ok(Some(i.clone()));
        }
        Ok(instances.into_iter().find(|(_, i)| is_a(i.class(), extension)).map(|(_, i)| i))
    }

    /// hasExtension($extension) (the instance method; has_extension() is the static one)
    pub fn instance_has_extension(&self, class: &str, extension: &str) -> Result<bool, String> {
        Ok(self.get_extension_instance(class, extension)?.is_some())
    }

    /// getExtensionInstances(): the extensions of the class and its parents (root first), from
    /// the Injector, keyed by class name
    pub fn get_extension_instances(&self, class: &str) -> Result<Vec<(String, Arc<dyn ExtensionInstance>)>, String> {
        if let Some(i) = self.extension_instances.lock().unwrap().as_ref() {
            return Ok(i.clone());
        }
        let mut instances: Vec<(String, Arc<dyn ExtensionInstance>)> = vec![];
        for (_, ancestor) in ClassInfo::ancestry(class) {
            if is_unextendable(&ancestor) {
                continue;
            }
            for (_, extension) in extensions_config(&ancestor, Config::UNINHERITED | Config::EXCLUDE_EXTRA_SOURCES) {
                // Allow removing extensions via yaml config by setting named extension config to null
                let Some(extension) = extension_string(&extension) else { continue };
                let mut name = extension.as_str();
                // Allow service names of the form "%$ServiceName"
                if let Some(n) = name.strip_prefix("%$") {
                    name = n;
                }
                let mut name = name.split('(').find(|s| !s.is_empty()).unwrap_or("").trim().to_string();
                if ClassInfo::exists(&name) {
                    name = ClassInfo::class_name(&name);
                }
                let instance = extension_service(&extension)?;
                match instances.iter_mut().find(|(n, _)| *n == name) {
                    Some(slot) => slot.1 = instance,
                    None => instances.push((name, instance)),
                }
            }
        }
        *self.extension_instances.lock().unwrap() = Some(instances.clone());
        Ok(instances)
    }
}

#[allow(dead_code)]
fn key(i: i64) -> Key {
    Key::Int(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: &str = "SilverStripe\\Security\\Group";
    const M: &str = "SilverStripe\\Security\\Member";
    const DO: &str = "SilverStripe\\ORM\\DataObject";
    const H: &str = "SilverStripe\\ORM\\Hierarchy\\Hierarchy";

    #[test]
    // The expected extension order comes from PHP on macOS: YAML fragments without Before/After keep the order
    // in which the file system lists the config files (Symfony Finder, unsorted), which is sorted on APFS but
    // not on other file systems, so PHP and Rust both give another order there.
    #[cfg_attr(not(target_os = "macos"), ignore)]
    fn statics_like_php() {
        let _lock = Config::test_lock();
        let base = [
            "SilverStripe\\Assets\\Shortcodes\\FileLinkTracking",
            "SilverStripe\\Assets\\AssetControlExtension",
            "SilverStripe\\CMS\\Model\\SiteTreeLinkTracking",
            "SilverStripe\\Versioned\\RecursivePublishable",
            "SilverStripe\\Versioned\\VersionedStateExtension",
        ];
        let mut group = base.to_vec();
        group.extend([H, "SilverStripe\\Security\\InheritedPermissionFlusher"]);
        assert_eq!(Extensible::get_extensions(G, false), group);

        let sources = Extensible::get_extra_config_sources(G).unwrap().unwrap();
        let has_one: PhpArray = [(Key::from_str_key("Parent"), ConfigValue::Str(G.into()))].into_iter().collect();
        let extra: PhpArray = [(Key::from_str_key("has_one"), ConfigValue::Array(has_one))].into_iter().collect();
        assert_eq!(
            sources,
            vec![
                ExtraConfigSource::Class(H.into()),
                ExtraConfigSource::Config(extra),
                ExtraConfigSource::Class("SilverStripe\\Security\\InheritedPermissionFlusher".into()),
            ]
        );
        let do_sources = Extensible::get_extra_config_sources(DO).unwrap().unwrap();
        assert_eq!(do_sources, base.iter().map(|c| ExtraConfigSource::Class(c.to_string())).collect::<Vec<_>>());
        assert_eq!(Extensible::get_extra_config_sources("SilverStripe\\Model\\ModelData").unwrap(), None);

        assert!(Extensible::has_extension(G, H, false));
        assert!(Extensible::has_extension(G, "SilverStripe\\ORM\\Hierarchy\\Hierarchy(\"x\")", false));
        assert!(Extensible::has_extension(G, EXTENSION_CLASS, false));
        assert!(!Extensible::has_extension(M, H, false));

        assert_eq!(
            Extensible::add_extension(M, "Nope\\X").unwrap_err(),
            "Object::add_extension() - Can't find extension class for \"Nope\\X\""
        );
        assert_eq!(
            Extensible::add_extension(M, G).unwrap_err(),
            "Object::add_extension() - Extension \"SilverStripe\\Security\\Group\" is not a subclass of Extension"
        );
        Config::with_config(|| {
            let before = Extensible::get_extensions(M, false);
            assert!(Extensible::add_extension(M, H).unwrap());
            let mut after = before.clone();
            after.push(H.into());
            assert_eq!(Extensible::get_extensions(M, false), after);
            Extensible::remove_extension(M, "silverstripe\\orm\\hierarchy\\hierarchy");
            // PHP: set() of the uninherited list leaves only the class's own extensions
            assert_eq!(
                Extensible::get_extensions(M, false),
                vec![
                    "SilverStripe\\Security\\InheritedPermissionFlusher",
                    "SilverStripe\\Reports\\SecurityReport\\Extensions\\MemberReportExtension",
                    "SilverStripe\\SessionManager\\Extensions\\MemberExtension",
                ]
            );
        });
    }

    struct TestExt {
        base: Extension,
        class: &'static str,
    }

    impl ExtensionInstance for TestExt {
        fn extension(&self) -> &Extension {
            &self.base
        }
        fn class(&self) -> &str {
            self.class
        }
        fn has_method(&self, method: &str) -> bool {
            ["extendOnFoo", "onFoo", "bar"].iter().any(|m| m.eq_ignore_ascii_case(method))
        }
        fn call_method(&self, method: &str, arguments: &mut [PhpValue]) -> Option<PhpValue> {
            let owner = self.base.get_owner().and_then(|o| o.downcast_ref::<String>().cloned()).unwrap_or_default();
            match method.to_lowercase().as_str() {
                "extendonfoo" => {
                    if let Some(PhpValue::Str(s)) = arguments.first_mut() {
                        s.push('!');
                    }
                    Some(PhpValue::Str(format!("{}:{owner}", self.class)))
                }
                "onfoo" => Some(PhpValue::str("plain")),
                "bar" => Some(PhpValue::Null),
                _ => None,
            }
        }
        fn public_methods(&self) -> Vec<String> {
            vec!["extendOnFoo".into(), "onFoo".into(), "bar".into()]
        }
    }

    struct Host {
        ext: Extensible,
    }

    impl MethodObject for Host {
        fn class(&self) -> String {
            G.into()
        }
        fn custom_methods(&self) -> &CustomMethods {
            &self.ext.custom
        }
        fn as_owner(&self) -> Option<crate::core::extension::Owner> {
            Some(Arc::new("host".to_string()))
        }
        fn property_object(&self, property: &str, index: Option<&str>) -> Option<PropertyObject> {
            (property == "extension_instances")
                .then(|| self.ext.get_extension_instance(&self.class(), index?).ok().flatten().map(PropertyObject::Extension))
                .flatten()
        }
        fn define_methods(&self) {
            Extensible::define_methods(self, &self.ext);
        }
        fn as_method_object(&self) -> &dyn MethodObject {
            self
        }
    }

    #[test]
    // The expected extension order comes from PHP on macOS: YAML fragments without Before/After keep the order
    // in which the file system lists the config files (Symfony Finder, unsorted), which is sorted on APFS but
    // not on other file systems, so PHP and Rust both give another order there.
    #[cfg_attr(not(target_os = "macos"), ignore)]
    fn extend_calls_extensions_and_callbacks() {
        let _lock = Config::test_lock();
        Injector::nest();
        for c in Extensible::get_extensions(G, false) {
            let class: &'static str = Box::leak(c.clone().into_boxed_str());
            let service: crate::core::injector::factory::Service = Arc::new(ExtensionService(Arc::new(TestExt { base: Extension::new(), class })));
            Injector::inst().register_service(service, &c, None);
        }
        let host = Host { ext: Extensible::new() };
        host.ext.before_extending("onFoo", Arc::new(|_: &mut [PhpValue]| PhpValue::str("before")));
        host.ext.after_extending("onFoo", Arc::new(|_: &mut [PhpValue]| PhpValue::Null));
        let mut args = vec![PhpValue::str("a")];
        let values = host.ext.extend(&host, "onFoo", &mut args).unwrap();
        assert_eq!(values.len(), 8);
        assert_eq!(values[0], PhpValue::str("before"));
        assert_eq!(values[1], PhpValue::str("SilverStripe\\Assets\\Shortcodes\\FileLinkTracking:host"));
        assert_eq!(args[0], PhpValue::str("a!!!!!!!"));
        // the callbacks run once
        assert_eq!(host.ext.extend(&host, "onFoo", &mut args).unwrap().len(), 7);
        assert!(host.ext.instance_has_extension(G, H).unwrap());
        assert!(host.ext.instance_has_extension(G, "silverstripe\\orm\\hierarchy\\hierarchy").unwrap());
        // the extension methods are custom methods of the owner
        assert!(CustomMethods::has_method(&host, "BAR"));
        assert_eq!(CustomMethods::call(&host, "onfoo", vec![]).unwrap(), PhpValue::str("plain"));
        CustomMethods::unset_extra_methods(G);
        Injector::unnest();
    }
}
