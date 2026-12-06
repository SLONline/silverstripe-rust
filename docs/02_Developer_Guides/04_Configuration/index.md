# Configuration

YAML configuration is read from the project and every module exactly as in PHP: `silverstripe/config` is ported to
`crates/silverstripe/config` (the YAML transformer with `Before`/`After` ordering and `Only`/`Except` rules), and
the config manifest of the framework to `framework::core::config`. Values are read with
`Config::for_class("SilverStripe\\CMS\\Controllers\\CMSMain").get_int("page_length")` and similar accessors.

Not every setting goes through the config manifest. Settings that the port reads with `Config` follow YAML
in `app/_config` exactly as in PHP (for example `CMSMain.page_length`, `LeftAndMain` menu settings, cache and
mailer services). The schema of a DataObject class (`db`, `has_one`, …, `owns`, `default_sort`, `indexes`) is
compiled into its `ClassSpec` and `DataObjectHooks` instead, so YAML that changes those for a ported class has no
effect on the Rust server; see [Model and databases](../00_Model/index.md).

Official counterpart: [Configuration](https://docs.silverstripe.org/en/6/developer_guides/configuration/).

`.env` variables are described in [Environment variables](../../00_Getting_Started/03_Environment_variables.md).
