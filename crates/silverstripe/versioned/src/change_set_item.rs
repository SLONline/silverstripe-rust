//! `SilverStripe\Versioned\ChangeSetItem` – one object (and its version change) in a ChangeSet.

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, DataObjectSchema, Lit, DATA_OBJECT};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

use crate::recursive_publishable;
use crate::versioned as v;

/// The PHP class name of ChangeSetItem.
pub const CLASS: &str = "SilverStripe\\Versioned\\ChangeSetItem";

/// `ChangeSetItem::EXPLICITLY`: the object was added to the change set by the user.
pub const EXPLICITLY: &str = "explicitly";
/// `ChangeSetItem::IMPLICITLY`: the object was included because an explicit item references it.
pub const IMPLICITLY: &str = "implicitly";

/// getChangeType() results
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeType {
    /// `ChangeSetItem::CHANGE_DELETED`.
    Deleted,
    /// `ChangeSetItem::CHANGE_MODIFIED`.
    Modified,
    /// `ChangeSetItem::CHANGE_CREATED`.
    Created,
    /// `ChangeSetItem::CHANGE_NONE`.
    None,
}

/// ChangeSetItem DataObject config (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("ChangeSetItem"),
    db: &[("VersionBefore", "Int"), ("VersionAfter", "Int"), ("Added", "Enum('explicitly, implicitly', 'implicitly')")],
    has_one: &[("ChangeSet", crate::change_set::CLASS), ("Object", DATA_OBJECT)],
    has_many: &[],
    defaults: &[("Added", Lit::Str(IMPLICITLY))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[("ReferencedBy", CLASS)],
    belongs_many_many: &[("References", "SilverStripe\\Versioned\\ChangeSetItem.ReferencedBy")],
    many_many_through: &[],
};

/// `SilverStripe\Versioned\ChangeSetItem`.
pub struct ChangeSetItem;

/// The ChangeSetItem ORM hooks (`DataObjectHooks`).
pub static HOOKS: ChangeSetItem = ChangeSetItem;

impl DataObjectHooks for ChangeSetItem {
    fn indexes(&self) -> &'static [(&'static str, framework::orm::data_object_schema::IndexConfig)] {
        use framework::orm::data_object_schema::IndexConfig;
        &[("ObjectUniquePerChangeSet", IndexConfig::Spec { ty: Some("unique"), columns: Some(&["ObjectID", "ObjectClass", "ChangeSetID"]) })]
    }

    /// onBeforeWrite(): make sure ObjectClass refers to the base data class
    fn on_before_write(&self, _ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let class = obj.get_str("ObjectClass");
        if DataObjectSchema::spec(&class).is_some() {
            obj.set_field("ObjectClass", PhpValue::Str(DataObjectSchema::base_data_class(&class)));
        }
        Ok(())
    }
}

/// ReferencedBy many_many join table (ChangeSetItemID → ChildID)
const REFERENCED_BY: &str = "ChangeSetItem_ReferencedBy";

fn object_class(item: &DataObject) -> String {
    item.get_str("ObjectClass")
}

fn is_versioned(item: &DataObject) -> bool {
    let class = object_class(item);
    DataObjectSchema::has_extension(&class, v::CLASS) && v::versioned_of(&class).is_some()
}

/// ChangeSetItem::get_for_object()
pub fn get_for_object(owner: &DataObject) -> DataList {
    DataList::create(CLASS)
        .filter("ObjectID", PhpValue::Int(owner.id()))
        .filter("ObjectClass", PhpValue::Str(owner.base_class()))
}

/// ReferencedBy()->removeAll()
pub fn referenced_by_remove_all(ds: &DataStore, item: &DataObject) -> Result<(), OrmError> {
    let ids = referenced_by_ids(ds, item)?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut params = vec![PhpValue::Int(item.id())];
    params.extend(ids.iter().map(|i| PhpValue::Int(*i)));
    ds.prepared_exec(
        &format!(
            "DELETE FROM \"{REFERENCED_BY}\" WHERE (\"{REFERENCED_BY}\".\"ChangeSetItemID\" = ?) AND (\"{REFERENCED_BY}\".\"ChildID\" IN ({}))",
            vec!["?"; ids.len()].join(", ")
        ),
        &params,
    )
    .map_err(OrmError::db)?;
    Ok(())
}

/// the ChildIDs of ReferencedBy() that exist
fn referenced_by_ids(ds: &DataStore, item: &DataObject) -> Result<Vec<i64>, OrmError> {
    let rows = ds
        .prepared(
            &format!(
                "SELECT DISTINCT \"ChangeSetItem\".\"ID\" FROM \"ChangeSetItem\" INNER JOIN \"{REFERENCED_BY}\" ON \"{REFERENCED_BY}\".\"ChildID\" = \"ChangeSetItem\".\"ID\" WHERE (\"{REFERENCED_BY}\".\"ChangeSetItemID\" = ?)"
            ),
            &[PhpValue::Int(item.id())],
        )
        .map_err(OrmError::db)?;
    Ok(rows.into_iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect())
}

/// ReferencedBy()->setByIDList($ids)
pub fn referenced_by_set_by_id_list(ds: &DataStore, item: &DataObject, ids: &[i64]) -> Result<(), OrmError> {
    let has = referenced_by_ids(ds, item)?;
    let to_delete: Vec<i64> = has.iter().copied().filter(|i| !ids.contains(i)).collect();
    if !to_delete.is_empty() {
        let mut params = vec![PhpValue::Int(item.id())];
        params.extend(to_delete.iter().map(|i| PhpValue::Int(*i)));
        ds.prepared_exec(
            &format!(
                "DELETE FROM \"{REFERENCED_BY}\" WHERE (\"{REFERENCED_BY}\".\"ChangeSetItemID\" = ?) AND (\"{REFERENCED_BY}\".\"ChildID\" IN ({}))",
                vec!["?"; to_delete.len()].join(", ")
            ),
            &params,
        )
        .map_err(OrmError::db)?;
    }
    for id in ids.iter().filter(|i| **i != 0 && !has.contains(i)) {
        // ManyManyList::add(): an existing join row is kept
        let exists = ds
            .prepared(
                &format!("SELECT \"ID\" FROM \"{REFERENCED_BY}\" WHERE \"ChangeSetItemID\" = ? AND \"ChildID\" = ?"),
                &[PhpValue::Int(item.id()), PhpValue::Int(*id)],
            )
            .map_err(OrmError::db)?;
        if exists.is_empty() {
            ds.prepared_exec(
                &format!("INSERT INTO \"{REFERENCED_BY}\" (\"ChangeSetItemID\", \"ChildID\") VALUES (?, ?)"),
                &[PhpValue::Int(item.id()), PhpValue::Int(*id)],
            )
            .map_err(OrmError::db)?;
        }
    }
    Ok(())
}

/// getChangeType()
pub fn get_change_type(ds: &DataStore, item: &DataObject) -> Result<ChangeType, OrmError> {
    // Unversioned classes have no change type
    if !is_versioned(item) {
        return Ok(ChangeType::None);
    }
    let class = object_class(item);
    let id = item.get_field("ObjectID").to_int();
    // Get change versions
    let (before, after) = (item.get_field("VersionBefore").to_int(), item.get_field("VersionAfter").to_int());
    let (draft, live) = if before != 0 || after != 0 {
        // After publishing draft was written to stage / the live version before the publish
        (after, before)
    } else {
        (
            v::get_versionnumber_by_stage_uncached(ds, &class, Stage::Draft, id)?.unwrap_or(0),
            v::get_versionnumber_by_stage_uncached(ds, &class, Stage::Live, id)?.unwrap_or(0),
        )
    };
    // Version comparisons
    Ok(if draft == live {
        ChangeType::None
    } else if live == 0 {
        ChangeType::Created
    } else if draft == 0 {
        ChangeType::Deleted
    } else {
        ChangeType::Modified
    })
}

/// getObjectInStage($stage)
pub fn get_object_in_stage(ds: &DataStore, item: &DataObject, stage: Stage) -> Result<Option<DataObject>, OrmError> {
    let class = object_class(item);
    let id = item.get_field("ObjectID").to_int();
    // Ignore stage for unversioned objects
    if !is_versioned(item) {
        return DataObject::get_by_id(ds, &class, id);
    }
    v::get_by_stage(&class, stage).by_id(ds, id)
}

/// findReferenced(): the objects this item implicitly brings into the change set
pub fn find_referenced(ds: &DataStore, item: &DataObject) -> Result<Vec<DataObject>, OrmError> {
    let live = get_object_in_stage(ds, item, Stage::Live)?;
    // For unversioned objects, simply return all owned objects
    if !is_versioned(item) {
        return match live {
            Some(l) => recursive_publishable::find_owned(ds, &l, Stage::Live),
            None => Ok(vec![]),
        };
    }
    // If we have deleted this record, recursively delete live objects on publish
    if get_change_type(ds, item)? == ChangeType::Deleted {
        return match live {
            Some(l) => recursive_publishable::find_cascade_deletes(ds, &l, Stage::Live),
            None => Ok(vec![]),
        };
    }
    // If changed on stage, include all owned objects for publish
    let Some(draft) = get_object_in_stage(ds, item, Stage::Draft)? else { return Ok(vec![]) };
    let mut references = recursive_publishable::find_owned(ds, &draft, Stage::Draft)?;
    // When publishing, use cascade_deletes to partially unpublished sets
    if let Some(l) = live {
        for next in recursive_publishable::find_cascade_deletes(ds, &l, Stage::Live)? {
            if v::versioned_of(next.class()).is_some() && is_on_live_only(ds, &next)? {
                recursive_publishable::merge_related_object(&mut references, next);
            }
        }
    }
    Ok(references)
}

/// Versioned::isOnLiveOnly()
fn is_on_live_only(ds: &DataStore, obj: &DataObject) -> Result<bool, OrmError> {
    Ok(v::is_published(ds, obj)? && v::get_versionnumber_by_stage(ds, &obj.base_class(), Stage::Draft, obj.id())?.is_none())
}

/// publish(): publish this item, then note the versions
pub fn publish(ds: &DataStore, item: &mut DataObject) -> Result<(), OrmError> {
    // Logical checks prior to publish
    if item.get_field("VersionBefore").to_int() != 0 || item.get_field("VersionAfter").to_int() != 0 {
        return Err(crate::change_set::bad_method("This ChangeSetItem has already been published"));
    }
    // Skip unversioned records
    if !is_versioned(item) {
        item.set(ds, "VersionBefore", PhpValue::Int(0));
        item.set(ds, "VersionAfter", PhpValue::Int(0));
        item.write(ds)?;
        return Ok(());
    }
    let class = object_class(item);
    let id = item.get_field("ObjectID").to_int();
    let version = |stage| -> Result<PhpValue, OrmError> {
        Ok(v::get_versionnumber_by_stage_uncached(ds, &class, stage, id)?.map(PhpValue::Int).unwrap_or(PhpValue::Null))
    };
    // Record state changed
    item.set(ds, "VersionAfter", version(Stage::Draft)?);
    item.set(ds, "VersionBefore", version(Stage::Live)?);
    // Enact change
    match get_change_type(ds, item)? {
        ChangeType::None => {}
        ChangeType::Deleted => {
            // Non-recursive delete
            if let Some(o) = get_object_in_stage(ds, item, Stage::Live)? {
                v::delete_from_stage(ds, &o, Stage::Live)?;
            }
        }
        ChangeType::Modified | ChangeType::Created => {
            // Non-recursive publish
            if let Some(mut o) = get_object_in_stage(ds, item, Stage::Draft)? {
                v::publish_single(ds, &mut o)?;
            }
            // Point after version to the published version actually created
            item.set(ds, "VersionAfter", version(Stage::Live)?);
        }
    }
    item.write(ds)?;
    Ok(())
}

/// unlinkDisownedObjects()
pub fn unlink_disowned_objects(ds: &DataStore, item: &DataObject) -> Result<(), OrmError> {
    if let Some(o) = get_object_in_stage(ds, item, Stage::Draft)? {
        recursive_publishable::unlink_disowned_objects(ds, &o, Stage::Live)?;
    }
    Ok(())
}

/// revert(): not implemented in silverstripe/versioned either
pub fn revert(_ds: &DataStore, _item: &mut DataObject) -> Result<(), OrmError> {
    Err(OrmError { class: "RuntimeException", message: "Not implemented".into(), result: None })
}

/// can($perm): Permission::checkMember($member, ChangeSet.required_permission)
pub fn can(ds: &DataStore) -> bool {
    ds.viewer.as_deref().is_some_and(|m| m.check(&crate::change_set::required_permission().iter().map(String::as_str).collect::<Vec<_>>()))
}

/// getObjectLatestVersion()
fn get_object_latest_version(ds: &DataStore, item: &DataObject) -> Result<Option<DataObject>, OrmError> {
    let class = object_class(item);
    let id = item.get_field("ObjectID").to_int();
    // Ignore version for unversioned objects
    if !is_versioned(item) {
        return DataObject::get_by_id(ds, &class, id);
    }
    v::get_latest_version(ds, &class, id)
}

/// canRevert($member): the BeforeVersion can be restored to draft
pub fn can_revert(ds: &DataStore, item: &DataObject) -> Result<bool, OrmError> {
    // No action for unversiond objects so no action to deny
    if !is_versioned(item) {
        return Ok(true);
    }
    // Just get the best version as this object may not even exist on either stage anymore.
    let Some(object) = get_object_latest_version(ds, item)? else { return Ok(false) };
    let perms = crate::permissions::of(object.class());
    Ok(match get_change_type(ds, item)? {
        // Revert creation by deleting from stage
        ChangeType::Created => perms.can_delete(ds, &object),
        // All other actions are typically editing draft stage
        _ => perms.can_edit(ds, &object),
    })
}

/// canPublish($member)
pub fn can_publish(ds: &DataStore, item: &DataObject) -> Result<bool, OrmError> {
    // No action for unversiond objects so no action to deny; implicitly added items allow publish
    if !is_versioned(item) || item.get_str("Added") == IMPLICITLY {
        return Ok(true);
    }
    let class = object_class(item);
    let id = item.get_field("ObjectID").to_int();
    // Check canMethod to invoke on object
    Ok(match get_change_type(ds, item)? {
        ChangeType::Deleted => match v::get_by_stage(&class, Stage::Live).by_id(ds, id)? {
            Some(o) => crate::permissions::of(o.class()).can_unpublish(ds, &o),
            None => true,
        },
        _ => match v::get_by_stage(&class, Stage::Draft).by_id(ds, id)? {
            Some(o) => crate::permissions::of(o.class()).can_publish(ds, &o),
            None => true,
        },
    })
}

/// hasChange()
pub fn has_change(ds: &DataStore, item: &DataObject) -> Result<bool, OrmError> {
    Ok(get_change_type(ds, item)? != ChangeType::None)
}

/// The methods of the item's object that live in other modules: DataObject::getTitle() (and its overrides),
/// i18n_singular_name(), canView(), the Thumbnail and CMSPreviewable interfaces and CMSEditLink()
pub trait ChangeSetItemObject {
    /// `$object->getTitle()`
    fn get_title(&self, object: &DataObject) -> String;
    /// `$this->i18n_singular_name()` of ChangeSetItem
    fn i18n_singular_name(&self, class: &str) -> String;
    /// `$object instanceof Thumbnail ? $object->ThumbnailURL($width, $height) : null`
    fn thumbnail_url(&self, _object: &DataObject, _width: i64, _height: i64) -> Option<String> {
        None
    }
    /// `$object instanceof CMSPreviewable`: its PreviewLink() (None or empty: no link) and getMimeType()
    fn preview(&self, _object: &DataObject) -> Option<(Option<String>, String)> {
        None
    }
    /// `$object->canView()`
    fn can_view(&self, object: &DataObject) -> bool;
    /// `$object->CMSEditLink()`
    fn cms_edit_link(&self, _object: &DataObject) -> Option<String> {
        None
    }
}

/// getTitle(): the title of the modified object, else "ChangeSetItem #ID"
pub fn get_title(ds: &DataStore, item: &DataObject, env: &dyn ChangeSetItemObject) -> Result<String, OrmError> {
    // Get title of modified object
    if let Some(object) = get_object_latest_version(ds, item)? {
        return Ok(env.get_title(&object));
    }
    Ok(format!("{} #{}", env.i18n_singular_name(CLASS), item.id()))
}

/// ThumbnailURL($width, $height): the thumbnail of the object, if available
pub fn thumbnail_url(ds: &DataStore, item: &DataObject, env: &dyn ChangeSetItemObject, width: i64, height: i64) -> Result<Option<String>, OrmError> {
    Ok(get_object_latest_version(ds, item)?.and_then(|o| env.thumbnail_url(&o, width, height)))
}

/// One getPreviewLinks() entry: `[stage => ['href' => …, 'type' => …]]`
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewLink {
    /// The stage of the link.
    pub stage: Stage,
    /// The link.
    pub href: String,
    /// The MIME type of the preview.
    pub r#type: String,
}

/// getPreviewLinks(): the draft and (when versioned) live preview links of the object
pub fn get_preview_links(ds: &DataStore, item: &DataObject, env: &dyn ChangeSetItemObject) -> Result<Vec<PreviewLink>, OrmError> {
    let mut links = vec![];
    let mut add = |stage: Stage, object: Option<DataObject>| {
        let Some(o) = object else { return };
        let Some((Some(link), mime)) = env.preview(&o) else { return };
        if link.is_empty() || !env.can_view(&o) {
            return;
        }
        let name = if stage == Stage::Live { "Live" } else { "Stage" };
        links.push(PreviewLink { stage, href: framework::control::join_links(&[&link, &format!("?stage={name}")]), r#type: mime });
    };
    // Preview draft
    add(Stage::Draft, get_object_in_stage(ds, item, Stage::Draft)?);
    // Preview live if versioned
    if is_versioned(item) {
        add(Stage::Live, get_object_in_stage(ds, item, Stage::Live)?);
    }
    Ok(links)
}

/// CMSEditLink(): the edit link of the draft object
pub fn cms_edit_link(ds: &DataStore, item: &DataObject, env: &dyn ChangeSetItemObject) -> Result<Option<String>, OrmError> {
    Ok(get_object_in_stage(ds, item, Stage::Draft)?.and_then(|o| env.cms_edit_link(&o)))
}
