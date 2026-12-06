//! `SilverStripe\Core\Config\CoreConfigFactory` – builds the core config collection: the YAML
//! files of every module's `_config` directory (in the module manifest's order) with the default
//! Only/Except rules.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use std::sync::Arc;

use ::config::collections::cached_config_collection::CachedConfigCollection;
use ::config::collections::delta_config_collection::DeltaConfigCollection;
use ::config::collections::memory_config_collection::MemoryConfigCollection;
use ::config::middleware::middleware_aware::MiddlewareAware;
use ::config::transformer::private_static_transformer::{PrivateStaticTransformer, ReflectionClass, ReflectionProperty};
use ::config::transformer::yaml_transformer::YamlTransformer;
use ::config::value::ConfigValue;

use crate::core::config::config::Config;
use crate::core::config::middleware::extension_middleware::ExtensionMiddleware;
use crate::core::config::middleware::inheritance_middleware::InheritanceMiddleware;
use crate::core::environment::Environment;
use crate::core::temp_folder::TempFolder;
use crate::manifest::class_manifest::ClassManifest;
use crate::manifest::module_manifest::ModuleManifest;
use crate::manifest::static_config_reader::{StaticConfigReader, Value};
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\Config\CoreConfigFactory`: builds the core config collection from the static class config and the YAML of the modules.
pub struct CoreConfigFactory {
    /// BASE_PATH
    pub base_path: String,
    /// Kernel::getEnvironment()
    pub environment: String,
}

/// $envvarset($var, $value = null)
fn envvarset(var: &str, value: Option<&ConfigValue>) -> bool {
    let Some(actual) = Environment::get_env(var) else { return false };
    match value.filter(|v| !v.is_empty()) {
        Some(v) => matches!((&actual, v), (PhpValue::Str(a), ConfigValue::Str(b)) if a == b),
        None => true,
    }
}

/// $constantdefined($const, $value = null): no PHP constants are defined in Rust
fn constantdefined(_c: &str, _value: Option<&ConfigValue>) -> bool {
    false
}

/// The statics the kernel's boot has set to an object by the time the config is built
/// (ReflectionProperty::getValue() reads the current value)
const RUNTIME_OBJECT_STATICS: [(&str, &str); 2] = [
    ("SilverStripe\\Core\\Manifest\\ModuleLoader", "instance"),
    ("SilverStripe\\View\\ThemeResourceLoader", "instance"),
];

/// TEMP_PATH: SS_TEMP_PATH (relative to the base path) or TempFolder::getTempFolder(BASE_PATH)
fn temp_path(base: &str) -> Result<String, String> {
    match Environment::get_env("SS_TEMP_PATH") {
        Some(PhpValue::Str(p)) if !p.is_empty() => Ok(if p.trim_start_matches('/') == p { format!("{base}/{p}") } else { p }),
        _ => TempFolder::get_temp_folder(base),
    }
}

/// ReflectionClass of a manifest class: its static properties with their evaluated defaults
fn reflect(reader: &StaticConfigReader, class: &str) -> Option<ReflectionClass> {
    let decl = reader.get(class)?;
    if decl.kind != "class" || !reader.type_exists(class) {
        return None;
    }
    let static_properties = reader
        .statics(class)
        .into_iter()
        .map(|(p, _declaring)| ReflectionProperty {
            name: p.name.clone(),
            is_private: p.is_private,
            doc_comment: p.doc.clone(),
            value: match &p.default {
                _ if RUNTIME_OBJECT_STATICS.contains(&(decl.name.as_str(), p.name.as_str())) => None,
                None => Some(ConfigValue::Null),
                Some(e) => match reader.eval(e, &decl.name, 0) {
                    Value::V(v) => Some(v),
                    Value::Object => None,
                },
            },
        })
        .collect();
    Some(ReflectionClass { name: decl.name.clone(), file_name: decl.file.to_string_lossy().into_owned(), static_properties })
}

impl CoreConfigFactory {
    /// `__construct()`: a factory for the given base path and environment type (dev/test/live).
    pub fn new(base_path: &str, environment: &str) -> CoreConfigFactory {
        CoreConfigFactory { base_path: base_path.trim_end_matches('/').to_string(), environment: environment.to_string() }
    }

    /// createRoot(): the cached root config, its core built on first use; nested configs are
    /// DeltaConfigCollections
    pub fn create_root(&self, modules: ModuleManifest) -> CachedConfigCollection {
        let mut instance = CachedConfigCollection::create();
        instance.set_nest_factory(Arc::new(|collection: &MemoryConfigCollection| {
            Box::new(DeltaConfigCollection::create_from_collection(collection, Config::NO_DELTAS)) as Box<dyn ::config::collections::config_collection_interface::ConfigCollectionInterface>
        }));
        let factory = CoreConfigFactory { base_path: self.base_path.clone(), environment: self.environment.clone() };
        instance.set_collection_creator(Arc::new(move || factory.create_core(&modules)));
        instance
    }

    /// createCore(): the inheritance and extension middlewares over the YAML layer (the
    /// PrivateStaticTransformer layer, PHP's `private static` values, lives in the Rust structs)
    pub fn create_core(&self, modules: &ModuleManifest) -> MemoryConfigCollection {
        let mut config = MemoryConfigCollection::new();
        let middlewares: Vec<Box<dyn ::config::middleware::middleware::Middleware>> = vec![
            Box::new(InheritanceMiddleware::new(Config::UNINHERITED)),
            Box::new(ExtensionMiddleware::new(Config::EXCLUDE_EXTRA_SOURCES)),
        ];
        let _ = config.set_middlewares(middlewares);
        let mut statics = self.build_static_transformer();
        let mut yaml = self.build_yaml_transformer(modules);
        config.transform(&mut [&mut statics, &mut yaml]);
        config
    }

    /// buildStaticTransformer(): the private statics of the manifest's classes
    pub fn build_static_transformer(&self) -> PrivateStaticTransformer {
        let mut reader = StaticConfigReader::new(Path::new(&self.base_path));
        // the constants defined before the config is built (includes/constants.php)
        reader.define("BASE_PATH", ConfigValue::Str(self.base_path.clone()));
        if let Ok(t) = temp_path(&self.base_path) {
            reader.define("TEMP_PATH", ConfigValue::Str(t));
        }
        let reader = Rc::new(reader);
        PrivateStaticTransformer::new(
            Box::new(|| ClassManifest::inst().get_class_names()),
            Box::new(move |class| reflect(&reader, class)),
        )
    }

    /// buildYamlTransformer(): every module's `_config` directory
    pub fn build_yaml_transformer(&self, modules: &ModuleManifest) -> YamlTransformer {
        let dirs: Vec<PathBuf> = modules
            .get_modules()
            .map(|m| PathBuf::from(format!("{}/_config", m.get_path())))
            .filter(|p| p.is_dir())
            .collect();
        self.build_yaml_transformer_for_path(&dirs, modules.clone())
    }

    /// buildYamlTransformerForPath($dirs)
    pub fn build_yaml_transformer_for_path(&self, dirs: &[PathBuf], modules: ModuleManifest) -> YamlTransformer {
        let mut t = YamlTransformer::new(&self.base_path, YamlTransformer::find_files(dirs));
        let env = self.environment.to_lowercase();
        t.add_rule("classexists", Box::new(|class, _| ClassManifest::inst().has_class(&class.to_php_string())))
            .add_rule("envvarset", Box::new(|var, value| envvarset(&var.to_php_string(), value)))
            .add_rule("constantdefined", Box::new(|c, value| constantdefined(&c.to_php_string(), value)))
            .add_rule(
                "envorconstant",
                Box::new(|name, value| {
                    let n = name.to_php_string();
                    envvarset(&n, value) || constantdefined(&n, value)
                }),
            )
            .add_rule("environment", Box::new(move |e, _| e.to_php_string().to_lowercase() == env))
            .add_rule("moduleexists", Box::new(move |m, _| modules.module_exists(&m.to_php_string())))
            // extension_loaded(): the PHP extensions have no Rust counterpart
            .add_rule("extensionloaded", Box::new(|_, _| false));
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::config::collections::config_collection_interface::ConfigCollectionInterface;

    /// Writes the YAML layer as JSON ({found, docs, config}) to $SS_CONFIG_DUMP, for comparing with PHP
    #[test]
    #[ignore]
    fn dump_yaml_config() {
        let Ok(out) = std::env::var("SS_CONFIG_DUMP") else { return };
        let base = crate::default_base_path().to_string_lossy().into_owned();
        let modules = ModuleManifest::new(&base);
        let factory = CoreConfigFactory::new(&base, "live");
        let found: Vec<String> = modules.get_modules().map(|m| format!("{:?}", m.get_name())).collect();
        let docs: Vec<String> = factory
            .build_yaml_transformer(&modules)
            .get_sorted_yaml_documents()
            .unwrap()
            .iter()
            .map(|d| format!("{:?}", d.name()))
            .collect();
        let config = factory.create_core(&modules);
        let json = format!(
            "{{\"found\":[{}],\"docs\":[{}],\"config\":{}}}",
            found.join(","),
            docs.join(","),
            ConfigValue::Array(config.get_all().into_iter().map(|(k, v)| (::config::value::Key::Str(k), v)).collect()).to_json()
        );
        std::fs::write(out, json).unwrap();
    }

    /// Writes the full core config ({classes, config}) to $SS_CONFIG_FULL_DUMP
    #[test]
    #[ignore]
    fn dump_full_config() {
        let Ok(out) = std::env::var("SS_CONFIG_FULL_DUMP") else { return };
        let base = crate::default_base_path().to_string_lossy().into_owned();
        let modules = ModuleManifest::new(&base);
        let config = CoreConfigFactory::new(&base, "live").create_core(&modules);
        let classes: Vec<String> = ClassManifest::inst().get_class_names().iter().map(|c| format!("{c:?}")).collect();
        use ::config::collections::config_collection_interface::Exclude;
        let mut probe = vec![];
        for c in ClassManifest::inst().get_class_names() {
            let get = |e: Exclude| config.get(&c, None, e).unwrap().to_json();
            probe.push(format!("{c:?}:[{},{},{}]", get(Exclude::NONE), get(Exclude::Flags(1)), get(Exclude::Flags(4))));
        }
        let all = ConfigValue::Array(config.get_all().into_iter().map(|(k, v)| (::config::value::Key::Str(k), v)).collect()).to_json();
        std::fs::write(out, format!("{{\"classes\":[{}],\"config\":{all},\"probe\":{{{}}}}}", classes.join(","), probe.join(","))).unwrap();
    }
}
