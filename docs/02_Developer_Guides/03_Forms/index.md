# Forms

`framework::forms` ports `Form`, `FieldList`, every form field of the framework (`TextField`, `DropdownField`,
`TreeDropdownField`, `HTMLEditorField`, …), validators, `FormScaffolder`, form schema (React forms of the admin)
and `GridField` with its components (`framework::forms::grid_field`). The generated HTML is the same as PHP's,
including IDs, classes, `SecurityID` tokens and form state, so the original JavaScript works.

Official counterpart: [Forms](https://docs.silverstripe.org/en/6/developer_guides/forms/).

Comparison scripts: `tools/forms-compare.sh`, `tools/scaffolder-compare.sh`, `tools/admin-compare.sh`.
