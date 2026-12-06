# Silverstripe Rust documentation

Silverstripe Rust is a class-by-class port of Silverstripe CMS 6 and Silverstripe Framework 6 from PHP to Rust.
It runs the same project folder, database, `assets/`, `.ss` templates, JavaScript and YAML configuration as
PHP Silverstripe 6. This documentation follows the structure of the official
[Silverstripe documentation](https://docs.silverstripe.org/en/6/) and only describes what is specific to the
Rust port. Where behaviour is the same as in PHP (and that is the goal everywhere), the pages link to the
official documentation instead of repeating it.

> **Not affiliated with Silverstripe Limited.** This is an independent, experimental port. Do not run it in
> production yet.

## Getting Started

- [Installation](00_Getting_Started/01_Installation.md): create a project with `ss-rust new`, build the
  database, run the server
- [Running an existing PHP project](00_Getting_Started/02_Running_an_existing_PHP_project.md)
- [Environment variables](00_Getting_Started/03_Environment_variables.md)
- [Directory structure](00_Getting_Started/04_Directory_structure.md): where a PHP class lives in Rust
- [Server requirements](00_Getting_Started/05_Server_requirements.md)

## Developer Guides

| guide | |
|---|---|
| [Model and databases](02_Developer_Guides/00_Model/index.md) | DataObject classes in Rust, DataList, relations, versioning |
| [Templates and views](02_Developer_Guides/01_Templates/index.md) | `.ss` templates, the template engine |
| [Controllers](02_Developer_Guides/02_Controllers/index.md) | routing, request and response, page controllers |
| [Forms](02_Developer_Guides/03_Forms/index.md) | form fields, validation, GridField |
| [Configuration](02_Developer_Guides/04_Configuration/index.md) | YAML configuration and the config manifest |
| [Extending](02_Developer_Guides/05_Extending/index.md) | extensions, hooks, the injector, registering modules |
| [Testing](02_Developer_Guides/06_Testing/index.md) | unit tests and the comparison scripts against PHP |
| [Debugging](02_Developer_Guides/07_Debugging/index.md) | logging, debug output, dumping internals |
| [Performance](02_Developer_Guides/08_Performance/index.md) | caching (filesystem, Memcached, Redis), the benchmark |
| [Security](02_Developer_Guides/09_Security/index.md) | members, permissions, authentication, CSRF, sudo mode |
| [Email](02_Developer_Guides/10_Email/index.md) | sending email |
| [Search](02_Developer_Guides/12_Search/index.md) | SearchContext, full-text search |
| [i18n](02_Developer_Guides/13_i18n/index.md) | translations and locales |
| [Files](02_Developer_Guides/14_Files/index.md) | assets, images, the asset store |
| [Customising the admin interface](02_Developer_Guides/15_Customising_the_Admin_Interface/index.md) | LeftAndMain, ModelAdmin, the CMS |
| [Execution pipeline](02_Developer_Guides/16_Execution_Pipeline/index.md) | from the HTTP request to the response |
| [CLI](02_Developer_Guides/17_CLI/index.md) | `ss-rust sake`, build tasks |

## Upgrading

- [Running side by side with PHP](03_Upgrading/01_Running_side_by_side_with_PHP.md)
- [Porting project code from PHP](03_Upgrading/02_Porting_project_code.md)

## Changelogs

- [Changelogs](04_Changelogs/index.md)

## Contributing

- [Development](05_Contributing/01_Development.md): layout, running, the reference PHP project, parallel work
- [Comparing with PHP](05_Contributing/02_Comparing_with_PHP.md): the comparison scripts in `tools/`
- [Documentation](05_Contributing/03_Documentation.md): writing these pages and doc comments, building the docs
- [Roadmap](roadmap/README.md): every PHP class and its state

## API documentation

The API reference is generated from the doc comments in the source with `rustdoc`, grouped by Composer
package like [api.silverstripe.org](https://api.silverstripe.org/6/). See [api/README.md](api/README.md) for how
to build it.
