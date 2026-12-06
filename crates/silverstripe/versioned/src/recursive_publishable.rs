//! `SilverStripe\Versioned\RecursivePublishable` – publishRecursive() through an inferred ChangeSet,
//! owned / cascade-deleted object discovery and removal from change sets.
//! `owns` comes from `DataObjectHooks::owns()` of each class in the ancestry.

use framework::intl_date_formatter::{IntlDateFormatter, MEDIUM, SHORT};
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::{db_now, with_fixed_now, DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::i18n::Translator;

use crate::change_set::{self, ChangeSet};
use crate::change_set_item;
use crate::versioned as v;

/// DataObject::mergeRelatedObject(): add an item once (keyed by class and ID), if it is saved
pub fn merge_related_object(list: &mut Vec<DataObject>, item: DataObject) -> bool {
    if item.is_in_db() && !list.iter().any(|o| o.class() == item.class() && o.id() == item.id()) {
        list.push(item);
        return true;
    }
    false
}

/// DataObject::findRelatedObjects($source, true) for the relations of `names`, read in `stage`
/// (the related lists inherit the Versioned stage of the record they come from)
fn find_related_objects(
    ds: &DataStore,
    obj: &DataObject,
    stage: Stage,
    names: &dyn Fn(&DataObject) -> Vec<String>,
    list: &mut Vec<DataObject>,
    recursive: bool,
) -> Result<(), OrmError> {
    // Skip search for unsaved records
    if !obj.is_in_db() {
        return Ok(());
    }
    // relation lists inherit the Versioned.mode of a record read from the _Versions tables
    let mode = v::inherited_mode(ds, obj)?;
    for rel in names(obj) {
        let versioned_mode = |class: &str| mode.as_ref().filter(|_| v::versioned_of(class).is_some());
        let items: Vec<DataObject> = if let Some((class, key, m)) =
            DataObjectSchema::has_many_component(obj.class(), &rel).and_then(|(c, k)| versioned_mode(&c).map(|m| (c, k, m)))
        {
            let table = table_for_field(&class, &key);
            v::select_versions(ds, &class, m, &format!("\"{table}_Versions\".\"{key}\" = ?"), vec![PhpValue::Int(obj.id())], None)?
        } else if let Some((class, m)) =
            DataObjectSchema::has_one_component(obj.class(), &rel).and_then(|c| versioned_mode(&c).map(|m| (c, m)))
        {
            let id = obj.get_field(&format!("{rel}ID")).to_int();
            let base = format!("{}_Versions", DataObjectSchema::base_data_table(&class));
            v::select_versions(ds, &class, m, &format!("\"{base}\".\"RecordID\" = ?"), vec![PhpValue::Int(id)], None)?
        } else if let Some((class, key)) = DataObjectSchema::has_many_component(obj.class(), &rel) {
            let mut l = DataList::create(&class).filter(&key, PhpValue::Int(obj.id()));
            if v::versioned_of(&class).is_some() {
                l = l.in_stage(stage);
            }
            l.to_vec(ds)?
        } else if let Some(class) = DataObjectSchema::has_one_component(obj.class(), &rel) {
            let id = obj.get_field(&format!("{rel}ID")).to_int();
            // a polymorphic has_one: the class is in `{rel}Class`
            let class = if class == framework::orm::data_object_schema::DATA_OBJECT {
                let c = obj.get_field(&format!("{rel}Class")).to_php_string();
                if DataObjectSchema::spec(&c).is_none() {
                    continue;
                }
                c
            } else {
                class
            };
            let mut l = DataList::create(&class);
            if v::versioned_of(&class).is_some() {
                l = l.in_stage(stage);
            }
            l.by_id(ds, id)?.into_iter().collect()
        } else {
            vec![]
        };
        // a many_many through list: each item, then its join record (mergeRelatedObjects(): getJoin())
        let mut items_with_join: Vec<(DataObject, Option<DataObject>)> = items.into_iter().map(|i| (i, None)).collect();
        if items_with_join.is_empty() {
            if let Some(l) = many_many_through(obj, &rel) {
                items_with_join = l.items_with_join(ds, stage)?.into_iter().map(|(i, j)| (i, Some(j))).collect();
            }
        }
        let mut added = vec![];
        for (item, joined) in items_with_join {
            if merge_related_object(list, item.clone()) {
                added.push(item);
            }
            // Add joined record (from many_many through) automatically
            if let Some(j) = joined {
                if merge_related_object(list, j.clone()) {
                    added.push(j);
                }
            }
        }
        // Recurse
        if recursive {
            for item in added {
                find_related_objects(ds, &item, stage, names, list, true)?;
            }
        }
    }
    Ok(())
}

/// the table of the class in the ancestry of `class` that holds `field`
fn table_for_field(class: &str, field: &str) -> String {
    DataObjectSchema::ancestry(class)
        .iter()
        .find(|c| DataObjectSchema::field_spec_uninherited(c, field).is_some())
        .map(|c| DataObjectSchema::table_name(c))
        .unwrap_or_else(|| DataObjectSchema::base_data_table(class))
}

/// config()->get('owns') merged over the class ancestry, then the extensions applied to the class
pub(crate) fn owns(obj: &DataObject) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut add = |r: &str| {
        if !out.iter().any(|x| x == r) {
            out.push(r.to_string());
        }
    };
    for c in DataObjectSchema::ancestry(obj.class()) {
        if let Some(h) = DataObjectSchema::hooks(&c) {
            h.owns().iter().for_each(|r| add(r));
        }
    }
    for e in DataObjectSchema::extensions(obj.class()) {
        e.owns().iter().for_each(|r| add(r));
    }
    out
}

/// `$obj->$relation()` of a many_many `through` relation an extension adds
fn many_many_through(obj: &DataObject, rel: &str) -> Option<framework::orm::many_many_through_list::ManyManyThroughList> {
    DataObjectSchema::extensions(obj.class()).into_iter().find_map(|e| e.many_many_through(obj, rel))
}

/// findOwned(): objects in the `owns` relations, recursively (read in the stage of `obj`)
pub fn find_owned(ds: &DataStore, obj: &DataObject, stage: Stage) -> Result<Vec<DataObject>, OrmError> {
    find_owned_with(ds, obj, stage, true)
}

/// findOwned($recursive)
pub fn find_owned_with(ds: &DataStore, obj: &DataObject, stage: Stage, recursive: bool) -> Result<Vec<DataObject>, OrmError> {
    let mut list = vec![];
    find_related_objects(ds, obj, stage, &owns, &mut list, recursive)?;
    Ok(list)
}

/// config()->get('owned_by') merged over the class ancestry
fn owned_by(obj: &DataObject) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for c in DataObjectSchema::ancestry(obj.class()) {
        if let Some(h) = DataObjectSchema::hooks(&c) {
            for r in h.owned_by() {
                if !out.iter().any(|x| x == r) {
                    out.push(r.to_string());
                }
            }
        }
    }
    out
}

/// one rule of lookupReverseOwners(): the class whose `owns` relation holds the owned class
#[derive(Clone, Debug)]
pub struct ReverseOwner {
    /// The owner class.
    pub class: String,
    /// The `owns` relation of the owner class.
    pub relation: String,
}

/// lookupReverseOwners(): owned class → the classes (and relations) whose own `owns` config names it
pub fn lookup_reverse_owners() -> Vec<(String, Vec<ReverseOwner>)> {
    let mut lookup: Vec<(String, Vec<ReverseOwner>)> = vec![];
    for class in DataObjectSchema::registered_classes() {
        // skip DataObject; every DataObject is RecursivePublishable
        if class == framework::orm::data_object_schema::DATA_OBJECT {
            continue;
        }
        // Check owned objects for this class (Config::UNINHERITED)
        let Some(hooks) = DataObjectSchema::hooks(class) else { continue };
        for owned in hooks.owns() {
            // Find owned class (getRelationClass()); skip custom methods and polymorphic relations
            let owned_class = DataObjectSchema::has_one_component(class, owned)
                .or_else(|| DataObjectSchema::has_many_component(class, owned).map(|(c, _)| c))
                .or_else(|| DataObjectSchema::many_many_component(class, owned).map(|m| m.child_class));
            let Some(owned_class) = owned_class.filter(|c| c != framework::orm::data_object_schema::DATA_OBJECT) else { continue };
            let rule = ReverseOwner { class: class.to_string(), relation: owned.to_string() };
            match lookup.iter_mut().find(|(c, _)| *c == owned_class) {
                Some((_, rules)) => rules.push(rule),
                None => lookup.push((owned_class, vec![rule])),
            }
        }
    }
    lookup
}

/// inferReciprocalComponent($ownerClass, $ownerRelation): the records of the owner class whose relation holds
/// `obj` (a has_one pointing at it, a has_many it belongs to, a many_many it is in), read in `stage`
fn infer_reciprocal_component(ds: &DataStore, obj: &DataObject, owner_class: &str, relation: &str, stage: Stage) -> Result<Vec<DataObject>, OrmError> {
    let staged = |l: DataList| if v::versioned_of(owner_class).is_some() { l.in_stage(stage) } else { l };
    if DataObjectSchema::has_one_component(owner_class, relation).is_some() {
        // has_one: the owners pointing to this record
        return staged(DataList::create(owner_class).filter(&format!("{relation}ID"), PhpValue::Int(obj.id()))).to_vec(ds);
    }
    if let Some((_, key)) = DataObjectSchema::has_many_component(owner_class, relation) {
        // has_many: the owner this record belongs to
        let id = obj.get_field(&key).to_int();
        return Ok(staged(DataList::create(owner_class)).by_id(ds, id)?.into_iter().collect());
    }
    if let Some(m) = DataObjectSchema::many_many_component(owner_class, relation) {
        // many_many: the owners joined to this record
        let rows = ds
            .prepared(&format!("SELECT \"{}\" FROM \"{}\" WHERE \"{}\" = ?", m.parent_field, m.join, m.child_field), &[PhpValue::Int(obj.id())])
            .map_err(OrmError::db)?;
        let mut out = vec![];
        for r in rows {
            let id = r.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            out.extend(staged(DataList::create(owner_class)).by_id(ds, id)?);
        }
        return Ok(out);
    }
    Ok(vec![])
}

/// findOwners($recursive): the objects that own this one (`owned_by` relations and the reverse of other
/// classes' `owns`), read in `stage`
pub fn find_owners(ds: &DataStore, obj: &DataObject, stage: Stage, recursive: bool) -> Result<Vec<DataObject>, OrmError> {
    let mut list = vec![];
    // Build reverse lookup for ownership
    let rules = lookup_reverse_owners();
    find_owners_recursive(ds, obj, stage, recursive, &mut list, &rules)?;
    Ok(list)
}

/// findOwnersRecursive()
pub fn find_owners_recursive(
    ds: &DataStore,
    obj: &DataObject,
    stage: Stage,
    recursive: bool,
    list: &mut Vec<DataObject>,
    lookup: &[(String, Vec<ReverseOwner>)],
) -> Result<(), OrmError> {
    // First pass: find objects that are explicitly owned_by (e.g. custom relationships)
    let mut owners = vec![];
    find_related_objects(ds, obj, stage, &owned_by, &mut owners, false)?;
    // Second pass: Find owners via reverse lookup list if possible
    if obj.is_in_db() {
        let ancestry = DataObjectSchema::ancestry(obj.class());
        for (owned_class, class_lookups) in lookup {
            // Skip owners of other objects
            if !ancestry.contains(owned_class) {
                continue;
            }
            for rule in class_lookups {
                for o in infer_reciprocal_component(ds, obj, &rule.class, &rule.relation, stage)? {
                    merge_related_object(&mut owners, o);
                }
            }
        }
    }
    // Merge all objects into the main list
    let mut new_items = vec![];
    for o in owners {
        if merge_related_object(list, o.clone()) {
            new_items.push(o);
        }
    }
    // If recursing, iterate over all newly added items
    if recursive {
        for item in new_items {
            find_owners_recursive(ds, &item, stage, true, list, lookup)?;
        }
    }
    Ok(())
}

/// hasOwned(): one of the `owns` relations of the record holds an existing object
pub fn has_owned(ds: &DataStore, obj: &DataObject, stage: Stage) -> Result<bool, OrmError> {
    if !obj.is_in_db() {
        return Ok(false);
    }
    Ok(!find_owned_with(ds, obj, stage, false)?.is_empty())
}

/// DataObject::findCascadeDeletes(true)
pub fn find_cascade_deletes(ds: &DataStore, obj: &DataObject, stage: Stage) -> Result<Vec<DataObject>, OrmError> {
    let mut list = vec![];
    find_related_objects(ds, obj, stage, &|o| o.cascade_deletes(), &mut list, true)?;
    Ok(list)
}

/// unlinkDisownedObjects($source, $targetStage): after publishing (or a rollback), objects which used to be
/// owned through a has_many relation are disconnected from this object (`ForeignKeyID = 0`) in the target stage
pub fn unlink_disowned_objects(ds: &DataStore, source: &DataObject, target_stage: Stage) -> Result<(), OrmError> {
    let owned_has_many: Vec<String> =
        owns(source).into_iter().filter(|r| DataObjectSchema::has_many_component(source.class(), r).is_some()).collect();
    if owned_has_many.is_empty() {
        return Ok(());
    }
    // Make sure the record exists at all
    if !source.is_in_db() {
        return Err(OrmError::logic("$source parameter provided was not a valid stage, version, or saved record"));
    }
    // Unlink each relationship
    for relationship in owned_has_many {
        unlink_disowned_relationship(ds, source, target_stage, &relationship)?;
    }
    Ok(())
}

/// unlinkDisownedRelationship($source, $targetStage, $relationship): unlink the records of the target stage that
/// point to this object but are not in the relation of the source record
pub fn unlink_disowned_relationship(ds: &DataStore, owner: &DataObject, target_stage: Stage, relationship: &str) -> Result<(), OrmError> {
    let Some((join_class, join_field)) = DataObjectSchema::has_many_component(owner.class(), relationship) else { return Ok(()) };
    // Skip unversioned relationships
    if v::versioned_of(&join_class).is_none() {
        return Ok(());
    }
    // Find table and field to join on (`{rel}ID` of the remote has_one; polymorphic when it points at DataObject)
    let rel = join_field.strip_suffix("ID").unwrap_or(&join_field).to_string();
    let polymorphic = DataObjectSchema::has_one_component(&join_class, &rel).as_deref() == Some(framework::orm::data_object_schema::DATA_OBJECT);
    let join_table = table_for_field(&join_class, &join_field);
    let target_table = DataObjectSchema::stage_table(&DataObjectSchema::table_class(&join_table).unwrap_or(join_class.clone()), target_stage);
    // Query the source for the list of items to NOT remove
    let mut owned = vec![];
    find_related_objects(ds, owner, Stage::Draft, &|_| vec![relationship.to_string()], &mut owned, false)?;
    let keep: Vec<String> = owned.iter().map(|o| o.id().to_string()).collect();
    let not_in = if keep.is_empty() { String::new() } else { format!(" AND \"{target_table}\".\"ID\" NOT IN ({})", keep.join(", ")) };
    let (sql, params) = if polymorphic {
        (
            format!(
                "UPDATE \"{target_table}\" SET \"{rel}ID\" = ?, \"{rel}Class\" = ? WHERE (\"{target_table}\".\"{rel}ID\" = ?) AND (\"{target_table}\".\"{rel}Class\" = ?){not_in}"
            ),
            vec![PhpValue::Int(0), PhpValue::Null, PhpValue::Int(owner.id()), PhpValue::Str(owner.class().to_string())],
        )
    } else {
        (
            format!("UPDATE \"{target_table}\" SET \"{join_field}\" = ? WHERE (\"{target_table}\".\"{join_field}\" = ?){not_in}"),
            vec![PhpValue::Int(0), PhpValue::Int(owner.id())],
        )
    };
    ds.prepared_exec(&sql, &params).map_err(OrmError::db)?;
    Ok(())
}

/// publishRecursive(): publish this object and its owned objects through a new inferred ChangeSet
pub fn publish_recursive(ds: &DataStore, owner: &mut DataObject, i18n: &Translator) -> Result<bool, OrmError> {
    let now = db_now();
    with_fixed_now(&now, || {
        // get the last published version (passed to the hooks in PHP)
        if v::versioned_of(owner.class()).is_some() && v::is_published(ds, owner)? {
            v::get_by_stage(&owner.base_class(), Stage::Live).by_id(ds, owner.id())?;
        }
        owner.invoke_with_extensions(ds, "onBeforePublishRecursive")?;

        // Create a new changeset for this item and publish it
        let mut changeset = DataObject::create(ds, change_set::CLASS);
        changeset.set(ds, "IsInferred", PhpValue::Bool(true));

        // Keep the inferred ChangeSet name within the Varchar(255) limit on ChangeSet.Name
        let mut title = owner.get_str("Title");
        let created = nice(&now, &i18n.locale);
        let key = "SilverStripe\\Versioned\\RecursivePublishable.INFERRED_TITLE";
        let default = "Generated by publish of '{title}' at {created}";
        let empty = i18n.t(key, default, &[("title", String::new()), ("created", created.clone())]);
        let limit = 255 - empty.chars().count() as i64;
        if limit > 0 && title.chars().count() as i64 > limit {
            title = title.chars().take((limit - 1) as usize).collect::<String>() + "…";
        }
        changeset.set(ds, "Name", PhpValue::Str(i18n.t(key, default, &[("title", title), ("created", created)])));
        changeset.write(ds)?;
        ChangeSet::add_object(ds, &mut changeset, owner)?;

        let result = ChangeSet::publish(ds, &mut changeset, true)?;
        if !result {
            return Ok(result);
        }
        owner.invoke_with_extensions(ds, "onAfterPublishRecursive")?;
        Ok(result)
    })
}

/// deleteFromChangeSets(): remove this record from any change sets, then sync them
pub fn delete_from_change_sets(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let mut ids: Vec<i64> = vec![];
    // Remove all ChangeSetItems matching this record
    for mut item in change_set_item::get_for_object(owner).to_vec(ds)? {
        let id = item.get_field("ChangeSetID").to_int();
        if !ids.contains(&id) {
            ids.push(id);
        }
        item.delete(ds)?;
    }
    // Sync all affected changesets
    if !ids.is_empty() {
        for mut cs in ChangeSet::list().by_ids(&ids).to_vec(ds)? {
            ChangeSet::sync(ds, &mut cs)?;
        }
    }
    Ok(true)
}

/// DBDatetime::Nice() of a stored datetime in the current locale (MEDIUM date, SHORT time)
fn nice(value: &str, locale: &str) -> String {
    match chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        Ok(d) => IntlDateFormatter::create(locale, MEDIUM, SHORT).format(&d),
        Err(_) => String::new(),
    }
}

/// rollbackRecursive($version): roll the draft back to `version` (None: the record as it is) and the
/// owned objects to their state at that time; returns the record in draft
pub fn rollback_recursive(ds: &DataStore, owner: &mut DataObject, version: Option<v::VersionRef>) -> Result<Option<DataObject>, OrmError> {
    owner.invoke_with_extensions(ds, "onBeforeRollbackRecursive")?;
    v::rollback_single(ds, owner, version.clone())?;
    // Rollback relations on this item (works on unversioned records too)
    let rolled_back = v::get_at_version(ds, owner, version.clone())?;
    if let Some(mut rb) = rolled_back {
        rollback_relations(ds, &rb, version)?;
        // Unlink any objects disowned as a result of this action
        unlink_disowned_objects(ds, &rb, Stage::Draft)?;
        rb.invoke_with_extensions(ds, "onAfterRollbackRecursive")?;
    }
    // Get rolled back version on draft
    v::get_at_version(ds, owner, Some(v::VersionRef::Stage(Stage::Draft)))
}

/// rollbackRelations($version): roll back the directly owned objects (read like the record's relations)
pub fn rollback_relations(ds: &DataStore, owner: &DataObject, version: Option<v::VersionRef>) -> Result<(), OrmError> {
    let stage = match &version {
        Some(v::VersionRef::Stage(s)) => *s,
        _ => Stage::Draft,
    };
    let mut list = vec![];
    find_related_objects(ds, owner, stage, &owns, &mut list, false)?;
    for mut object in list {
        if v::versioned_of(object.class()).is_some() {
            // Pass in null to rollback to self version
            rollback_recursive(ds, &mut object, None)?;
        } else {
            // Rollback unversioned record (inherits parent query parameters)
            rollback_relations(ds, &object, version.clone())?;
        }
    }
    Ok(())
}
