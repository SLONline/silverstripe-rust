//! SilverStripe\Core\Manifest\ClassManifest – the classes of all modules, found the way PHP finds them:
//! ManifestFileFinder walks the project breadth first (`scandir()` order, i.e. sorted by bytes) and
//! every `*.php` file is parsed for its namespace, `use` imports and class declarations
//! (ClassManifestVisitor). The order of `children` / `descendants` follows that walk, which is the
//! order ClassInfo::subclassesFor() returns (and so the order of dev/build and DBClassName enums).

use std::collections::HashMap;

pub use super::class_manifest_visitor::parse_classes;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One class found by the visitor
#[derive(Clone, Debug)]
pub struct ClassInfoEntry {
    /// Fully qualified class name as declared.
    pub name: String,
    /// The names in the `extends` clause (the parent class), fully qualified.
    pub extends: Vec<String>,
    /// Implemented interfaces.
    pub interfaces: Vec<String>,
    /// Declared `abstract`.
    pub is_abstract: bool,
}

/// `ClassManifest`: the classes, interfaces, traits and enums of all modules and their hierarchy.
#[derive(Default, Debug)]
pub struct ClassManifest {
    /// lowercase class => path
    pub classes: HashMap<String, PathBuf>,
    /// lowercase class => class name as declared
    pub class_names: HashMap<String, String>,
    /// lowercase class => file order index
    order: HashMap<String, usize>,
    /// lowercase parent => [(lowercase child, child)] in discovery order
    children: HashMap<String, Vec<(String, String)>>,
    /// lowercase class => descendants (direct + indirect)
    descendants: HashMap<String, Vec<(String, String)>>,
    /// lowercase interface => [(lowercase class, class)]
    implementors: HashMap<String, Vec<(String, String)>>,
    roots: Vec<(String, String)>,
    abstract_classes: Vec<String>,
    /// lowercase class => the class it extends
    parents: HashMap<String, String>,
    /// lowercase interface => path
    interfaces: HashMap<String, PathBuf>,
    /// lowercase interface => interface name as declared
    interface_names: HashMap<String, String>,
    /// lowercase trait => path
    traits: HashMap<String, PathBuf>,
    /// lowercase trait => trait name as declared
    trait_names: HashMap<String, String>,
    /// lowercase enum => path
    enums: HashMap<String, PathBuf>,
    /// lowercase enum => enum name as declared
    enum_names: HashMap<String, String>,
    /// protected $base
    base: PathBuf,
    /// private $cacheRegenerated
    cache_regenerated: bool,
}

const TEST_ONLY: &str = "silverstripe\\dev\\testonly";

impl ClassManifest {
    /// The manifest of the project at `base` (cached for the process)
    pub fn inst() -> &'static ClassManifest {
        static M: OnceLock<ClassManifest> = OnceLock::new();
        M.get_or_init(|| {
            let mut m = ClassManifest::new(&crate::default_base_path());
            m.init(false, false);
            m
        })
    }

    /// __construct($base, $cacheFactory): no cache factory, the manifest is built in memory
    pub fn new(base: &Path) -> ClassManifest {
        ClassManifest { base: base.to_path_buf(), ..ClassManifest::default() }
    }

    /// the project root the manifest was built from
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// getManifestTimestamp(): null without a cache
    pub fn get_manifest_timestamp(&self, _include_tests: bool) -> Option<i64> {
        None
    }

    /// scheduleFlush(): nothing to schedule without a cache
    pub fn schedule_flush(&self, _include_tests: bool) -> Option<()> {
        None
    }

    /// isFlushScheduled(): null without a cache
    pub fn is_flush_scheduled(&self, _include_tests: bool) -> Option<bool> {
        None
    }

    /// isFlushed(): the manifest was regenerated
    pub fn is_flushed(&self) -> bool {
        self.cache_regenerated
    }

    /// init($includeTests = false, $forceRegen = false): without a cache always regenerate()
    pub fn init(&mut self, include_tests: bool, _force_regen: bool) {
        self.regenerate(include_tests);
    }

    /// getVisitor()
    pub fn get_visitor(&self) -> super::class_manifest_visitor::ClassManifestVisitor {
        super::class_manifest_visitor::ClassManifestVisitor::new()
    }

    /// regenerate($includeTests): reset, find every `*.php` (ManifestFileFinder) and handle it
    pub fn regenerate(&mut self, include_tests: bool) {
        // Reset the manifest so stale info doesn't cause errors.
        *self = ClassManifest { base: std::mem::take(&mut self.base), ..ClassManifest::default() };
        let base = self.base.clone();
        let finder = super::manifest_file_finder::ManifestFileFinder { ignore_tests: !include_tests, include_themes: false };
        finder.find(&base, &mut |basename, pathname, _depth| {
            // name_regex /^[^_].*\.php$/, ignore_files index.php, bin/sake.php
            if basename.starts_with('_') || !basename.ends_with(".php") || basename == "index.php" || basename == "bin/sake.php" {
                return;
            }
            self.handle_file(pathname, include_tests);
        });
        let roots = self.roots.clone();
        for (_, root) in roots {
            self.coalesce_descendants(&root);
        }
        self.cache_regenerated = true;
    }

    /// ClassManifest::handleFile()
    pub fn handle_file(&mut self, pathname: &Path, include_tests: bool) {
        let Ok(src) = std::fs::read(pathname) else { return };
        let src = String::from_utf8_lossy(&src);
        let mut visitor = self.get_visitor();
        visitor.traverse(&src);
        // Merge all found interfaces, traits and enums into their lists
        for (name, _) in visitor.get_interfaces() {
            self.interfaces.insert(name.to_lowercase(), pathname.to_path_buf());
            self.interface_names.insert(name.to_lowercase(), name.clone());
        }
        for name in visitor.get_traits() {
            self.traits.insert(name.to_lowercase(), pathname.to_path_buf());
            self.trait_names.insert(name.to_lowercase(), name.clone());
        }
        for (name, _) in visitor.get_enums() {
            self.enums.insert(name.to_lowercase(), pathname.to_path_buf());
            self.enum_names.insert(name.to_lowercase(), name.clone());
        }
        for info in visitor.get_classes().iter().cloned() {
            let lower = info.name.to_lowercase();
            if self.classes.contains_key(&lower) {
                // PHP throws "There are two files containing the class"
                continue;
            }
            let lower_interfaces: Vec<String> = info.interfaces.iter().map(|i| i.to_lowercase()).collect();
            if !include_tests && lower_interfaces.iter().any(|i| i == TEST_ONLY) {
                continue;
            }
            let n = self.order.len();
            self.order.insert(lower.clone(), n);
            self.classes.insert(lower.clone(), pathname.to_path_buf());
            self.class_names.insert(lower.clone(), info.name.clone());
            if info.is_abstract {
                self.abstract_classes.push(lower.clone());
            }
            if let Some(parent) = info.extends.first() {
                self.parents.insert(lower.clone(), parent.clone());
            }
            if !info.extends.is_empty() {
                let mut last = String::new();
                for ancestor in &info.extends {
                    let la = ancestor.to_lowercase();
                    let list = self.children.entry(la.clone()).or_default();
                    if !list.iter().any(|(l, _)| *l == lower) {
                        list.push((lower.clone(), info.name.clone()));
                    }
                    last = ancestor.clone();
                }
                // If the class extends a core class, add class to roots
                if last.starts_with("SilverStripe\\Control") {
                    let la = last.to_lowercase();
                    if !self.roots.iter().any(|(l, _)| *l == la) {
                        self.roots.push((la, last));
                    }
                }
            } else if !self.roots.iter().any(|(l, _)| *l == lower) {
                self.roots.push((lower.clone(), info.name.clone()));
            }
            for (li, i) in lower_interfaces.iter().zip(info.interfaces.iter()) {
                let list = self.implementors.entry(li.clone()).or_default();
                if !list.iter().any(|(l, _)| *l == lower) {
                    list.push((lower.clone(), info.name.clone()));
                }
                let _ = i;
            }
        }
    }

    /// ClassManifest::coalesceDescendants()
    fn coalesce_descendants(&mut self, class: &str) -> Vec<(String, String)> {
        let lower = class.to_lowercase();
        let Some(children) = self.children.get(&lower).cloned() else { return vec![] };
        if children.is_empty() {
            return vec![];
        }
        let mut out = children.clone();
        for (_, child) in &children {
            for d in self.coalesce_descendants(child) {
                // array_merge with string keys: a later duplicate overwrites in place
                if let Some(e) = out.iter_mut().find(|(l, _)| *l == d.0) {
                    *e = d;
                } else {
                    out.push(d);
                }
            }
        }
        self.descendants.insert(lower, out.clone());
        out
    }

    /// ClassManifest::getDescendantsOf()
    pub fn get_descendants_of(&self, class: &str) -> Vec<String> {
        self.descendants.get(&class.to_lowercase()).map(|d| d.iter().map(|(_, c)| c.clone()).collect()).unwrap_or_default()
    }

    /// ClassManifest::getImplementorsOf()
    pub fn get_implementors_of(&self, interface: &str) -> Vec<String> {
        self.implementors.get(&interface.to_lowercase()).map(|d| d.iter().map(|(_, c)| c.clone()).collect()).unwrap_or_default()
    }

    /// the class name as declared (ClassInfo::class_name())
    pub fn class_name(&self, class: &str) -> Option<&str> {
        self.class_names.get(&class.to_lowercase()).map(|s| s.as_str())
    }

    /// getClassNames(): every class in the order the files were found
    pub fn get_class_names(&self) -> Vec<String> {
        let mut v: Vec<(&usize, &String)> = self.order.iter().map(|(l, n)| (n, l)).collect();
        v.sort_by_key(|(n, _)| **n);
        v.into_iter().map(|(_, l)| self.class_names[l].clone()).collect()
    }

    /// get_parent_class(): the class a manifest class extends
    pub fn get_parent_class(&self, class: &str) -> Option<&str> {
        self.parents.get(&class.to_lowercase()).map(|s| s.as_str())
    }

    /// Whether the class is in the manifest (case-insensitive).
    pub fn has_class(&self, class: &str) -> bool {
        self.classes.contains_key(&class.to_lowercase())
    }

    /// Whether the class is declared `abstract` (case-insensitive).
    pub fn is_abstract(&self, class: &str) -> bool {
        self.abstract_classes.contains(&class.to_lowercase())
    }

    /// getItemPath($name): the file of a class, interface, trait or enum (if it still exists)
    pub fn get_item_path(&self, name: &str) -> Option<&Path> {
        let lower = name.trim_start_matches('\\').to_lowercase();
        [&self.classes, &self.interfaces, &self.traits, &self.enums]
            .into_iter()
            .filter_map(|source| source.get(&lower))
            .find(|p| p.exists())
            .map(|p| p.as_path())
    }

    /// getItemName($name): the class, interface, trait or enum name as declared
    pub fn get_item_name(&self, name: &str) -> Option<&str> {
        let lower = name.to_lowercase();
        [&self.class_names, &self.interface_names, &self.trait_names, &self.enum_names]
            .into_iter()
            .find_map(|source| source.get(&lower))
            .map(|s| s.as_str())
    }

    /// getClasses(): lowercase class => path
    pub fn get_classes(&self) -> &HashMap<String, PathBuf> {
        &self.classes
    }

    /// getTraits(): lowercase trait => path
    pub fn get_traits(&self) -> &HashMap<String, PathBuf> {
        &self.traits
    }

    /// getTraitNames(): lowercase trait => trait
    pub fn get_trait_names(&self) -> &HashMap<String, String> {
        &self.trait_names
    }

    /// getEnums(): lowercase enum => path
    pub fn get_enums(&self) -> &HashMap<String, PathBuf> {
        &self.enums
    }

    /// getEnumNames(): lowercase enum => enum
    pub fn get_enum_names(&self) -> &HashMap<String, String> {
        &self.enum_names
    }

    /// getDescendants(): lowercase class => [lowercase descendant => descendant]
    pub fn get_descendants(&self) -> &HashMap<String, Vec<(String, String)>> {
        &self.descendants
    }

    /// getInterfaces(): lowercase interface => path
    pub fn get_interfaces(&self) -> &HashMap<String, PathBuf> {
        &self.interfaces
    }

    /// getInterfaceNames(): lowercase interface => interface
    pub fn get_interface_names(&self) -> &HashMap<String, String> {
        &self.interface_names
    }

    /// getImplementors(): lowercase interface => [lowercase class => class]
    pub fn get_implementors(&self) -> &HashMap<String, Vec<(String, String)>> {
        &self.implementors
    }

    /// getOwnerModule($class): the module the file of the class is in
    pub fn get_owner_module(&self, class: &str) -> Option<super::module::Module> {
        let path = self.get_item_path(class)?.to_string_lossy().to_string();
        let manifest = super::module_loader::ModuleLoader::inst().get_manifest()?;
        manifest.get_module_by_path(&path).cloned()
    }
}

#[cfg(test)]
mod php_tests {
    /// the order of ClassInfo::subclassesFor(DataObject) on the PHP project
    #[test]
    fn data_object_descendants_print() {
        let base = crate::default_base_path();
        if !base.join("vendor").is_dir() {
            return;
        }
        let t = std::time::Instant::now();
        let mut m = super::ClassManifest::new(&base);
        m.init(false, false);
        eprintln!("{} classes in {:?}", m.classes.len(), t.elapsed());
        // CM_DIR: the sorted name lists (compare with ClassLoader::inst()->getManifest() in PHP)
        if let Ok(dir) = std::env::var("CM_DIR") {
            let write = |name: &str, mut v: Vec<String>| {
                v.sort();
                std::fs::write(format!("{dir}/{name}.txt"), v.join("\n") + "\n").unwrap();
            };
            write("interfaceNames", m.get_interface_names().values().cloned().collect());
            write("traitNames", m.get_trait_names().values().cloned().collect());
            write("enumNames", m.get_enum_names().values().cloned().collect());
            write("classNames", m.get_class_names());
            write("interfaces", m.get_interfaces().iter().map(|(l, p)| format!("{l} {}", p.display())).collect());
        }
        // CM_OUT: every class in manifest order with its descendants (compare with PHP)
        if let Ok(out) = std::env::var("CM_OUT") {
            let mut names: Vec<(&usize, &String)> = m.order.iter().map(|(l, n)| (n, l)).collect();
            names.sort();
            let mut s = String::new();
            for (_, l) in names {
                s += &format!("{} [{}] {}\n", m.class_names[l], m.get_descendants_of(l).join(","), m.get_implementors_of(l).join(","));
            }
            std::fs::write(out, s).unwrap();
        }
    }
}
