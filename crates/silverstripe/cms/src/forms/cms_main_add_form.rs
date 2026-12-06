//! `SilverStripe\CMS\Forms\CMSMainAddForm` – the "Add new page" form of CMSMain (/admin/pages/add and the
//! dialog of the list view).
//!
//! The form actions are dispatched by name (`do_add` / `do_cancel`) from CMSMain's form submission hook.

use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use framework::core::convert::raw2htmlid;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken, FORM};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::rc;
use framework::forms::literal_field::LiteralField;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::selection_group::SelectionGroup;
use framework::forms::selection_group_item::SelectionGroupItem;
use framework::forms::tree_dropdown_field::{TreeDropdownField, TreeDropdownNode, TreeDropdownRecord, TreeDropdownSource};
use framework::view::value::raw2xml;
use framework::orm::get_str;
use framework::php_serialize::PhpValue;
use framework::view::Engine;
use framework::control::session::Session;
use framework::control::{join_links, Response};
use framework::orm::data_object::DataObject;
use framework::orm::DataStore;
use sea_query::{Alias, Cond, Expr, ExprTrait, Func, Query};

use crate::controllers::cms_main::{i18n_singular_name, SITE_TREE};
use crate::controllers::cms_main_tree::{self, icon_class, TreePage, ALLOWED_SUB_CLASSES};

/// The PHP class name of CMSMainAddForm.
pub const CMS_MAIN_ADD_FORM: &str = "SilverStripe\\CMS\\Forms\\CMSMainAddForm";
const CLASSES: &[&str] = &[CMS_MAIN_ADD_FORM, FORM];

/// CMSMain::getDefaultModelClass(): SiteTree.default_child (Page)
pub const DEFAULT_MODEL_CLASS: &str = "Page";

/// `SilverStripe\CMS\Forms\CMSMainAddForm`
pub struct CMSMainAddForm {
    /// The form.
    pub form: Rc<Form>,
}

impl CMSMainAddForm {
    /// CMSMainAddForm::__construct(CMSMain $controller)
    pub fn new(controller: &Rc<LeftAndMain>, engine: &Engine) -> CMSMainAddForm {
        let fields = Self::create_fields(controller, engine);
        let actions = Self::create_actions(engine);
        let form = Form::new(CLASSES, "AddForm", Some(fields), Some(actions), None, None);
        form.set_controller_link(Some(&controller.link("")));
        form.set_controller_value(controller.value());
        // Form::__construct(): the token after restoreFormState() (no form state: doAdd is not ported)
        form.enable_security_token(SecurityToken { name: "SecurityID".into(), value: controller.st.security_id.clone() });
        form.set_html_id("Form_AddForm");
        form.set_strict_form_method_check(false);
        form.set_attribute("data-pjax-fragment", "CurrentForm");
        form.set_attribute("data-hints", cms_main_tree::tree_hints(controller, engine));
        form.set_attribute("data-childfilter", controller.link("childfilter"));
        form.add_extra_class(&format!("flexbox-area-grow fill-height cms-add-form cms-content cms-edit-form {}", controller.base_css_classes()));
        form.set_templates(controller.get_templates_with_suffix("_AddForm"));
        CMSMainAddForm { form }
    }

    /// CMSMainAddForm::doAdd(): create the record of `RecordType` under `ParentID` (draft) and redirect to its edit form
    pub fn do_add(&self, controller: &Rc<LeftAndMain>, data: &PhpValue, engine: &Engine, session: &mut Session) -> Response {
        let store = &controller.st.store;
        let class_name = data.get("RecordType").map(|v| v.to_php_string()).unwrap_or_else(|| DEFAULT_MODEL_CLASS.to_string());
        let mut parent_id = data.get("ParentID").map(|v| v.to_int()).unwrap_or(0);
        let parent_obj = if parent_id > 0 { cms_main_tree::page(store, parent_id) } else { None };
        if parent_obj.is_none() {
            parent_id = 0;
        }
        // DataObject::singleton($className): a class that is not a page class is not ported
        let Some(class_name) = ALLOWED_SUB_CLASSES.iter().find(|c| c.eq_ignore_ascii_case(&class_name)).map(|c| c.to_string()) else {
            return admin::admin_root_controller::plain_error(500, "");
        };
        if !cms_main_tree::can_create(store, controller.st.member.as_deref(), parent_obj.as_deref()) {
            return admin::admin_root_controller::permission_failure(controller, false, engine, session);
        }
        let mut record = get_new_item(store, engine, &class_name, parent_id);
        if record.write(store).is_err() {
            return admin::admin_root_controller::plain_error(500, "");
        }
        let status = engine.t(
            "SilverStripe\\Admin\\LeftAndMain.CREATED_RECORD",
            "Created {name} \"{title}\"",
            &[("name", i18n_singular_name(engine, &class_name)), ("title", record.get_str("Title"))],
        );
        // CMSPageEditController::Link('show/' . $record->ID)
        let link = join_links(&[&cms_page_edit_controller_link(), &format!("show/{}", record.id())]);
        admin::admin_root_controller::admin_redirect(controller, &link, vec![("x-status", framework::control::rawurlencode(&status))])
    }

    /// CMSMainAddForm::doCancel()
    pub fn do_cancel(&self, controller: &Rc<LeftAndMain>) -> Response {
        admin::admin_root_controller::admin_redirect(controller, &controller.link(""), vec![])
    }

    /// CMSMainAddForm::createFields()
    fn create_fields(controller: &Rc<LeftAndMain>, engine: &Engine) -> FieldList {
        let singular = i18n_singular_name(engine, SITE_TREE);
        let step = |n: u32, title: String| {
            PhpValue::html_fragment(format!(
                "<span class=\"step-label\"><span class=\"flyout\">Step {n}. </span><span class=\"title\">{title}</span></span>"
            ))
        };
        let top_title = engine.t(&format!("{CMS_MAIN_ADD_FORM}.ParentMode_top"), "Top level", &[]);
        let child_title =
            engine.t(&format!("{CMS_MAIN_ADD_FORM}.ParentMode_child"), "Under another {type}", &[("type", singular.to_lowercase())]);

        let mut selected_model_class = DEFAULT_MODEL_CLASS.to_string();
        if let Some(rt) = controller.st.get_var("RecordType").filter(|r| !r.is_empty()) {
            // class_exists($recordType) && is_subclass_of($recordType, SiteTree)
            if ALLOWED_SUB_CLASSES.iter().any(|c| c.eq_ignore_ascii_case(&rt)) {
                selected_model_class = rt;
            }
        }

        let source: Rc<dyn TreeDropdownSource> = Rc::new(SiteTreeSource {
            env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(controller.st.clone())),
            search_or_choose: engine.t(
                "SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL",
                "(Search or choose {name})",
                &[("name", singular.clone())],
            ),
        });
        let parent_field = rc(TreeDropdownField::new("ParentID", Some(PhpValue::str("")), SITE_TREE, source));
        let top_field = rc(SelectionGroupItem::new(PhpValue::str("top"), vec![], Some(PhpValue::Str(top_title))));
        let child_field = rc(SelectionGroupItem::new(PhpValue::str("child"), vec![parent_field.clone()], Some(PhpValue::Str(child_title))));
        let parent_mode_field = rc(SelectionGroup::new("ParentModeField", vec![top_field.clone(), child_field], None));

        let restricted = engine.t(
            &format!("{CMS_MAIN_ADD_FORM}.AddRecordRestriction"),
            "Note: Some {model} types are not allowed for this selection",
            &[("model", singular.to_lowercase())],
        );
        let record_type = rc(OptionsetField::new(
            "RecordType",
            Some(step(2, engine.t(&format!("{CMS_MAIN_ADD_FORM}.ChooseRecordType"), "Choose {model} type", &[("model", singular.to_lowercase())]))),
            Self::get_record_types(engine),
            PhpValue::Str(selected_model_class),
        ));
        let fields = FieldList::new(vec![
            parent_mode_field.clone(),
            rc(LiteralField::new("RestrictedNote", &format!("<p class=\"alert alert-info message-restricted\">{restricted}</p>"))),
            record_type,
        ]);

        {
            let mut pm = parent_mode_field.borrow_mut();
            pm.set_title(step(1, engine.t(&format!("{CMS_MAIN_ADD_FORM}.ChooseParentMode"), "Choose where to create this record", &[])));
            pm.base_mut().add_extra_class("parent-mode");
            // Ensure the correct parent is set
            match controller.st.get_var("ParentID").filter(|p| !p.is_empty() && p != "0") {
                Some(parent_id) => {
                    pm.set_value(PhpValue::str("child"));
                    parent_field.borrow_mut().set_value(PhpValue::Int(php_intval(&parent_id)));
                }
                None => pm.set_value(PhpValue::str("top")),
            }
        }
        // Check if the current user has enough permissions to create top level records
        let can_top = controller.st.member.as_deref().is_some_and(|m| cms_main_tree::can_create_top_level(&controller.st.store, m));
        if !can_top {
            top_field.borrow_mut().set_disabled(true);
            parent_mode_field.borrow_mut().set_value(PhpValue::str("child"));
        }
        fields
    }

    /// CMSMainAddForm::createActions()
    fn create_actions(engine: &Engine) -> FieldList {
        let mut add = FormAction::new("doAdd", &engine.t("SilverStripe\\CMS\\Controllers\\CMSMain.Create", "Create", &[]));
        add.icon = Some("plus-circled".into());
        add.form_field.add_extra_class("btn-primary");
        add.use_button_tag = true;
        let mut cancel = FormAction::new("doCancel", &engine.t("SilverStripe\\CMS\\Controllers\\CMSMain.Cancel", "Cancel", &[]));
        cancel.form_field.add_extra_class("btn-secondary");
        cancel.use_button_tag = true;
        cancel.validation_exempt = true;
        FieldList::new(vec![rc(add), rc(cancel)])
    }

    /// CMSMainAddForm::getRecordTypes() over CMSMain::RecordTypes() (sorted by AddAction)
    fn get_record_types(engine: &Engine) -> PhpValue {
        let mut types: Vec<(&str, String)> = ALLOWED_SUB_CLASSES.iter().map(|c| (*c, i18n_singular_name(engine, c))).collect();
        types.sort_by(|a, b| a.1.cmp(&b.1));
        let mut record_types: Vec<(String, PhpValue)> = vec![];
        for (class, add_action) in types {
            // getRecordIconCssClass(); no class has a cms_icon URL
            let icon = icon_class(class);
            let html = format!(
                "<span class=\"record-icon {icon} class-{}\"></span><span class=\"title\">{add_action}</span><span class=\"form__field-description\">{}</span>",
                raw2htmlid(class),
                class_description(engine, class)
            );
            record_types.push((class.to_string(), PhpValue::html_fragment(html)));
        }
        // Ensure default record type shows on top
        if let Some(i) = record_types.iter().position(|(c, _)| c == DEFAULT_MODEL_CLASS) {
            let d = record_types.remove(i);
            record_types.insert(0, d);
        }
        PhpValue::assoc(record_types.iter().map(|(k, v)| (k.as_str(), v.clone())).collect())
    }
}

/// DataObject::i18n_classDescription() of a SiteTree class (SiteTree::classDescription() for the base)
fn class_description(engine: &Engine, class: &str) -> String {
    let default = match class {
        "SilverStripe\\ErrorPage\\ErrorPage" => "Custom content for different error cases (e.g. \"Page not found\")",
        "SilverStripe\\CMS\\Model\\RedirectorPage" => "Redirects requests to another location",
        "SilverStripe\\CMS\\Model\\VirtualPage" => "Displays the content of another page",
        _ => "Generic content page",
    };
    engine.t(&format!("{class}.CLASS_DESCRIPTION"), default, &[])
}

/// `(int)$string`
fn php_intval(s: &str) -> i64 {
    let s = s.trim_start();
    let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(s.len(), |(i, _)| i);
    s[..end].parse().unwrap_or(0)
}

/// The SiteTree side of the TreeDropdownField (draft stage)
impl SiteTreeSource {
    /// the tree node of a page: Title and TreeTitle (Hierarchy::getTreeTitle(): MenuTitle ?: Title, escaped)
    fn tree_node(&self, p: &TreePage) -> TreeDropdownNode {
        let (title, menu_title) = cms_main_tree::titles(self.env.store(), p);
        let tree_title = menu_title.filter(|m| !m.is_empty()).or_else(|| title.clone()).unwrap_or_default();
        TreeDropdownNode {
            id: p.id,
            parent_id: p.parent_id,
            class_name: p.class_name.clone(),
            title: title.map(PhpValue::Str).unwrap_or(PhpValue::Null),
            treetitle: PhpValue::Str(raw2xml(&tree_title)),
        }
    }
}

/// The SiteTree side of the parent TreeDropdownField.
pub struct SiteTreeSource {
    /// the request's data store
    pub env: Rc<dyn framework::forms::file_handle_field::StoreHolder>,
    /// The empty title: "(Search or choose …)".
    pub search_or_choose: String,
}

impl TreeDropdownSource for SiteTreeSource {
    fn cache_key(&self) -> PhpValue {
        let q = Query::select().expr_as(Func::max(Expr::col(Alias::new("LastEdited"))), Alias::new("M")).from(Alias::new("SiteTree")).to_owned();
        self.env.store().rows(&q).first().and_then(|r| get_str(r, "M")).map(PhpValue::Str).unwrap_or(PhpValue::Null)
    }

    fn object_for_key(&self, _key_field: &str, _title_field: &str, _label_field: &str, key: &PhpValue) -> Option<TreeDropdownRecord> {
        let id = key.to_php_string().parse::<i64>().ok()?;
        let store = self.env.store();
        let p = cms_main_tree::page(store, id)?;
        let ancestors = cms_main_tree::ancestors(store, &p);
        let n = self.tree_node(&p);
        Some(TreeDropdownRecord {
            id: PhpValue::Int(p.id),
            title: n.title,
            treetitle: n.treetitle,
            ancestor_titles: ancestors.iter().rev().map(|a| cms_main_tree::titles(store, a).0.unwrap_or_default()).collect(),
        })
    }

    fn singleton(&self) -> TreeDropdownNode {
        TreeDropdownNode { id: 0, parent_id: 0, class_name: SITE_TREE.into(), title: PhpValue::Null, treetitle: PhpValue::str("") }
    }

    fn node(&self, id: i64) -> Option<TreeDropdownNode> {
        cms_main_tree::page(self.env.store(), id).map(|p| self.tree_node(&p))
    }

    /// SiteTree.tree_children_method: getChildrenForTree()
    fn children(&self, id: i64) -> Vec<TreeDropdownNode> {
        cms_main_tree::children(self.env.store(), id).iter().map(|p| self.tree_node(p)).collect()
    }

    fn num_children(&self, id: i64) -> usize {
        cms_main_tree::num_children(self.env.store(), id)
    }

    /// CMSMainAddForm's search function: MenuTitle or Title PartialMatch
    fn search_results(&self, _label_field: &str, search: &str) -> Vec<TreeDropdownNode> {
        let like = format!("%{search}%");
        let st = Alias::new("SiteTree");
        let cond = Cond::any()
            .add(Expr::col((st.clone(), Alias::new("MenuTitle"))).like(like.as_str()))
            .add(Expr::col((st, Alias::new("Title"))).like(like.as_str()));
        cms_main_tree::pages_where(self.env.store(), cond.into()).iter().map(|p| self.tree_node(p)).collect()
    }

    fn by_ids(&self, ids: &[i64]) -> Vec<TreeDropdownNode> {
        let cond = Expr::col((Alias::new("SiteTree"), Alias::new("ID"))).is_in(ids.iter().copied());
        cms_main_tree::pages_where(self.env.store(), cond).iter().map(|p| self.tree_node(p)).collect()
    }

    fn search_or_choose_model(&self) -> String {
        self.search_or_choose.clone()
    }

    /// `$child->obj($labelField)`: MenuTitle (getMenuTitle(): the Title without one), Title, else TreeTitle
    fn label(&self, node: &TreeDropdownNode, label_field: &str) -> PhpValue {
        match label_field {
            "MenuTitle" | "Title" => match cms_main_tree::page(self.env.store(), node.id) {
                Some(p) => {
                    let (title, menu_title) = cms_main_tree::titles(self.env.store(), &p);
                    let v = if label_field == "MenuTitle" { menu_title.filter(|m| !m.is_empty()).or(title) } else { title };
                    v.map(PhpValue::Str).unwrap_or(PhpValue::Null)
                }
                None => node.title.clone(),
            },
            _ => node.treetitle.clone(),
        }
    }
}

/// CMSMain::getNewItem("new-$className-$parentID", false): a new record with its title, parent and the next sort
fn get_new_item(store: &DataStore, engine: &Engine, class_name: &str, parent_id: i64) -> DataObject {
    let mut item = DataObject::create(store, class_name);
    item.set_field(
        "Title",
        PhpValue::Str(engine.t("SilverStripe\\Admin\\LeftAndMain.NEW_RECORD", "New {recordtype}", &[("recordtype", i18n_singular_name(engine, class_name))])),
    );
    item.set_field("ClassName", PhpValue::str(class_name));
    item.set_field("ParentID", PhpValue::Str(parent_id.to_string()));
    // getSortField(): SELECT MAX("Sort") FROM "SiteTree" WHERE "ParentID" = ?
    let q = Query::select()
        .expr_as(Func::max(Expr::col(Alias::new("Sort"))), Alias::new("MaxSort"))
        .from(Alias::new(SITE_TREE_TABLE))
        .and_where(Expr::col(Alias::new("ParentID")).eq(parent_id))
        .to_owned();
    let max_sort = store.rows(&q).first().map(|r| framework::orm::get_i64(r, "MaxSort")).unwrap_or(0);
    item.set_field("Sort", PhpValue::Int(max_sort + 1));
    item
}

/// DataObject::singleton(SiteTree)->baseTable() (the draft table)
const SITE_TREE_TABLE: &str = "SiteTree";

/// CMSPageEditController::singleton()->Link()
fn cms_page_edit_controller_link() -> String {
    "admin/pages/edit/".to_string()
}

