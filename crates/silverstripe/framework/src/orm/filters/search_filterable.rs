//! `SilverStripe\ORM\Filters\SearchFilterable` (trait) – createSearchFilter() of the lists that filter
//! with search filters (DataList, EagerLoadedList): `Field[:Filter[:modifier…]]`, where a second part
//! that is a modifier of the default filter (`DataListFilter.default`, ExactMatchFilter) is a modifier.

use crate::orm::filters::search_filter::{Filter, Kind};
use crate::php_serialize::PhpValue;

/// `DataListFilter.default`
const DEFAULT: Kind = Kind::ExactMatch;

/// createSearchFilter($filter, $value)
pub fn create_search_filter(filter: &str, value: PhpValue) -> Result<Filter, String> {
    // Field name is always the first component
    let mut field_args: Vec<String> = filter.split(':').map(String::from).collect();
    let field_name = field_args.remove(0);
    // Inspect type of second argument to determine context
    let second_arg = if field_args.is_empty() { None } else { Some(field_args.remove(0)) };
    let mut modifiers = field_args;
    let kind = match second_arg.filter(|s| !s.is_empty() && s != "0") {
        // Use default SearchFilter if none specified. E.g. `->filter(['Name' => $myname])`
        None => DEFAULT,
        // Treat second (and any subsequent) argument as modifiers, using default filter
        Some(second) if DEFAULT.supported_modifiers().contains(&second.to_lowercase().as_str()) => {
            modifiers.insert(0, second);
            DEFAULT
        }
        // Second argument isn't a valid modifier, so assume is filter identifier
        Some(second) => Kind::from_service(&second)
            .ok_or_else(|| format!("SilverStripe\\Core\\Injector\\InjectorNotFoundException: Class DataListFilter.{second} does not exist"))?,
    };
    // Build instance
    Filter::new(kind, &field_name, value, &modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::filters::search_filter::SearchFilter;

    #[test]
    fn second_argument_modifier_or_filter() {
        let f = create_search_filter("Title:not", PhpValue::str("x")).unwrap();
        assert_eq!(f.class(), "SilverStripe\\ORM\\Filters\\ExactMatchFilter");
        assert_eq!(f.get_modifiers(), vec!["not".to_string()]);
        let f = create_search_filter("Title:StartsWith:nocase", PhpValue::str("x")).unwrap();
        assert_eq!(f.class(), "SilverStripe\\ORM\\Filters\\StartsWithFilter");
        assert!(create_search_filter("Title:Nope", PhpValue::str("x")).is_err());
    }
}
