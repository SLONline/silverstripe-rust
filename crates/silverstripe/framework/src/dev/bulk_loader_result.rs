//! `SilverStripe\Dev\BulkLoader_Result` – the created, updated and deleted records of an import.

/// One change: (ID, ClassName, Message)
#[derive(Clone, Debug, Default)]
pub struct Change {
    /// the record's ID
    pub id: i64,
    /// the record's ClassName
    pub class_name: String,
    /// the message of the change
    pub message: String,
}

#[derive(Clone, Debug, Default)]
/// `BulkLoader_Result`: the created, updated and deleted records of an import
pub struct BulkLoaderResult {
    created: Vec<Change>,
    updated: Vec<Change>,
    deleted: Vec<Change>,
}

impl BulkLoaderResult {
    /// An empty result
    pub fn new() -> BulkLoaderResult {
        BulkLoaderResult::default()
    }

    /// CreatedCount()
    pub fn created_count(&self) -> usize {
        self.created.len()
    }

    /// UpdatedCount()
    pub fn updated_count(&self) -> usize {
        self.updated.len()
    }

    /// DeletedCount()
    pub fn deleted_count(&self) -> usize {
        self.deleted.len()
    }

    /// addCreated()
    pub fn add_created(&mut self, id: i64, class_name: &str, message: &str) {
        self.created.push(Change { id, class_name: class_name.into(), message: message.into() });
    }

    /// addUpdated()
    pub fn add_updated(&mut self, id: i64, class_name: &str, message: &str) {
        self.updated.push(Change { id, class_name: class_name.into(), message: message.into() });
    }

    /// addDeleted()
    pub fn add_deleted(&mut self, id: i64, class_name: &str, message: &str) {
        self.deleted.push(Change { id, class_name: class_name.into(), message: message.into() });
    }
}
