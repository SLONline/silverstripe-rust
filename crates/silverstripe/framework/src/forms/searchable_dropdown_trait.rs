//! `SilverStripe\Forms\SearchableDropdownTrait` – the shared logic of SearchableDropdownField and
//! SearchableMultiDropdownField (the fields hold the trait's properties themselves; the source DataList is a
//! [`SearchableDropdownSource`]).

pub use super::searchable_multi_dropdown_field::{PlaceholderTexts, SearchableDropdownSource};
use crate::php_serialize::PhpValue;

/// `(int)$value`
pub fn php_intval(v: &PhpValue) -> i64 {
    match v {
        PhpValue::Int(i) => *i,
        PhpValue::Bool(b) => *b as i64,
        PhpValue::Float(f) => *f as i64,
        _ => {
            let s = v.to_php_string();
            let s = s.trim_start();
            let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(s.len(), |(i, _)| i);
            s[..end].parse().unwrap_or(0)
        }
    }
}

/// SearchableDropdownTrait::getValueArray() of `$this->getFormattedValue()` (a list or record value is given as
/// its IDs)
pub fn get_value_array(value: &PhpValue) -> Vec<i64> {
    if !value.truthy() {
        return vec![];
    }
    if value.is_array() {
        // FormBuilder value of a non-multi field: ['label' => …, 'value' => …]
        if let Some(v) = value.get("value") {
            let v = php_intval(v);
            return if v != 0 { vec![v] } else { vec![] };
        }
        let items = value.values();
        // FormBuilder value of a multi field: [['label' => …, 'value' => …], …]
        if items.first().is_some_and(|f| f.is_array() && f.has_key("value")) {
            return items.iter().map(|i| i.get("value").map(php_intval).unwrap_or(0)).filter(|v| *v != 0).collect();
        }
        // Page EditForm values: ['10', '15']
        return items.iter().filter(|v| v.truthy()).map(php_intval).collect();
    }
    let s = value.to_php_string();
    if matches!(value, PhpValue::Str(_) | PhpValue::Int(_)) && !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && php_intval(value) != 0 {
        return vec![php_intval(value)];
    }
    vec![]
}

/// SearchableDropdownTrait::getOptionsForSchema($onlySelected): `[value, label, selected]`, after the empty option
/// (`empty_label`: getPlaceholder() of a field with getHasEmptyDefault()) when not only the selected ones
pub fn get_options_for_schema(
    source: Option<&dyn SearchableDropdownSource>,
    label_field: &str,
    values: &[i64],
    empty_label: Option<String>,
    only_selected: bool,
) -> Vec<PhpValue> {
    let Some(source) = source else { return vec![] };
    let selected: Vec<(i64, PhpValue)> = if values.is_empty() { vec![] } else { source.by_ids(values, label_field) };
    let selected_ids: Vec<i64> = selected.iter().map(|(id, _)| *id).collect();
    let mut options = vec![];
    if !only_selected {
        if let Some(label) = empty_label {
            options.push(PhpValue::assoc(vec![
                ("value", PhpValue::Int(0)),
                ("label", PhpValue::Str(label)),
                ("selected", PhpValue::Bool(selected.is_empty())),
            ]));
        }
    }
    let items = if only_selected { selected } else { source.items(label_field) };
    options.extend(items.into_iter().map(|(id, label)| {
        PhpValue::assoc(vec![("value", PhpValue::Int(id)), ("label", label), ("selected", PhpValue::Bool(selected_ids.contains(&id)))])
    }));
    options
}

/// SearchableDropdownTrait::dataValue(): the first ID of a has_one (`…ID`) field, else the IDs
pub fn data_value(name: &str, ids: Vec<i64>) -> PhpValue {
    if name.ends_with("ID") {
        return PhpValue::Int(ids.first().copied().unwrap_or(0));
    }
    PhpValue::list(ids.into_iter().map(PhpValue::Int).collect())
}
