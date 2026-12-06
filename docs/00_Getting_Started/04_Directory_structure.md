# Directory structure

## A project

A project created by `ss-rust new` is an ordinary Silverstripe 6 Composer project, the same as one created by
`composer create-project silverstripe/installer`:

```text
my-app/
  .env                 database credentials, environment type, default admin
  app/_config/         the project's YAML configuration (read by Rust)
  app/src/             the project's PHP classes (not executed by Rust, see below)
  public/              the web root: assets/, _resources/ (module client files), index.php
  themes/              themes (templates, CSS, JS), used by Rust as they are
  vendor/              the original Silverstripe packages: templates, client files, YAML, language files
  composer.json/.lock
```

Rust reads templates, YAML, language files and client files from `vendor/` and `themes/` exactly where PHP
reads them, so they are never copied or converted. Only the PHP code is replaced by the compiled `ss-rust`
binary. See the official
[directory structure](https://docs.silverstripe.org/en/6/getting_started/directory_structure/) page for the
meaning of each folder.

## This repository

```text
app/                       the ss-rust binary: HTTP server, sake, installer, the project's Page class
crates/<vendor>/<package>/ one crate per ported Composer package
docs/                      this documentation; docs/roadmap lists every PHP class and its state
tools/                     comparison scripts that run the same input through PHP and Rust
```

## From a PHP class to a Rust file

Every Composer package `vendor/<vendor>/<package>` is a crate `crates/<vendor>/<package>`, and every PHP class
is a Rust file whose path follows the namespace in snake_case:

| PHP | Rust |
|---|---|
| package `silverstripe/framework` | crate `silverstripe-framework` in `crates/silverstripe/framework`, imported as `framework` |
| `SilverStripe\ORM\DataList` | `crates/silverstripe/framework/src/orm/data_list.rs`, `framework::orm::data_list::DataList` |
| `SilverStripe\Control\HTTPRequest` | `crates/silverstripe/framework/src/control/http_request.rs` |
| `SilverStripe\CMS\Model\SiteTree` | `crates/silverstripe/cms/src/model/site_tree.rs`, `cms::model::site_tree` |
| method `getURL()` | `get_url()` |
| class constant / static config | `const` or a function returning the config value |

Each file starts with a doc comment naming its PHP class, and each ported method names its PHP method, so the
[API documentation](../api/README.md) can be read side by side with
[api.silverstripe.org](https://api.silverstripe.org/6/). The state of every class is in the
[roadmap](../roadmap/README.md).
