# Search

`framework::search` ports `SearchContext` and `BasicSearchContext` (the search forms of `ModelAdmin` and
`GridField`, with all search filters of `framework::orm::filters`) and `FulltextSearchable` (`SS_FULLTEXT_SEARCHABLE`
or `FulltextSearchable::enable()` in PHP), including the CMS `SearchForm` and `$SearchForm` in templates.

Official counterpart: [Search](https://docs.silverstripe.org/en/6/developer_guides/search/).

Comparison scripts: `tools/search-compare.sh`, `tools/filters-compare.sh`.
