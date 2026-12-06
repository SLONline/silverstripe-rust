//! `SilverStripe\Versioned\Versioned_Version`: one row of a record's `_Versions` tables (Versioned::Versions()),
//! with the record of that version as its failover.

use framework::orm::data_object::{DataObject, OrmError, Record};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

use crate::versioned as v;

const MEMBER_CLASS: &str = "SilverStripe\\Security\\Member";

/// `Versioned_Version`.
pub struct VersionedVersion {
    /// the `_Versions` row (ID = RecordID)
    pub record: Record,
    /// the record of the version (`new $className($record)`)
    pub object: DataObject,
}

/// a field of the row
fn rec<'a>(r: &'a Record, k: &str) -> Option<&'a PhpValue> {
    r.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

impl VersionedVersion {
    /// __construct($record)
    pub fn new(mut record: Record) -> VersionedVersion {
        let rid = rec(&record, "RecordID").cloned().unwrap_or(PhpValue::Null);
        match record.iter_mut().find(|(k, _)| k == "ID") {
            Some(e) => e.1 = rid,
            None => record.push(("ID".into(), rid)),
        }
        let class = rec(&record, "ClassName").map(|c| c.to_php_string()).filter(|c| framework::orm::data_object_schema::DataObjectSchema::spec(c).is_some());
        let object = DataObject::hydrated(class.as_deref().unwrap_or(framework::orm::data_object_schema::DATA_OBJECT), record.clone());
        VersionedVersion { record, object }
    }

    fn get(&self, k: &str) -> PhpValue {
        rec(&self.record, k).cloned().unwrap_or(PhpValue::Null)
    }

    /// PublishedClass(): the CSS class of the version
    pub fn published_class(&self) -> &'static str {
        if self.get("WasPublished").truthy() {
            "published"
        } else {
            "internal"
        }
    }

    /// Author(): the member who wrote the version
    pub fn author(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        DataObject::get_by_id(ds, MEMBER_CLASS, self.get("AuthorID").to_int())
    }

    /// Publisher(): the member who published the version (None if it wasn't published)
    pub fn publisher(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        if !self.get("WasPublished").truthy() {
            return Ok(None);
        }
        DataObject::get_by_id(ds, MEMBER_CLASS, self.get("PublisherID").to_int())
    }

    /// Published()
    pub fn published(&self) -> bool {
        self.get("WasPublished").truthy()
    }

    /// LiveVersion(): the version is the published one
    pub fn live_version(&self, ds: &DataStore) -> Result<bool, OrmError> {
        v::is_live_version(ds, &self.object)
    }

    /// LatestDraftVersion(): the version is the one on draft
    pub fn latest_draft_version(&self, ds: &DataStore) -> Result<bool, OrmError> {
        v::is_latest_draft_version(ds, &self.object)
    }

    /// relField($fieldName): a field of the version, or of a relation through the dot syntax
    /// (`Author.Email`): the methods of the version, then the has_one relations of a record
    pub fn rel_field(&self, ds: &DataStore, field_name: &str) -> Result<PhpValue, OrmError> {
        enum Component<'a> {
            Version(&'a VersionedVersion),
            Record(DataObject),
        }
        let mut component = Some(Component::Version(self));
        let mut parts: Vec<&str> = field_name.split('.').collect();
        let field = parts.pop().unwrap_or_default();
        for relation in parts {
            component = match component {
                Some(Component::Version(ver)) => match relation {
                    "Author" => ver.author(ds)?.map(Component::Record),
                    "Publisher" => ver.publisher(ds)?.map(Component::Record),
                    // failover: the has_one relations of the version's record
                    _ if framework::orm::data_object_schema::DataObjectSchema::has_one_component(ver.object.class(), relation).is_some() => {
                        ver.object.get_component(ds, relation)?.map(Component::Record)
                    }
                    _ => return Err(OrmError::logic(format!("{relation} is not a relation/field on SilverStripe\\Versioned\\Versioned_Version"))),
                },
                Some(Component::Record(o)) => {
                    if framework::orm::data_object_schema::DataObjectSchema::has_one_component(o.class(), relation).is_none() {
                        return Err(OrmError::logic(format!("{relation} is not a relation/field on {}", o.class())));
                    }
                    o.get_component(ds, relation)?.map(Component::Record)
                }
                None => None,
            };
        }
        // Bail if the component is null
        Ok(match component {
            None => PhpValue::Null,
            Some(Component::Version(ver)) => match field {
                "PublishedClass" => PhpValue::Str(ver.published_class().into()),
                "Published" => PhpValue::Bool(ver.published()),
                "LiveVersion" => PhpValue::Bool(ver.live_version(ds)?),
                "LatestDraftVersion" => PhpValue::Bool(ver.latest_draft_version(ds)?),
                _ => ver.object.get_field(field),
            },
            Some(Component::Record(o)) => o.get_field(field),
        })
    }
}
