//! `SilverStripe\VersionedAdmin\Forms\DiffTransformation` – turns the fields of a form into DiffFields

use framework::forms::composite_field;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::{casted_copy, rc, FieldRc};
use framework::forms::literal_field::LiteralField;

use super::diff_field::DiffField;

/// DiffTransformation::transform($field)
pub fn transform(field: &FieldRc) -> FieldRc {
    let (is_composite, has_data, name, token_name) = {
        let f = field.borrow();
        let token_name = f.base().get_form().and_then(|form| form.get_security_token()).map(|t| t.name);
        (f.as_composite().is_some(), f.has_data(), f.get_name(), token_name)
    };
    if is_composite {
        // There isn't an interface for child fields so this is unfortunately just a best guess.
        let kids = field.borrow().as_composite().map(|c| c.children.items()).unwrap_or_default();
        let new_kids = FieldList::new(kids.iter().map(transform).collect());
        let new_field = field.borrow().clone_field();
        // setChildren(): a TabSet becomes the TabSet of its tabs
        for kid in new_kids.items() {
            new_field.borrow().before_insert_child(&kid);
        }
        composite_field::set_children(&new_field, new_kids);
        return new_field;
    }
    if !has_data {
        // No data; no value.
        return field.borrow().clone_field();
    }
    // Do not compare generated security data
    if token_name.is_some_and(|t| !t.is_empty() && t == name) {
        return rc(LiteralField::new(&name, ""));
    }
    // no field implements performDiffTransformation(): FormField::castedCopy(DiffField::class)
    let diff_field = casted_copy(field.borrow().as_dyn(), rc(DiffField::new(&name)));
    {
        let mut d = diff_field.borrow_mut();
        d.base_mut().add_extra_class("history-viewer__version-detail-diff");
        if let Some(d) = d.downcast_mut::<DiffField>() {
            d.set_comparison_field(field.clone());
        }
    }
    diff_field
}
