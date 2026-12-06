# Templates and views

`.ss` templates are used unchanged. The template parser and engine of `silverstripe/template-engine` are ported
to `crates/silverstripe/template-engine` (`SSTemplateEngine`) and the view layer of the framework to
`framework::view` (`SSViewer`, `ViewLayerData`, `Requirements`, shortcodes, `DBField` casting). Templates are
looked up in the same order as in PHP: themes, then modules, by class ancestry
(`Page` → `SiteTree` → …, and `Layout/` templates for pages).

Everything in the official [Templates and views](https://docs.silverstripe.org/en/6/developer_guides/templates/)
guide applies: `$Variables`, `<% if %>`, `<% loop %>`, `<% with %>`, `<% include %>`, `<% require %>`,
`<% base_tag %>`, translations with `<%t %>`, casting (`$Title.XML`, `$Date.Nice`) and template globals.

What a template can call on a record is resolved like PHP's `ModelData`: a database field, a casted field, a
relation, a `get<Name>()` getter (`DataObjectHooks::getter`) or a method of an extension.

## Differences

- The theme list (`SSViewer.themes`) is fixed to the installer's `app/_config/theme.yml` (`$public`,
  `startup-theme`, `$default`). Templates in `themes/startup-theme/templates` can be edited; a different theme
  name in `theme.yml` has no effect yet.
- Compiled templates are kept in memory instead of `TEMP_PATH/.cache*` files; `?flush` drops them, as in PHP.

The comparison scripts `tools/template-compare.sh` and `tools/ssviewer-compare.sh` run template cases through
both engines.
