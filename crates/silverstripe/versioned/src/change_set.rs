//! `SilverStripe\Versioned\ChangeSet` – a set of objects published (or reverted) together.

use std::collections::HashMap;

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::data_object_schema::{ClassSpec, Lit, DATA_OBJECT};
use framework::orm::{db_now, DataStore};
use framework::php_serialize::PhpValue;

use crate::change_set_item::{self, EXPLICITLY, IMPLICITLY};

/// The PHP class name of ChangeSet.
pub const CLASS: &str = "SilverStripe\\Versioned\\ChangeSet";

/// `ChangeSet::STATE_OPEN`.
pub const STATE_OPEN: &str = "open";
/// `ChangeSet::STATE_REVERTED`.
pub const STATE_REVERTED: &str = "reverted";
/// `ChangeSet::STATE_PUBLISHED`.
pub const STATE_PUBLISHED: &str = "published";

/// ChangeSet.required_permission
pub fn required_permission() -> Vec<String> {
    framework::core::config::config::Config::for_class("SilverStripe\\Versioned\\ChangeSet").get_strings("required_permission")
}

/// ChangeSet DataObject config (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("ChangeSet"),
    db: &[
        ("Name", "Varchar"),
        ("State", "Enum('open,published,reverted','open')"),
        ("IsInferred", "Boolean(0)"),
        ("Description", "Text"),
        ("PublishDate", "Datetime"),
        ("LastSynced", "Datetime"),
    ],
    has_one: &[("Owner", "SilverStripe\\Security\\Member"), ("Publisher", "SilverStripe\\Security\\Member")],
    has_many: &[("Changes", change_set_item::CLASS)],
    defaults: &[("State", Lit::Str(STATE_OPEN))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The ChangeSet ORM hooks (`DataObjectHooks`).
pub static HOOKS: ChangeSet = ChangeSet;

impl framework::orm::data_object::DataObjectHooks for ChangeSet {
    fn default_sort_config(&self) -> Option<&'static str> {
        Some("\"ChangeSet\".\"State\" ASC, \"ChangeSet\".\"ID\" ASC")
    }
}

/// new BadMethodCallException($message)
pub(crate) fn bad_method(message: &str) -> OrmError {
    OrmError { class: "BadMethodCallException", message: message.into(), result: None }
}

/// `SilverStripe\Versioned\ChangeSet`.
pub struct ChangeSet;

/// an implicitly included object: its key fields and the explicit items referencing it
struct Implicit {
    object_id: i64,
    object_class: String,
    referenced_by: Vec<i64>,
}

impl ChangeSet {
    /// ChangeSet::get() with its default_sort
    pub fn list() -> DataList {
        DataList::create(CLASS).sort("State", "ASC").sort("ID", "ASC")
    }

    /// Changes()
    fn changes(cs: &DataObject) -> DataList {
        DataList::create(change_set_item::CLASS).filter("ChangeSetID", PhpValue::Int(cs.id()))
    }

    /// publish($isSynced)
    pub fn publish(ds: &DataStore, cs: &mut DataObject, is_synced: bool) -> Result<bool, OrmError> {
        // Logical checks prior to publish
        if cs.get_str("State") != STATE_OPEN {
            return Err(bad_method("ChangeSet can't be published if it has been already published or reverted."));
        }
        if !is_synced && !Self::is_synced(ds, cs)? {
            return Err(OrmError { class: framework::orm::data_object::VALIDATION_EXCEPTION, message: "ChangeSet does not include all necessary changes and cannot be published.".into(), result: None });
        }
        for mut change in Self::changes(cs).to_vec(ds)? {
            change_set_item::publish(ds, &mut change)?;
        }
        // Once this changeset is published, unlink any objects linking to records in this changeset
        for change in Self::changes(cs).to_vec(ds)? {
            change_set_item::unlink_disowned_objects(ds, &change)?;
        }
        cs.set(ds, "State", PhpValue::Str(STATE_PUBLISHED.into()));
        cs.set(ds, "PublisherID", PhpValue::Int(ds.viewer.as_ref().map(|m| m.id).unwrap_or(0)));
        cs.set(ds, "PublishDate", PhpValue::Str(db_now()));
        cs.write(ds)?;
        Ok(true)
    }

    /// addObject($object)
    pub fn add_object(ds: &DataStore, cs: &mut DataObject, object: &DataObject) -> Result<(), OrmError> {
        if !cs.is_in_db() {
            return Err(bad_method("ChangeSet must be saved before adding items"));
        }
        if !object.is_in_db() {
            return Err(bad_method("Items must be saved before adding to a changeset"));
        }
        let references = |l: DataList| {
            l.filter("ObjectID", PhpValue::Int(object.id())).filter("ObjectClass", PhpValue::Str(object.base_class()))
        };
        // Get existing item in case already added
        let mut item = match references(Self::changes(cs)).first(ds)? {
            Some(i) => i,
            None => {
                let mut i = DataObject::create(ds, change_set_item::CLASS);
                i.set(ds, "ObjectID", PhpValue::Int(object.id()));
                i.set(ds, "ObjectClass", PhpValue::Str(object.base_class()));
                // Changes()->add($item)
                i.set(ds, "ChangeSetID", PhpValue::Int(cs.id()));
                i.write(ds)?;
                i
            }
        };
        change_set_item::referenced_by_remove_all(ds, &item)?;
        item.set(ds, "Added", PhpValue::Str(EXPLICITLY.into()));
        item.write(ds)?;
        Self::sync(ds, cs)
    }

    /// implicitKey()
    fn implicit_key(class: &str, id: i64) -> String {
        format!("{class}.{id}")
    }

    /// calculateImplicit(): the implicitly included objects (key order as PHP's array_diff_key keeps it)
    fn calculate_implicit(ds: &DataStore, cs: &DataObject) -> Result<Vec<(String, Implicit)>, OrmError> {
        let mut explicit: Vec<String> = vec![];
        let mut referenced: Vec<(String, Implicit)> = vec![];
        let mut references: HashMap<String, Vec<i64>> = HashMap::new();
        for item in Self::changes(cs).filter("Added", PhpValue::Str(EXPLICITLY.into())).to_vec(ds)? {
            explicit.push(Self::implicit_key(&item.get_str("ObjectClass"), item.get_field("ObjectID").to_int()));
            for referee in change_set_item::find_referenced(ds, &item)? {
                let key = Self::implicit_key(&referee.base_class(), referee.id());
                let entry = Implicit { object_id: referee.id(), object_class: referee.base_class(), referenced_by: vec![] };
                match referenced.iter_mut().find(|(k, _)| *k == key) {
                    Some(e) => e.1 = entry,
                    None => referenced.push((key.clone(), entry)),
                }
                references.entry(key).or_default().push(item.id());
            }
        }
        Ok(referenced
            .into_iter()
            .filter(|(k, _)| !explicit.contains(k))
            .map(|(k, mut i)| {
                i.referenced_by = references.remove(&k).unwrap_or_default();
                (k, i)
            })
            .collect())
    }

    /// sync(): add / remove the implicit items, then mark the set as synced
    pub fn sync(ds: &DataStore, cs: &mut DataObject) -> Result<(), OrmError> {
        // Only sync open changesets
        if cs.get_str("State") != STATE_OPEN {
            return Ok(());
        }
        let mut implicit = Self::calculate_implicit(ds, cs)?;
        // Adjust the existing implicit ChangeSetItems for this ChangeSet
        for mut item in Self::changes(cs).filter("Added", PhpValue::Str(IMPLICITLY.into())).to_vec(ds)? {
            let key = Self::implicit_key(&item.get_str("ObjectClass"), item.get_field("ObjectID").to_int());
            match implicit.iter().position(|(k, _)| *k == key) {
                // no longer required
                None => item.delete(ds)?,
                Some(pos) => {
                    let (_, i) = implicit.remove(pos);
                    change_set_item::referenced_by_set_by_id_list(ds, &item, &i.referenced_by)?;
                }
            }
        }
        // Create the ChangeSetItems of the remaining implicitly included objects
        for (_, props) in implicit {
            let mut item = DataObject::create(ds, change_set_item::CLASS);
            item.set(ds, "ObjectID", PhpValue::Int(props.object_id));
            item.set(ds, "ObjectClass", PhpValue::Str(props.object_class));
            item.set(ds, "Added", PhpValue::Str(IMPLICITLY.into()));
            item.set(ds, "ChangeSetID", PhpValue::Int(cs.id()));
            // ReferencedBy()->setByIDList() on an unsaved item: written with the item
            item.write(ds)?;
            change_set_item::referenced_by_set_by_id_list(ds, &item, &props.referenced_by)?;
        }
        // Mark last synced
        cs.set(ds, "LastSynced", PhpValue::Str(db_now()));
        cs.write(ds)?;
        Ok(())
    }

    /// isSynced()
    pub fn is_synced(ds: &DataStore, cs: &DataObject) -> Result<bool, OrmError> {
        let mut implicit = Self::calculate_implicit(ds, cs)?;
        for item in Self::changes(cs).filter("Added", PhpValue::Str(IMPLICITLY.into())).to_vec(ds)? {
            let key = Self::implicit_key(&item.get_str("ObjectClass"), item.get_field("ObjectID").to_int());
            match implicit.iter().position(|(k, _)| *k == key) {
                None => return Ok(false),
                Some(pos) => {
                    implicit.remove(pos);
                }
            }
        }
        Ok(implicit.is_empty())
    }

    /// removeObject($object): remove an item, and the implicit changes which depended on it
    pub fn remove_object(ds: &DataStore, cs: &mut DataObject, object: &DataObject) -> Result<(), OrmError> {
        let item = DataList::create(change_set_item::CLASS)
            .filter("ObjectID", PhpValue::Int(object.id()))
            .filter("ObjectClass", PhpValue::Str(object.base_class()))
            .filter("ChangeSetID", PhpValue::Int(cs.id()))
            .first(ds)?;
        if let Some(mut item) = item {
            item.delete(ds)?;
            // Get the implicitly included items for this ChangeSet
            let mut implicit = Self::calculate_implicit(ds, cs)?;
            for mut change in Self::changes(cs).filter("Added", PhpValue::Str(IMPLICITLY.into())).to_vec(ds)? {
                let key = Self::implicit_key(&change.get_str("ObjectClass"), change.get_field("ObjectID").to_int());
                match implicit.iter().position(|(k, _)| *k == key) {
                    // no longer required
                    None => change.delete(ds)?,
                    // still required: update ReferencedBy
                    Some(pos) => {
                        let (_, i) = implicit.remove(pos);
                        change_set_item::referenced_by_set_by_id_list(ds, &change, &i.referenced_by)?;
                    }
                }
            }
        }
        Self::sync(ds, cs)
    }

    /// can($perm) – canView(), canEdit(), canCreate(), canDelete()
    pub fn can(ds: &DataStore) -> bool {
        change_set_item::can(ds)
    }

    /// canPublish(): every explicitly added item can be published
    pub fn can_publish(ds: &DataStore, cs: &DataObject) -> Result<bool, OrmError> {
        for change in Self::changes(cs).filter("Added", PhpValue::Str(EXPLICITLY.into())).to_vec(ds)? {
            if !change_set_item::can_publish(ds, &change)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// hasChanges()
    pub fn has_changes(ds: &DataStore, cs: &DataObject) -> Result<bool, OrmError> {
        for change in Self::changes(cs).to_vec(ds)? {
            if change_set_item::has_change(ds, &change)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// canRevert(): every item can be reverted, and the default permission
    pub fn can_revert(ds: &DataStore, cs: &DataObject) -> Result<bool, OrmError> {
        for change in Self::changes(cs).to_vec(ds)? {
            if !change_set_item::can_revert(ds, &change)? {
                return Ok(false);
            }
        }
        Ok(Self::can(ds))
    }

    /// getChangesCount()
    pub fn changes_count(ds: &DataStore, cs: &DataObject) -> Result<usize, OrmError> {
        Ok(Self::changes(cs).to_vec(ds)?.len())
    }

    /// getDetails(): "Empty", "{count} total" or "{total} ({count} changes)"
    pub fn details(ds: &DataStore, cs: &DataObject, i18n: &framework::view::i18n::Translator) -> Result<String, OrmError> {
        let (mut total, mut with_changes) = (0usize, 0usize);
        for change in Self::changes(cs).to_vec(ds)? {
            total += 1;
            if change_set_item::has_change(ds, &change)? {
                with_changes += 1;
            }
        }
        if total == 0 {
            return Ok(i18n.t(&format!("{CLASS}.EMPTY"), "Empty", &[]));
        }
        let total_text = i18n.t(&format!("{CLASS}.ITEMS_TOTAL"), "1 total|{count} total", &[("count", total.to_string())]);
        if with_changes == 0 {
            return Ok(total_text);
        }
        Ok(i18n.t(
            &format!("{CLASS}.ITEMS_CHANGES"),
            "{total} (1 change)|{total} ({count} changes)",
            &[("total", total_text), ("count", with_changes.to_string())],
        ))
    }

    /// getStateLabel()
    pub fn state_label(cs: &DataObject, i18n: &framework::view::i18n::Translator) -> Option<String> {
        let (key, default) = match cs.get_str("State").as_str() {
            STATE_OPEN => ("STATE_OPEN", "Active"),
            STATE_PUBLISHED => ("STATE_PUBLISHED", "Published"),
            STATE_REVERTED => ("STATE_REVERTED", "Reverted"),
            _ => return None,
        };
        Some(i18n.t(&format!("{CLASS}.{key}"), default, &[]))
    }

    /// getPublisherName()
    pub fn publisher_name(ds: &DataStore, cs: &DataObject) -> Result<Option<String>, OrmError> {
        let id = cs.get_field("PublisherID").to_int();
        Ok(framework::security::Member::by_id(ds, id).map(|m| m.name()))
    }

    /// getCMSFields()
    pub fn get_cms_fields(cs: &DataObject, ctx: &framework::forms::form_scaffolder::ScaffoldContext) -> framework::forms::field_list::FieldList {
        use framework::forms::field_list::FieldList;
        use framework::forms::form_field::rc;
        use framework::forms::form_scaffolder::field_label;
        use framework::forms::{readonly_field::ReadonlyField, tab_set::TabSet, text_field::TextField, textarea_field::TextareaField};
        let label = |n: &str| Some(PhpValue::Str(field_label(CLASS, n, ctx.e)));
        let fields = FieldList::new(vec![rc(TabSet::new("Root", None, vec![]))]);
        let add = |f, before: Option<&str>| {
            let _ = fields.add_field_to_tab("Root.Main", f, before);
        };
        if !cs.get_field("IsInferred").is_empty() {
            add(rc(ReadonlyField::new("Name", label("Name"), PhpValue::Null)), None);
            add(rc(ReadonlyField::new("Description", label("Description"), PhpValue::Null)), None);
        } else {
            add(rc(TextField::new("Name", label("Name"), PhpValue::Null, None)), None);
            add(rc(TextareaField::new("Description", label("Description"), PhpValue::Null)), None);
        }
        if cs.is_in_db() {
            add(rc(ReadonlyField::new("State", label("State"), PhpValue::Null)), Some("Description"));
        }
        // $this->Publisher()->exists()
        if let Ok(Some(name)) = Self::publisher_name(ctx.ds, cs) {
            let _ = fields.add_fields_to_tab(
                "Root.Main",
                vec![
                    rc(ReadonlyField::new("PublishDate", label("PublishDate"), PhpValue::Null)),
                    rc(ReadonlyField::new("PublisherName", label("PublisherName"), PhpValue::Str(name))),
                ],
                Some("Description"),
            );
        }
        framework::forms::default_form_factory::extend_update_cms_fields(cs, &fields, ctx);
        fields
    }
}
