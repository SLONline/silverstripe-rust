//! `SilverStripe\Forms\TreeDropdownField` – a dropdown of a hierarchical DataObject (React TreeDropdownField).
//!
//! The framework forms have no ORM access: the queries of the source object (getCacheKey(), objectForKey(),
//! the singleton's singular name) go through [`TreeDropdownSource`], which the owner of the field provides.

use std::collections::HashMap;
use std::rc::Rc;

use super::form_field::{self, FieldRc, FormField, FormFieldTrait};
use super::tree_dropdown_field_readonly::TreeDropdownFieldReadonly;
use crate::array_data::ArrayData;
use crate::control::Response;
use crate::orm::hierarchy::marked_set::{MarkedSet, Subtree};
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\TreeDropdownField`.
pub const TREE_DROPDOWN_FIELD: &str = "SilverStripe\\Forms\\TreeDropdownField";
const ANCESTRY: &[&str] = &[TREE_DROPDOWN_FIELD, form_field::FORM_FIELD];

/// A record of the source object as getSchemaStateDefaults() reads it
pub struct TreeDropdownRecord {
    /// `$record->obj($keyField)->getValue()`
    pub id: PhpValue,
    /// `$record->obj($titleField)->getValue()`
    pub title: PhpValue,
    /// `$record->obj($labelField)->getSchemaValue()`
    pub treetitle: PhpValue,
    /// the titles of `$record->getAncestors(true)->reverse()`
    pub ancestor_titles: Vec<String>,
}

/// A record of the source object as tree() reads it (`id` 0 = the singleton root)
#[derive(Clone)]
pub struct TreeDropdownNode {
    /// The record ID (0: the root).
    pub id: i64,
    /// The `ParentID` of the record.
    pub parent_id: i64,
    /// The record's class name.
    pub class_name: String,
    /// `$child->obj($titleField)` schema value
    pub title: PhpValue,
    /// `$child->obj('TreeTitle')` (HTML)
    pub treetitle: PhpValue,
}

/// The database side of the source object
pub trait TreeDropdownSource {
    /// `DataObject::singleton($sourceObject)` as a tree node
    fn singleton(&self) -> TreeDropdownNode;
    /// `DataObject::get($sourceObject)->byID($id)`
    fn node(&self, id: i64) -> Option<TreeDropdownNode>;
    /// the children of `$childrenMethod` (`tree_children_method` of the hierarchy base class)
    fn children(&self, id: i64) -> Vec<TreeDropdownNode>;
    /// `$numChildrenMethod` (numChildren)
    fn num_children(&self, id: i64) -> usize;
    /// getSearchResults(): the search callback or the PartialMatch filter on the label/title fields
    fn search_results(&self, label_field: &str, search: &str) -> Vec<TreeDropdownNode>;
    /// `DataObject::get($sourceObject)->filter("ID", $ids)`
    fn by_ids(&self, ids: &[i64]) -> Vec<TreeDropdownNode>;
    /// TreeDropdownField::getCacheKey(): `DataList::create($target)->max('LastEdited')`
    fn cache_key(&self) -> PhpValue;
    /// TreeDropdownField::objectForKey()
    fn object_for_key(&self, key_field: &str, title_field: &str, label_field: &str, key: &PhpValue) -> Option<TreeDropdownRecord>;
    /// `_t('SilverStripe\Forms\DropdownField.SEARCH_OR_CHOOSE_MODEL', '(Search or choose {name})',
    /// ['name' => singleton($sourceObject)->i18n_singular_name()])`
    fn search_or_choose_model(&self) -> String;
    /// `$child->obj($labelField)->getValue()` of a node (TreeTitle by default)
    fn label(&self, node: &TreeDropdownNode, _label_field: &str) -> PhpValue {
        node.treetitle.clone()
    }
    /// the label field is cast as HTMLFragment (Folder.casting TreeTitle), not Text
    fn label_is_html(&self) -> bool {
        false
    }
}

/// `TreeDropdownField`: a dropdown of a hierarchical DataObject (React TreeDropdownField).
#[derive(Clone)]
pub struct TreeDropdownField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$sourceObject`: the class name of the hierarchical source object.
    pub source_object: String,
    /// The database side of the source object.
    pub source: Rc<dyn TreeDropdownSource>,
    /// `$keyField`: the field of the records used as value.
    pub key_field: String,
    /// `$labelField`: the field of the records shown as label (HTML).
    pub label_field: String,
    /// `$titleField`: the plain-text equivalent of the label field (default `Title`).
    pub title_field: String,
    /// `$showSearch`: show the search box.
    pub show_search: bool,
    /// `$baseID`: the ID of the record the tree starts from (0: the root).
    pub base_id: i64,
    /// `$hasEmptyDefault`: offer an empty option.
    pub has_empty_default: bool,
    /// `$emptyString`: the title of the empty option.
    pub empty_string: Option<String>,
    /// `$showSelectedPath`: show the full path of the selected record (single select only).
    pub show_selected_path: bool,
    /// setFilterFunction(): the nodes the tree shows (filterMarking())
    pub filter_function: Option<Rc<dyn Fn(&TreeDropdownNode) -> bool>>,
    /// setDisableFunction(): the nodes shown disabled (nodeIsDisabled())
    pub disable_function: Option<Rc<dyn Fn(&TreeDropdownNode) -> bool>>,
    /// setSearchFunction(): `($sourceObject, $labelField, $search)` → the matching nodes (getSearchResults())
    pub search_function: Option<Rc<dyn Fn(&str, &str, &str) -> Vec<TreeDropdownNode>>>,
}

/// TreeDropdownField.node_threshold_total
pub const NODE_THRESHOLD_TOTAL: usize = 30;

impl TreeDropdownField {
    /// TreeDropdownField::__construct($name, $title = null, $sourceObject = null, $keyField = 'ID',
    /// $labelField = 'TreeTitle', $showSearch = true)
    pub fn new(name: &str, title: Option<PhpValue>, source_object: &str, source: Rc<dyn TreeDropdownSource>) -> TreeDropdownField {
        let mut f = TreeDropdownField {
            form_field: FormField::new(name, title),
            source_object: source_object.into(),
            source,
            key_field: "ID".into(),
            label_field: "TreeTitle".into(),
            title_field: "Title".into(),
            show_search: true,
            base_id: 0,
            has_empty_default: false,
            empty_string: None,
            show_selected_path: false,
            filter_function: None,
            disable_function: None,
            search_function: None,
        };
        f.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_SINGLESELECT.into());
        f.form_field.schema_component = Some("TreeDropdownField".into());
        f.form_field.add_extra_class("single");
        // Set a default value of 0 instead of null
        f.form_field.value = PhpValue::Int(0);
        f
    }

    /// TreeDropdownField::setEmptyString()
    pub fn set_empty_string(&mut self, s: &str) {
        self.has_empty_default = true;
        self.empty_string = Some(s.into());
    }

    /// TreeDropdownField::tree(): the whole tree or a part of it for an ajax request. `request_var` reads
    /// the request vars, `id_param` is `latestParam('ID')`, `max_child_nodes` is the root's
    /// `node_threshold_leaf`.
    pub fn tree(&self, request_var: &dyn Fn(&str) -> Option<String>, id_param: Option<&str>, max_child_nodes: usize, r: &Renderer) -> Response {
        let src = &self.source;
        // Regular source specification
        let mut is_sub_tree = false;
        let search = request_var("search").filter(|s| !s.is_empty() && s != "0");
        let id = match id_param.filter(|p| PhpValue::str(*p).is_numeric()) {
            Some(p) => php_intval(p),
            None => php_intval(&request_var("ID").unwrap_or_default()),
        };

        // pre-process the tree - search needs to operate globally, not locally as marking filter does
        let mut search_ids: Vec<(i64, bool)> = vec![];
        let mut real_search_ids: Vec<i64> = vec![];
        if let Some(search) = &search {
            self.populate_ids(search, &mut search_ids, &mut real_search_ids);
        }

        let force_full_tree = request_var("forceFullTree").is_some_and(|v| !v.is_empty() && v != "0");
        let obj = if id != 0 && !force_full_tree {
            is_sub_tree = true;
            match src.node(id) {
                Some(o) => o,
                // Exception: the object could not be found
                None => return Response { status: 500, headers: vec![("content-type", "text/plain;charset=UTF-8".into())], body: String::new() },
            }
        } else {
            let base = if self.base_id != 0 { src.node(self.base_id) } else { None };
            base.unwrap_or_else(|| src.singleton())
        };

        // Set filter on searched nodes: filterMarking() limits the marked children
        let filtering = self.filter_function.is_some() || search.is_some();
        let marked_search = |n: &TreeDropdownNode| {
            if self.filter_function.as_ref().is_some_and(|f| !f(n)) {
                return false;
            }
            search.is_none() || search_ids.iter().any(|(i, m)| *i == n.id && *m)
        };
        let mut marking_set = MarkedSet::new(
            obj,
            |n: &TreeDropdownNode| n.id,
            |n: &TreeDropdownNode| {
                let children = src.children(n.id);
                if filtering {
                    children.into_iter().filter(|c| marked_search(c)).collect()
                } else {
                    children
                }
            },
            |n: &TreeDropdownNode| src.num_children(n.id),
            NODE_THRESHOLD_TOTAL,
            max_child_nodes,
        );
        if filtering {
            // Rely on filtering to limit tree
            marking_set.enable_limiting = false;
        }

        // Begin marking
        marking_set.mark_partial_tree();

        // Explicitly mark our search results if necessary
        for (sid, marked) in &search_ids {
            if *marked {
                if let Some(o) = src.node(*sid) {
                    marking_set.mark_to_expose(&self.ancestor_ids(&o));
                }
            }
        }

        // Allow to pass values to be selected within the ajax request
        let value = match request_var("forceValue").filter(|v| !v.is_empty() && v != "0") {
            Some(v) => v,
            None if self.get_value().truthy() => self.get_value().to_php_string(),
            None => String::new(),
        };
        if !value.is_empty() {
            let re = regex::Regex::new(r",\s*").unwrap();
            for v in re.split(&value) {
                if v.is_empty() || v == "0" || v == "unchanged" {
                    continue;
                }
                let Some(o) = self.object_for_key_node(v) else { continue };
                marking_set.mark_to_expose(&self.ancestor_ids(&o));
            }
        }

        let tree = marking_set.get_tree();
        // Determine output format
        if request_var("format").as_deref() == Some("json") {
            let mut json = self.subtree_as_array(&tree, is_sub_tree);
            if request_var("flatList").is_some_and(|v| !v.is_empty() && v != "0") {
                let children = json.get("children").cloned().unwrap_or_else(PhpValue::arr);
                let flat = flatten_children_array(&children, &[], search.is_some(), &real_search_ids);
                json.set("children", flat);
            }
            Response { status: 200, headers: vec![("content-type", "application/json".into())], body: json.json_encode() }
        } else {
            let tpl = r.engine.find_template_typed(&[(format!("{TREE_DROPDOWN_FIELD}_HTML"), Some("Includes"))], None);
            let html = self.render_subtree(&tree, &marking_set, tpl.as_deref(), is_sub_tree, r).1;
            Response { status: 200, headers: vec![("content-type", "text/html;charset=UTF-8".into())], body: html }
        }
    }

    /// getAncestors(true)->reverse() as ids, the root first
    fn ancestor_ids(&self, node: &TreeDropdownNode) -> Vec<i64> {
        let mut ids = vec![node.id];
        let mut parent = node.parent_id;
        while parent > 0 && !ids.contains(&parent) {
            match self.source.node(parent) {
                Some(p) => {
                    ids.push(p.id);
                    parent = p.parent_id;
                }
                None => break,
            }
        }
        ids.reverse();
        ids
    }

    /// objectForKey() as a tree node (the key field is ID)
    fn object_for_key_node(&self, key: &str) -> Option<TreeDropdownNode> {
        let id = key.trim().parse::<i64>().ok()?;
        self.source.node(id)
    }

    /// nodeIsDisabled($node)
    pub fn node_is_disabled(&self, node: &TreeDropdownNode) -> bool {
        self.disable_function.as_ref().is_some_and(|f| f(node))
    }

    /// getSearchResults(): the search function, else the source's PartialMatch search
    fn get_search_results(&self, search: &str) -> Vec<TreeDropdownNode> {
        match &self.search_function {
            Some(f) => f(&self.source_object, &self.label_field, search),
            None => self.source.search_results(&self.label_field, search),
        }
    }

    /// TreeDropdownField::populateIDs(): the search results and their parents
    fn populate_ids(&self, search: &str, search_ids: &mut Vec<(i64, bool)>, real_search_ids: &mut Vec<i64>) {
        let set = |ids: &mut Vec<(i64, bool)>, id: i64| {
            if !ids.iter().any(|(i, _)| *i == id) {
                ids.push((id, true));
            }
        };
        // get all the leaves to be displayed
        let res = self.get_search_results(search);
        let mut parents: Vec<i64> = vec![];
        for row in &res {
            if row.parent_id != 0 && !parents.contains(&row.parent_id) {
                parents.push(row.parent_id);
            }
            set(search_ids, row.id);
        }
        *real_search_ids = res.iter().map(|r| r.id).collect();
        // iteratively fetch the parents in bulk, until all the leaves can be accessed using the tree control
        while !parents.is_empty() {
            let items = self.source.by_ids(&parents);
            parents = vec![];
            for item in items {
                if item.parent_id != 0 && !parents.contains(&item.parent_id) {
                    parents.push(item.parent_id);
                }
                set(search_ids, item.id);
            }
        }
    }

    /// the `$customised` serialiser of tree()
    fn customised(&self, n: &TreeDropdownNode, is_sub_tree: bool) -> Vec<(&'static str, PhpValue)> {
        vec![
            ("name", PhpValue::Str(self.get_name())),
            ("id", PhpValue::Int(n.id)),
            ("title", n.title.clone()),
            ("treetitle", n.treetitle.clone()),
            ("disabled", PhpValue::Bool(self.node_is_disabled(n))),
            ("isSubTree", PhpValue::Bool(is_sub_tree)),
        ]
    }

    /// MarkedSet::getSubtreeAsArray() with the customised serialiser
    fn subtree_as_array(&self, data: &Subtree<TreeDropdownNode>, is_sub_tree: bool) -> PhpValue {
        let mut out = PhpValue::assoc(vec![
            ("marked", PhpValue::Bool(data.marked)),
            ("expanded", PhpValue::Bool(data.expanded)),
            ("opened", PhpValue::Bool(data.opened)),
            ("depth", PhpValue::Int(data.depth as i64)),
            ("count", PhpValue::Int(data.count as i64)),
            ("limited", PhpValue::Bool(data.limited)),
            ("children", PhpValue::arr()),
        ]);
        for (k, v) in self.customised(&data.node, is_sub_tree) {
            out.set(k, v);
        }
        out.set("children", PhpValue::list(data.children.iter().map(|c| self.subtree_as_array(c, is_sub_tree)).collect()));
        out
    }

    /// MarkedSet::renderSubtree() with the TreeDropdownField_HTML template
    fn render_subtree(
        &self,
        data: &Subtree<TreeDropdownNode>,
        set: &MarkedSet<TreeDropdownNode>,
        tpl: Option<&crate::view::Template>,
        is_sub_tree: bool,
        r: &Renderer,
    ) -> (Value, String) {
        let children: Vec<Value> = data.children.iter().map(|c| self.render_subtree(c, set, tpl, is_sub_tree, r).0).collect();
        let n = &data.node;
        let node = ArrayData::new([("ID", Value::Int(n.id)), ("ClassName", Value::text(n.class_name.as_str()))]).value();
        let mut fields: Vec<(&str, Value)> = vec![
            ("node", node),
            ("marked", Value::Bool(data.marked)),
            ("expanded", Value::Bool(data.expanded)),
            ("opened", Value::Bool(data.opened)),
            ("depth", Value::Int(data.depth as i64)),
            ("count", Value::Int(data.count as i64)),
            ("limited", Value::Bool(data.limited)),
            ("children", Value::List(Rc::new(children))),
            ("markingClasses", Value::text(set.marking_classes(n))),
            ("name", Value::text(self.get_name())),
            ("id", Value::Int(n.id)),
            ("title", form_field::php_to_value(&n.title)),
            // `$child->obj($labelField)` cast as Text (or HTMLFragment)
            ("treetitle", {
                let label = self.source.label(n, &self.label_field).to_php_string();
                if self.source.label_is_html() { Value::html(label) } else { Value::text(label) }
            }),
            ("disabled", Value::Bool(self.node_is_disabled(n))),
            ("isSubTree", Value::Bool(is_sub_tree)),
        ];
        let html = match tpl {
            Some(t) => r.render_template(t, ArrayData::new(fields.clone()).value(), HashMap::new()),
            None => String::new(),
        };
        fields.push(("SubTree", Value::html(html.as_str())));
        (ArrayData::new(fields).value(), html)
    }

    /// TreeDropdownField::getEmptyString()
    pub fn get_empty_string(&self) -> String {
        match &self.empty_string {
            Some(s) => s.clone(),
            None => self.source.search_or_choose_model(),
        }
    }
}

impl FormFieldTrait for TreeDropdownField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self, self)
    }
    fn extra_class(&self) -> String {
        extra_class(self, self)
    }
    fn get_attributes(&self) -> PhpValue {
        get_attributes(self, self)
    }
    fn get_schema_state_defaults(&self) -> PhpValue {
        get_schema_state_defaults(self, self)
    }
    fn get_schema_data_defaults(&self) -> PhpValue {
        get_schema_data_defaults(self, self)
    }
    fn get_schema_validation(&self) -> PhpValue {
        get_schema_validation(self)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        lookup(self, self, name, args, r)
    }
}

/// TreeDropdownField::performReadonlyTransformation(): a TreeDropdownField_Readonly copy (castedCopy()
/// constructs it with the source object, so the other settings are the defaults; setTitleField() is called on
/// the original)
pub fn perform_readonly_transformation(this: &dyn FormFieldTrait, t: &TreeDropdownField) -> FieldRc {
    let mut copy = TreeDropdownField::new(&t.form_field.name, None, &t.source_object, t.source.clone());
    copy.form_field.readonly = true;
    copy.key_field = t.key_field.clone();
    copy.label_field = t.label_field.clone();
    form_field::casted_copy(this, form_field::rc(TreeDropdownFieldReadonly { tree_dropdown_field: copy }))
}

/// TreeDropdownField::extraClass()
pub fn extra_class(this: &dyn FormFieldTrait, t: &TreeDropdownField) -> String {
    let search = if t.show_search { "searchable" } else { "" };
    format!("{} {}", form_field::extra_class(this), search)
}

/// TreeDropdownField::getAttributes()
pub fn get_attributes(this: &dyn FormFieldTrait, t: &TreeDropdownField) -> PhpValue {
    let attributes = PhpValue::assoc(vec![("class", PhpValue::Str(this.extra_class())), ("id", PhpValue::Str(this.id()))]);
    attributes.merge(&t.form_field.attributes)
}

/// TreeDropdownField::getSchemaValidation()
pub fn get_schema_validation(this: &dyn FormFieldTrait) -> PhpValue {
    let mut list = form_field::get_schema_validation(this);
    if list.get("required").is_some() {
        list.set("required", PhpValue::assoc(vec![("extraEmptyValues", PhpValue::list(vec![PhpValue::str("0")]))]));
    }
    list
}

/// the template getters of TreeDropdownField
pub fn lookup(this: &dyn FormFieldTrait, t: &TreeDropdownField, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    match name {
        "showsearch" | "getshowsearch" => Some(Value::Bool(t.show_search)),
        "treebaseid" | "gettreebaseid" => Some(Value::Int(t.base_id)),
        "emptystring" | "getemptystring" => Some(Value::text(t.get_empty_string())),
        _ => form_field::lookup(this, name, args, r),
    }
}

/// TreeDropdownField::getSchemaStateDefaults()
pub fn get_schema_state_defaults(this: &dyn FormFieldTrait, t: &TreeDropdownField) -> PhpValue {
    let mut data = form_field::get_schema_state_defaults(this);
    let value = this.get_value();
    let record = if value.truthy() {
        t.source.object_for_key(&t.key_field, &t.title_field, &t.label_field, &value)
    } else {
        None
    };
    let mut d = data.get("data").cloned().unwrap_or_else(PhpValue::arr);
    d.set("cacheKey", t.source.cache_key());
    d.set("showSelectedPath", PhpValue::Bool(t.show_selected_path));
    if let Some(record) = record {
        let title_path = if t.show_selected_path {
            record.ancestor_titles.iter().map(|t| format!("{t}/")).collect::<String>()
        } else {
            String::new()
        };
        d.set(
            "valueObject",
            PhpValue::assoc(vec![
                ("id", record.id),
                ("title", record.title),
                ("treetitle", record.treetitle),
                ("titlePath", PhpValue::Str(title_path)),
            ]),
        );
    }
    data.set("data", d);
    data
}
/// TreeDropdownField::getSchemaDataDefaults()
pub fn get_schema_data_defaults(this: &dyn FormFieldTrait, t: &TreeDropdownField) -> PhpValue {
    let mut data = form_field::get_schema_data_defaults(this);
    let mut d = data.get("data").cloned().unwrap_or_else(PhpValue::arr);
    d = d.merge(&PhpValue::assoc(vec![
        ("urlTree", PhpValue::Str(form_field::link(this, Some("tree")))),
        ("showSearch", PhpValue::Bool(t.show_search)),
        ("treeBaseId", PhpValue::Int(t.base_id)),
        ("emptyString", PhpValue::Str(t.get_empty_string())),
        ("hasEmptyDefault", PhpValue::Bool(t.has_empty_default)),
        ("multiple", PhpValue::Bool(false)),
    ]));
    data.set("data", d);
    data
}

/// TreeDropdownField::flattenChildrenArray()
fn flatten_children_array(children: &PhpValue, parent_titles: &[String], searching: bool, real_search_ids: &[i64]) -> PhpValue {
    let mut output = vec![];
    for child in children.values() {
        let mut child_titles = parent_titles.to_vec();
        child_titles.push(child.get("title").map(|t| t.to_php_string()).unwrap_or_default());
        let grand_children = child.get("children").cloned().unwrap_or_else(PhpValue::arr);
        let context_string = parent_titles.join("/");
        let mut child = child.clone();
        child.remove("children");
        child.set("contextString", PhpValue::Str(if context_string.is_empty() { String::new() } else { format!("{context_string}/") }));
        let id = child.get("id").map(|i| i.to_php_string().parse::<i64>().unwrap_or(0)).unwrap_or(0);
        if !searching || real_search_ids.contains(&id) {
            output.push(child);
        }
        output.extend(flatten_children_array(&grand_children, &child_titles, searching, real_search_ids).values());
    }
    PhpValue::list(output)
}

/// `(int)$string`
fn php_intval(s: &str) -> i64 {
    let s = s.trim_start();
    let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0)
}

#[allow(unused)]
fn _unused(_: &FieldRc) {}
