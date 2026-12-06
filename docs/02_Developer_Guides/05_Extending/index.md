# Extending

## Extensions

PHP extensions (`DataExtension`, `Extension`) become Rust types that implement
`framework::orm::data_object::Extension` (for DataObjects: extra fields and relations, write and delete hooks,
`updateCMSFields` and other `extend()` points) and are registered with
`framework::orm::data_object_schema::register_extension`. A class lists the extensions applied to it in the
`extensions` field of its `ClassSpec`, which corresponds to the `extensions` YAML config. `Versioned`,
`Hierarchy`, `FileLinkTracking` and `SiteTreeLinkTracking` are examples in the source.

## Hooks

The methods a PHP subclass overrides (`onBeforeWrite`, `validate`, getters) are the `DataObjectHooks` trait; see
[Model and databases](../00_Model/index.md).

## Registering a module

Each crate has `register_orm()` (its DataObject classes) and usually `register()` (controllers, admin sections,
tasks, extensions). The binary calls them in module order in `app/src/main.rs`; a new module adds its calls
there.

## The injector

`framework::core::injector` ports `Injector` with its YAML service configuration locator. It is used for the
services the port resolves through the injector (for example cache factories and the mailer transport); a
service that is a fixed Rust type elsewhere cannot be swapped by `Injector` YAML.

Official counterpart: [Extending](https://docs.silverstripe.org/en/6/developer_guides/extending/).
