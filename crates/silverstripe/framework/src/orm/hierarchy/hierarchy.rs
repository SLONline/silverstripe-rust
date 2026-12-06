//! `SilverStripe\ORM\Hierarchy\Hierarchy` (framework/src/ORM/Hierarchy/Hierarchy.php) – the extension's ORM hooks (has_one Parent,
//! updateValidate) and the tree API of its owner (stageChildren, liveChildren, numChildren,
//! getParent, getAncestors, allowedChildren, …). The CMS tree rendering (Children with canView,
//! getChildrenForTree, CMSTreeClasses, canAddChildren) lives with CMSMain.

use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::data_object::{DataObject, Extension, CHANGE_STRICT};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::data_list::DataList;
use crate::orm::data_object::OrmError;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use ::config::collections::config_collection_interface::Exclude;
use ::config::value::ConfigValue;
use std::cell::RefCell;
use std::collections::HashMap;

/// The `SilverStripe\ORM\Hierarchy\Hierarchy` class name.
pub const CLASS: &str = "SilverStripe\\ORM\\Hierarchy\\Hierarchy";

/// The `Hierarchy` extension (registered for `CLASS`).
pub struct Hierarchy;

thread_local! {
    /// Hierarchy::$cache_numChildren: per base class the counted IDs and whether the cache is complete
    static NUM_CHILDREN_CACHE: RefCell<HashMap<String, (HashMap<i64, i64>, bool)>> = RefCell::new(HashMap::new());
    /// Hierarchy::$cache_allowedChildren
    static ALLOWED_CHILDREN_CACHE: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
}

impl Hierarchy {
    /// `$owner::config()->get($name)`
    fn config(class: &str, name: &str) -> Option<ConfigValue> {
        crate::core::config::config::Config::for_class(class).get(name, Exclude::NONE)
    }

    /// config value as `(array)$value` of strings
    fn config_strings(v: &ConfigValue) -> Vec<String> {
        match v {
            ConfigValue::Null => vec![],
            ConfigValue::Array(a) => a.iter().map(|(_, v)| v.to_php_string()).collect(),
            v => vec![v.to_php_string()],
        }
    }

    /// getHierarchyBaseClass(): the first class in the ancestry that has the extension
    pub fn get_hierarchy_base_class(class: &str) -> String {
        DataObjectSchema::ancestry(class)
            .into_iter()
            .find(|c| DataObjectSchema::has_extension(c, CLASS))
            .unwrap_or_default()
    }

    /// `hasExtension(Versioned::class) && hasStages()`
    fn has_stages(class: &str) -> bool {
        DataObjectSchema::has_extension(class, "SilverStripe\\Versioned\\Versioned")
            && DataObjectSchema::stage_table(class, crate::orm::Stage::Live) != DataObjectSchema::table_name(class)
    }

    /// excludes the classes of hide_from_hierarchy (hide_from_cms_tree applies only while
    /// showingCMSTree(), which is never the case outside a LeftAndMain tree request)
    fn exclude_hidden(class: &str, list: DataList) -> DataList {
        let hide = Self::config(class, "hide_from_hierarchy").map(|v| Self::config_strings(&v)).unwrap_or_default();
        if hide.is_empty() {
            return list;
        }
        let values = PhpValue::Array(hide.into_iter().enumerate().map(|(i, c)| (crate::php_serialize::Key::Int(i as i64), PhpValue::Str(c))).collect());
        list.exclude_by(&[("ClassName", values)]).unwrap_or_else(|_| DataList::create(class))
    }

    /// stageChildren($showAll, $skipParentIDFilter)
    pub fn stage_children(owner: &DataObject, show_all: bool, skip_parent_id_filter: bool) -> DataList {
        let class = Self::get_hierarchy_base_class(owner.class());
        let parent_table = DataObjectSchema::table_for_field(&class, "ParentID").unwrap_or_default();
        let id_table = DataObjectSchema::table_for_field(&class, "ID").unwrap_or_else(|| DataObjectSchema::table_name(&class));
        let mut staged = DataList::create(&class).with_default_sort().where_(&format!("\"{parent_table}\".\"ParentID\" <> \"{id_table}\".\"ID\""), vec![]);
        if !skip_parent_id_filter {
            // There's no filtering by ID if we don't have an ID.
            staged = staged.filter("ParentID", PhpValue::Int(owner.id()));
        }
        staged = Self::exclude_hidden(owner.class(), staged);
        if !show_all && DataObjectSchema::field_spec(owner.class(), "ShowInMenus").is_some() {
            staged = staged.filter("ShowInMenus", PhpValue::Int(1));
        }
        staged
    }

    /// liveChildren($showAll, $onlyDeletedFromStage)
    pub fn live_children(owner: &DataObject, show_all: bool, only_deleted_from_stage: bool) -> Result<DataList, OrmError> {
        if !Self::has_stages(owner.class()) {
            return Err(OrmError {
                class: "Exception",
                message: "Hierarchy->liveChildren() only works with Versioned extension applied with staging".into(),
                result: None,
            });
        }
        let mut children = DataList::create(&Self::get_hierarchy_base_class(owner.class()))
            .with_default_sort()
            .filter("ParentID", PhpValue::Int(owner.id()))
            .exclude("ID", PhpValue::Int(owner.id()))
            .set_data_query_param("Versioned.mode", if only_deleted_from_stage { "stage_unique" } else { "stage" })
            .set_data_query_param("Versioned.stage", "Live");
        children = Self::exclude_hidden(owner.class(), children);
        if !show_all && DataObjectSchema::field_spec(owner.class(), "ShowInMenus").is_some() {
            children = children.filter("ShowInMenus", PhpValue::Int(1));
        }
        Ok(children)
    }

    /// duplicateWithChildren(): the record's duplicate() and, recursively, each child's (AllChildren()
    /// unsorted), moved under its parent's copy
    pub fn duplicate_with_children(ds: &DataStore, owner: &DataObject) -> Result<DataObject, OrmError> {
        let clone = owner.duplicate(ds, true, None)?;
        // Disabling sort improves performance
        for child in Self::all_children(owner).without_sort().to_vec(ds)? {
            let mut child_clone = Self::duplicate_with_children(ds, &child)?;
            child_clone.set(ds, "ParentID", PhpValue::Int(clone.id()));
            child_clone.write(ds)?;
        }
        Ok(clone)
    }

    /// AllChildren(): all children, including those 'not in menus'
    pub fn all_children(owner: &DataObject) -> DataList {
        Self::stage_children(owner, true, false)
    }

    /// AllHistoricalChildren(): the children in any stage, deleted ones included
    /// (Versioned::get_including_deleted(baseClass, [ParentID => ID], "Base"."ID" ASC))
    pub fn all_historical_children(owner: &DataObject) -> Result<DataList, OrmError> {
        if !Self::has_stages(owner.class()) {
            return Err(OrmError {
                class: "Exception",
                message: "Hierarchy->AllHistoricalChildren() only works with Versioned extension applied with staging".into(),
                result: None,
            });
        }
        let base_class = DataObjectSchema::base_data_class(owner.class());
        let base_table = DataObjectSchema::table_name(&base_class);
        let parent_table = DataObjectSchema::table_for_field(owner.class(), "ParentID").unwrap_or_else(|| base_table.clone());
        Ok(DataList::create(&base_class)
            .set_data_query_param("Versioned.mode", "latest_versions")
            .where_(&format!("\"{parent_table}\".\"ParentID\" = ?"), vec![PhpValue::Int(owner.id())])
            .sort("ID", "ASC"))
    }

    /// numHistoricalChildren()
    pub fn num_historical_children(ds: &DataStore, owner: &DataObject) -> Result<i64, OrmError> {
        Self::all_historical_children(owner)?.count(ds)
    }

    /// numChildren($cache): the number of stageChildren(true), cached per hierarchy base class
    pub fn num_children(ds: &DataStore, owner: &DataObject, cache: bool) -> Result<i64, OrmError> {
        let base_class = owner.base_class();
        let id = owner.id();
        if cache {
            let hit = NUM_CHILDREN_CACHE.with(|c| {
                let c = c.borrow();
                let m = c.get(&base_class)?;
                m.0.get(&id).copied().or(m.1.then_some(0))
            });
            if let Some(n) = hit {
                return Ok(n);
            }
        }
        // We call stageChildren(), because Children() has canView() filtering
        let n = Self::stage_children(owner, true, false).count(ds)?;
        if cache {
            NUM_CHILDREN_CACHE.with(|c| c.borrow_mut().entry(base_class).or_default().0.insert(id, n));
        }
        Ok(n)
    }

    /// prepopulate_numchildren_cache($baseClass, $idList): numChildren() of the listed parents (all
    /// parents without a list, which marks the cache complete) in one GROUP BY query, when the
    /// Hierarchy.prepopulate_numchildren_cache config is on
    pub fn prepopulate_numchildren_cache(ds: &DataStore, base_class: &str, id_list: Option<&[i64]>) -> Result<(), OrmError> {
        let on = Self::config(CLASS, "prepopulate_numchildren_cache").is_some_and(|v| !matches!(v, ConfigValue::Null | ConfigValue::Bool(false)) && !matches!(v.to_php_string().as_str(), "" | "0"));
        if !on {
            return Ok(());
        }
        let base_table = DataObjectSchema::table_name(&DataObjectSchema::base_data_class(base_class));
        // the stageChildren() query of a dummy object, without its ParentID filter
        let dummy = DataObject::hydrated(base_class, vec![("ID".into(), PhpValue::Int(0))]);
        let mut list = Self::stage_children(&dummy, true, true).without_sort();
        if let Some(ids) = id_list.filter(|ids| !ids.is_empty()) {
            list = list.where_(&format!("\"ParentID\" IN ({})", vec!["?"; ids.len()].join(", ")), ids.iter().map(|i| PhpValue::Int(*i)).collect());
        }
        let mut query = list.get_finalised_query(None, ds.get_stage())?;
        query.set_order_by_pairs(vec![]);
        query.set_select_aliased(vec![(None, "\"ParentID\"".into()), (Some("NumChildren".into()), format!("COUNT(DISTINCT \"{base_table}\".\"ID\")"))]);
        query.set_group_by(vec!["\"ParentID\"".into()]);
        let (sql, params) = query.sql();
        let rows = ds.prepared(&sql, &params)?;
        let mut counts = HashMap::new();
        for r in rows {
            let parent = r.iter().find(|(k, _)| k == "ParentID").map(|(_, v)| v.to_int()).unwrap_or(0);
            let n = r.iter().find(|(k, _)| k == "NumChildren").map(|(_, v)| v.to_int()).unwrap_or(0);
            counts.insert(parent, n);
        }
        let complete = id_list.is_none_or(|ids| ids.is_empty());
        NUM_CHILDREN_CACHE.with(|c| c.borrow_mut().insert(base_class.to_string(), (counts, complete)));
        Ok(())
    }

    /// numChildrenCacheIsPopulated($baseClass)
    pub fn num_children_cache_is_populated(base_class: &str) -> bool {
        NUM_CHILDREN_CACHE.with(|c| c.borrow().get(base_class).is_some_and(|(_, complete)| *complete))
    }

    /// onFlushCache(): resets the numChildren cache
    pub fn flush_cache() {
        NUM_CHILDREN_CACHE.with(|c| c.borrow_mut().clear());
    }

    /// getDescendantIDList(): the IDs of all descendants (depth first)
    pub fn get_descendant_id_list(ds: &DataStore, owner: &DataObject) -> Result<Vec<i64>, OrmError> {
        let mut ids = vec![];
        Self::load_descendant_id_list_into(ds, &mut ids, owner)?;
        Ok(ids)
    }

    fn load_descendant_id_list_into(ds: &DataStore, ids: &mut Vec<i64>, node: &DataObject) -> Result<(), OrmError> {
        for child in Self::all_children(node).to_vec(ds)? {
            if !ids.contains(&child.id()) {
                ids.push(child.id());
                Self::load_descendant_id_list_into(ds, ids, &child)?;
            }
        }
        Ok(())
    }

    /// getParent($filter)
    pub fn get_parent(ds: &DataStore, owner: &DataObject, filter: Option<&str>) -> Result<Option<DataObject>, OrmError> {
        let parent_id = owner.get_field("ParentID");
        if !parent_id.truthy() {
            return Ok(None);
        }
        let mut list = DataList::create(&owner.base_class());
        if let Some(f) = filter {
            list = list.where_(f, vec![]);
        }
        list.by_id(ds, parent_id.to_int())
    }

    /// getAncestors($includeSelf): parent first, up to the root
    pub fn get_ancestors(ds: &DataStore, owner: &DataObject, include_self: bool) -> Result<Vec<DataObject>, OrmError> {
        let mut ancestors = vec![];
        if include_self {
            ancestors.push(owner.clone());
        }
        let mut object = owner.clone();
        while let Some(parent) = Self::get_parent(ds, &object, None)? {
            ancestors.push(parent.clone());
            object = parent;
            if ancestors.len() > 10_000 {
                break;
            }
        }
        Ok(ancestors)
    }

    /// DataObject::getTitle(): Title, else Name, else "#ID"
    fn title_of(obj: &DataObject) -> String {
        if DataObjectSchema::field_spec(obj.class(), "Title").is_some() {
            return obj.get_field("Title").to_php_string();
        }
        if DataObjectSchema::field_spec(obj.class(), "Name").is_some() {
            return obj.get_field("Name").to_php_string();
        }
        format!("#{}", obj.id())
    }

    /// getBreadcrumbs($separator)
    pub fn get_breadcrumbs(ds: &DataStore, owner: &DataObject, separator: &str) -> Result<String, OrmError> {
        let mut crumbs: Vec<String> = Self::get_ancestors(ds, owner, false)?.iter().rev().map(Self::title_of).collect();
        crumbs.push(Self::title_of(owner));
        Ok(crumbs.join(separator))
    }

    /// getTreeTitle(): MenuTitle ?: Title, XML-escaped
    pub fn get_tree_title(owner: &DataObject) -> String {
        let menu = owner.get_field("MenuTitle");
        let title = if menu.truthy() { menu } else { owner.get_field("Title") };
        crate::view::dbfield::raw2xml(&title.to_php_string())
    }

    /// `config()->get('can_be_root')` as a boolean
    pub fn can_be_root(class: &str) -> bool {
        Self::config(class, "can_be_root").is_some_and(|v| !matches!(v, ConfigValue::Null | ConfigValue::Bool(false)) && !matches!(v.to_php_string().as_str(), "" | "0"))
    }

    /// getSortField(): the sort_field config
    pub fn get_sort_field(class: &str) -> Option<String> {
        Self::config(class, "sort_field").filter(|v| !v.is_null()).map(|v| v.to_php_string())
    }

    /// defaultParent(): the default_parent config
    pub fn default_parent(class: &str) -> Option<String> {
        Self::config(class, "default_parent").filter(|v| !v.is_null()).map(|v| v.to_php_string())
    }

    /// defaultChild(): default_child when it is allowed, else the first allowed child
    pub fn default_child(class: &str) -> Option<String> {
        let allowed = Self::allowed_children(class);
        if allowed.is_empty() {
            return None;
        }
        let default = Self::config(class, "default_child").map(|v| v.to_php_string()).unwrap_or_default();
        if default.is_empty() || !allowed.contains(&default) {
            return allowed.first().cloned();
        }
        Some(default)
    }

    /// allowedChildren(): the allowed_children config of the nearest class that sets it (uninherited);
    /// `*Class` allows only that class, `Class` it and its subclasses, none set: the hierarchy base class
    pub fn allowed_children(class: &str) -> Vec<String> {
        if let Some(c) = ALLOWED_CHILDREN_CACHE.with(|c| c.borrow().get(class).cloned()) {
            return c;
        }
        let base_class = Self::get_hierarchy_base_class(class);
        let inst = crate::core::config::config::Config::inst();
        let uninherited = Exclude::Flags(crate::core::config::config::Config::UNINHERITED);
        let mut candidates = None;
        let mut defined_on = class.to_string();
        for c in DataObjectSchema::ancestry(class).into_iter().rev() {
            defined_on = c.clone();
            if inst.exists(&c, Some("allowed_children"), uninherited.clone()) {
                candidates = inst.get(&c, Some("allowed_children"), uninherited.clone());
                break;
            }
            // Stop checking if we've hit the first class in the class hierarchy which has this extension
            if c == base_class {
                break;
            }
        }
        if candidates.as_ref().and_then(|v| v.as_str()) == Some("none") {
            return vec![];
        }
        if defined_on != class {
            if let Some(c) = ALLOWED_CHILDREN_CACHE.with(|c| c.borrow().get(&defined_on).cloned()) {
                ALLOWED_CHILDREN_CACHE.with(|cache| cache.borrow_mut().insert(class.to_string(), c.clone()));
                return c;
            }
        }
        let mut candidates = candidates.map(|v| Self::config_strings(&v)).unwrap_or_default();
        candidates.retain(|c| !c.is_empty());
        if candidates.is_empty() {
            candidates = vec![base_class];
        }
        let mut allowed = vec![];
        for candidate in candidates {
            if let Some(only) = candidate.strip_prefix('*') {
                allowed.push(only.to_string());
            } else if DataObjectSchema::spec(&candidate).is_some() {
                allowed.extend(
                    DataObjectSchema::subclasses_for(&candidate)
                        .into_iter()
                        .filter(|c| !DataObjectSchema::hooks(c).is_some_and(|h| h.hidden_class())),
                );
            }
        }
        ALLOWED_CHILDREN_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.insert(class.to_string(), allowed.clone());
            if defined_on != class {
                cache.insert(defined_on, allowed.clone());
            }
        });
        allowed
    }
    /// validateNonCyclicalHierarchy()
    fn validate_non_cyclical_hierarchy(&self, ds: &DataStore, owner: &DataObject, result: &mut ValidationResult) {
        // The object is new, won't be looping.
        if !owner.get_field("ID").truthy() {
            return;
        }
        // The object has no parent, won't be looping.
        if !owner.get_field("ParentID").truthy() {
            return;
        }
        // The parent has not changed, skip the checks for performance reasons.
        if !owner.is_changed(Some("ParentID"), CHANGE_STRICT) {
            return;
        }
        // Walk the hierarchy upwards until we reach the top, or until we reach the originating node again.
        let mut node = Some(owner.clone());
        let mut guard = 0;
        while let Some(n) = node {
            if !n.get_field("ParentID").truthy() || guard > 10_000 {
                break;
            }
            guard += 1;
            if n.get_field("ParentID").to_int() == owner.id() {
                result.add_error(
                    &format!(
                        "Infinite loop found within the \"{}\" hierarchy. Please change the parent to resolve this",
                        owner.class()
                    ),
                    "bad",
                );
                break;
            }
            node = n.get_component(ds, "Parent").ok().flatten();
        }
    }
}

impl Extension for Hierarchy {
    /// Hierarchy::get_extra_config()
    fn extra_has_one(&self, class: &str) -> Vec<(String, String)> {
        vec![("Parent".into(), class.into())]
    }

    /// Hierarchy::onFlushCache()
    fn on_flush_cache(&self, _ds: &DataStore, _owner: &mut DataObject) {
        Self::flush_cache();
    }

    /// Hierarchy::updateValidate()
    fn update_validate(&self, ds: &DataStore, owner: &DataObject, result: &mut ValidationResult) {
        self.validate_non_cyclical_hierarchy(ds, owner, result);
        // "Can be root" validation
        if !Self::can_be_root(owner.class()) && !owner.get_field("ParentID").truthy() {
            result.add_error(&format!("Model type \"{}\" is not allowed on the root level", owner.class()), TYPE_ERROR);
        }
        // Allowed children validation (VirtualPage::getRecordForAllowedChildrenValidation is not ported)
        if let Ok(Some(parent)) = Self::get_parent(ds, owner, None) {
            let allowed = Self::allowed_children(parent.class());
            if !allowed.iter().any(|c| c == &owner.get_str("ClassName")) {
                result.add_error(
                    &format!("Model type \"{}\" not allowed as child of this parent record", owner.class()),
                    TYPE_ERROR,
                );
            }
        }
    }
}

