//! `SilverStripe\Core\Injector\InjectionCreator` – `new $class(...$params)`. Rust has no
//! `new $class`: the classes that can be created register a constructor, which also gets the
//! properties and calls of the service spec (PHP sets them right after construction).

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use super::factory::{Factory, InjectorValue, Service};
use super::injector_not_found_exception::InjectorNotFoundException;

/// What a registered constructor builds from
pub struct Instantiation<'a> {
    /// The class to create.
    pub class: &'a str,
    /// The constructor arguments.
    pub params: &'a [InjectorValue],
    /// the spec's `properties` (setX() or `->X =`), converted
    pub properties: &'a [(String, InjectorValue)],
    /// the spec's `calls`, converted
    pub calls: &'a [(String, Vec<InjectorValue>)],
}

/// A registered constructor of a class.
pub type Constructor = fn(&Instantiation) -> Result<Service, String>;

fn registry() -> &'static RwLock<HashMap<String, Constructor>> {
    static R: OnceLock<RwLock<HashMap<String, Constructor>>> = OnceLock::new();
    R.get_or_init(|| RwLock::new(HashMap::new()))
}

/// `SilverStripe\Core\Injector\InjectionCreator`: the default factory, creating classes through their registered constructors.
#[derive(Clone, Copy, Debug, Default)]
pub struct InjectionCreator;

impl InjectionCreator {
    /// Makes a class creatable by the injector
    pub fn register(class: &str, constructor: Constructor) {
        registry().write().unwrap().insert(class.to_lowercase(), constructor);
    }

    /// class_exists() for the injector: a registered class
    pub fn is_registered(class: &str) -> bool {
        registry().read().unwrap().contains_key(&class.to_lowercase())
    }

    /// create() with the spec's properties and calls
    pub fn create_with(&self, inst: &Instantiation) -> Result<Service, String> {
        let constructor = registry().read().unwrap().get(&inst.class.to_lowercase()).copied();
        match constructor {
            Some(c) => c(inst),
            None => Err(InjectorNotFoundException(format!("Class {} does not exist", inst.class)).to_string()),
        }
    }
}

impl Factory for InjectionCreator {
    fn create(&self, class: &str, params: &[InjectorValue]) -> Result<Service, String> {
        self.create_with(&Instantiation { class, params, properties: &[], calls: &[] })
    }
}
