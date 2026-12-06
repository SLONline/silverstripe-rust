# Customising the admin interface

The CMS back end is the original React and jQuery client of `silverstripe/admin`, served unchanged from
`vendor/*/client/dist`. The Rust side renders the same HTML, form schema JSON and PJAX fragments the client
expects:

| PHP package | crate | contents |
|---|---|---|
| `silverstripe/admin` | `crates/silverstripe/admin` | `LeftAndMain`, `CMSMenu`, `ModelAdmin`, `SecurityAdmin`, `SingleRecordAdmin`, form schema, sudo mode |
| `silverstripe/cms` | `crates/silverstripe/cms` | `CMSMain` (Pages section), site tree, batch actions, page history |
| `silverstripe/asset-admin` | `crates/silverstripe/asset-admin` | Files section |
| `silverstripe/versioned-admin` | `crates/silverstripe/versioned-admin` | history viewer, archive admin |
| `silverstripe/reports` | `crates/silverstripe/reports` | Reports section |
| `silverstripe/siteconfig` | `crates/silverstripe/siteconfig` | Settings section |

A new admin section (a `ModelAdmin` for project DataObjects) is a Rust type registered with
`admin::admin_controller::register` in the module's `register()`, as the ported sections are.

Official counterpart: [Customising the admin interface](https://docs.silverstripe.org/en/6/developer_guides/customising_the_admin_interface/).

Comparison scripts: `tools/admin-compare.sh`, `tools/cms-compare.sh` and the `tools/cms-*` flows.
