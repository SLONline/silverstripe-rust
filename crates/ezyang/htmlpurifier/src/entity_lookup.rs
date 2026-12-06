//! `HTMLPurifier_EntityLookup`: object that provides entity lookup table from entity name to character

pub mod entities_ser;

use std::collections::HashMap;
use std::rc::Rc;

/// `HTMLPurifier_EntityLookup`
#[derive(Debug, Default)]
pub struct EntityLookup {
    /// Assoc array of entity name to character represented.
    pub table: HashMap<&'static str, &'static str>,
}

thread_local! {
    static INSTANCE: Rc<EntityLookup> = {
        let mut l = EntityLookup::default();
        l.setup();
        Rc::new(l)
    };
}

impl EntityLookup {
    /// Sets up the entity lookup table from the serialized file contents.
    pub fn setup(&mut self) {
        self.table = entities_ser::TABLE.iter().copied().collect();
    }
    /// Retrieves sole instance of the object.
    pub fn instance() -> Rc<EntityLookup> {
        INSTANCE.with(|i| i.clone())
    }
}
