//! `SilverStripe\Versioned\VersionableExtension`: an extension whose own tables (with suffixes, such as Fluent's
//! localised tables) are versioned too. Versioned.versionableExtensions lists them; this site lists none,
//! so Versioned::extendWithSuffix() returns the table unchanged.

/// the extension's methods Versioned calls
pub trait VersionableExtension {
    /// isVersionedTable($table): the table needs versioning
    fn is_versioned_table(&self, table: &str) -> bool;
    /// updateVersionableFields($suffix, &$fields, &$indexes): the fields and indexes of a suffixed table
    fn update_versionable_fields(&self, suffix: &str, fields: &mut Vec<(String, String)>, indexes: &mut Vec<(String, String)>);
    /// extendWithSuffix($table): the table name with the extension's suffix
    fn extend_with_suffix(&self, table: &str) -> String;
}

/// Versioned.versionableExtensions: (extension, suffixes) – empty on this site
pub const VERSIONABLE_EXTENSIONS: &[(&str, &[&str])] = &[];

/// Versioned::extendWithSuffix($table): each versionable extension of the class extends the table name
pub fn extend_with_suffix(class: &str, table: &str, instance: &dyn Fn(&str) -> Option<&'static dyn VersionableExtension>) -> String {
    let mut table = table.to_string();
    for (extension, _) in VERSIONABLE_EXTENSIONS {
        if framework::orm::data_object_schema::DataObjectSchema::has_extension(class, extension) {
            if let Some(ext) = instance(extension) {
                table = ext.extend_with_suffix(&table);
            }
        }
    }
    table
}
