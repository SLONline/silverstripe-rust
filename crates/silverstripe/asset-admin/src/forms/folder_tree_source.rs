//! Folder's Hierarchy as the source of the ParentID TreeDropdownField (`$sourceObject = Folder::class`,
//! the label TreeTitle is Folder::getTreeTitle(), the folders are in File.default_sort, "Name").

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use framework::forms::file_handle_field::StoreHolder;
use framework::forms::tree_dropdown_field::{TreeDropdownNode, TreeDropdownRecord, TreeDropdownSource};
use framework::php_serialize::PhpValue;
use framework::view::dbfield::raw2xml;
use framework::view::Engine;

/// The folders of the ParentID TreeDropdownField.
pub struct FolderTreeSource {
    /// the request's data store
    pub env: Rc<dyn StoreHolder>,
    search_or_choose: String,
}

/// The data store of an admin request
pub struct RequestStore(pub Rc<AdminRequest>);

impl StoreHolder for RequestStore {
    fn store(&self) -> &framework::orm::DataStore {
        &self.0.store
    }
}

impl FolderTreeSource {
    /// The source over the data store of the admin request.
    pub fn new(st: Rc<AdminRequest>, e: &Engine) -> FolderTreeSource {
        Self::with_store(Rc::new(RequestStore(st)), e)
    }

    /// The source on any data store (FormScaffolder: Folder::scaffoldFormFieldForHasOne())
    pub fn with_store(env: Rc<dyn StoreHolder>, e: &Engine) -> FolderTreeSource {
        let name = e.t(&format!("{}.SINGULARNAME", assets::FOLDER_CLASS), "Folder", &[]);
        let search_or_choose = e.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", name)]);
        FolderTreeSource { env, search_or_choose }
    }

    fn nodes(&self, where_sql: &str, params: &[PhpValue]) -> Vec<TreeDropdownNode> {
        let table = format!("File{}", self.env.store().stage.suffix());
        let sql = format!(
            "SELECT \"ID\", \"ParentID\", \"ClassName\", \"Title\" FROM \"{table}\" WHERE \"ClassName\" = ?{where_sql} ORDER BY \"Name\""
        );
        let mut all = vec![PhpValue::str(assets::FOLDER_CLASS)];
        all.extend_from_slice(params);
        self.env
            .store()
            .prepared(&sql, &all)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                let title = get(3);
                TreeDropdownNode {
                    id: get(0).to_int(),
                    parent_id: get(1).to_int(),
                    class_name: get(2).to_php_string(),
                    treetitle: tree_title(&title),
                    title,
                }
            })
            .collect()
    }
}

/// Folder::getTreeTitle() as an HTMLFragment schema value
fn tree_title(title: &PhpValue) -> PhpValue {
    let t = title.to_php_string().replace("\r\n", " ").replace(['\n', '\r'], " ");
    let html = format!("<span class=\"jstree-foldericon\"></span><span class=\"item\">{}</span>", raw2xml(&t));
    PhpValue::assoc(vec![("html", PhpValue::Str(html))])
}

impl TreeDropdownSource for FolderTreeSource {
    fn singleton(&self) -> TreeDropdownNode {
        TreeDropdownNode { id: 0, parent_id: 0, class_name: assets::FOLDER_CLASS.into(), title: PhpValue::Null, treetitle: tree_title(&PhpValue::Null) }
    }
    fn node(&self, id: i64) -> Option<TreeDropdownNode> {
        self.nodes(" AND \"ID\" = ?", &[PhpValue::Int(id)]).into_iter().next()
    }
    fn children(&self, id: i64) -> Vec<TreeDropdownNode> {
        self.nodes(" AND \"ParentID\" = ?", &[PhpValue::Int(id)])
    }
    fn num_children(&self, id: i64) -> usize {
        self.children(id).len()
    }
    fn search_results(&self, _label_field: &str, search: &str) -> Vec<TreeDropdownNode> {
        self.nodes(" AND \"Title\" LIKE ?", &[PhpValue::Str(format!("%{search}%"))])
    }
    fn by_ids(&self, ids: &[i64]) -> Vec<TreeDropdownNode> {
        ids.iter().filter_map(|i| self.node(*i)).collect()
    }
    /// TreeDropdownField::getCacheKey(): `DataList::create(Folder::class)->max('LastEdited')`
    fn cache_key(&self) -> PhpValue {
        let table = format!("File{}", self.env.store().stage.suffix());
        self.env
            .store()
            .prepared(&format!("SELECT MAX(\"LastEdited\") FROM \"{table}\" WHERE \"ClassName\" = ?"), &[PhpValue::str(assets::FOLDER_CLASS)])
            .ok()
            .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.clone())))
            .unwrap_or(PhpValue::Null)
    }
    fn object_for_key(&self, _key_field: &str, title_field: &str, _label_field: &str, key: &PhpValue) -> Option<TreeDropdownRecord> {
        let id = key.to_php_string().parse::<i64>().ok()?;
        let n = self.node(id)?;
        // the record's `$titleField`: Title, or Filename (Folder::getFilename(), MoveFormFactory)
        let title = if title_field == "Filename" {
            let ds = self.env.store();
            let obj = framework::orm::data_object::DataObject::get_by_id(ds, assets::FOLDER_CLASS, id).ok().flatten()?;
            PhpValue::Str(assets::file::get_filename(ds, &obj))
        } else {
            n.title.clone()
        };
        // getAncestors(true)->reverse(): the titles from the root down to the folder
        let mut titles = vec![n.title.to_php_string()];
        let mut parent = n.parent_id;
        while parent > 0 {
            let Some(p) = self.node(parent) else { break };
            titles.push(p.title.to_php_string());
            parent = p.parent_id;
        }
        titles.reverse();
        Some(TreeDropdownRecord { id: PhpValue::Int(n.id), title, treetitle: n.treetitle, ancestor_titles: titles })
    }
    /// `$child->obj('TreeTitle')->getValue()`: the HTML of Folder::getTreeTitle()
    fn label(&self, node: &TreeDropdownNode, _label_field: &str) -> PhpValue {
        node.treetitle.get("html").cloned().unwrap_or_else(|| node.treetitle.clone())
    }
    fn label_is_html(&self) -> bool {
        true
    }
    fn search_or_choose_model(&self) -> String {
        self.search_or_choose.clone()
    }
}
