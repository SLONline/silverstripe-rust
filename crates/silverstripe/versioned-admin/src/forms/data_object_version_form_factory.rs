//! `SilverStripe\VersionedAdmin\Forms\DataObjectVersionFormFactory` – the readonly form of a version of a record

use std::rc::Rc;

use admin::left_and_main::EditFormRecord;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken, MERGE_AS_INTERNAL_VALUE};
use framework::forms::form_field::FieldRc;
use framework::view::render::Renderer;

const GRID_FIELD: &str = "SilverStripe\\Forms\\GridField\\GridField";
const HISTORY_VIEWER_FIELD: &str = "SilverStripe\\VersionedAdmin\\Forms\\HistoryViewerField";
const TAB: &str = "SilverStripe\\Forms\\Tab";

/// `$field->getContainerFieldList()->remove($field)` for the fields matching `pred` (collected first, as
/// recursiveWalk() walks a copy of the lists)
fn remove_matching(fields: &FieldList, pred: &dyn Fn(&FieldRc) -> bool) {
    let mut found = vec![];
    fields.recursive_walk(&mut |f| {
        if pred(f) {
            found.push(f.clone());
        }
    });
    for f in found {
        let container = f.borrow().base().container_field_list.as_ref().and_then(FieldList::upgrade);
        if let Some(list) = container {
            list.remove(&f);
        }
    }
}

/// getFormFields(): getCMSFields() without HistoryViewerFields (and the tabs they leave empty), the right
/// titles of MetaDescription and ExtraMeta, and GridFields
fn get_form_fields(record: &dyn EditFormRecord, r: &Renderer) -> FieldList {
    let fields = record.get_cms_fields(r);
    // removeHistoryViewerFields()
    remove_matching(&fields, &|f| f.borrow().is_a(HISTORY_VIEWER_FIELD));
    remove_matching(&fields, &|f| {
        let b = f.borrow();
        b.is_a(TAB) && b.as_composite().is_some_and(|c| c.children.count() == 0)
    });
    // removeSelectedRightTitles()
    for name in ["MetaDescription", "ExtraMeta"] {
        if let Some(field) = fields.data_field_by_name(name) {
            field.borrow_mut().base_mut().right_title = Some(String::new());
        }
    }
    // removeGridFields()
    remove_matching(&fields, &|f| f.borrow().is_a(GRID_FIELD));
    fields
}

/// getForm($controller, $name, ['Record' => $record]) of the history type (readonly). `controller_link` is
/// the controller's Link(), `extra` the URL parts of its LeftAndMainFormRequestHandler
pub fn get_form(record: &dyn EditFormRecord, name: &str, controller_link: &str, extra: Vec<String>, security_id: &str, r: &Renderer) -> Rc<Form> {
    let fields = get_form_fields(record, r);
    let form = Form::new(&[], name, Some(fields), Some(FieldList::new(vec![])), None, Some(SecurityToken { name: "SecurityID".into(), value: security_id.to_string() }));
    form.set_controller_link(Some(controller_link));
    // Populate form from record, readonly for the history type
    form.load_data_from(&record.load_data(), MERGE_AS_INTERNAL_VALUE, &[]);
    form.make_readonly();
    form.add_extra_class("form--fill-height form--no-dividers");
    form.set_request_handler_extra(extra);
    form
}
