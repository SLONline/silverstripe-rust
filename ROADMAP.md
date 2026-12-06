# Roadmap: Silverstripe 6 → Rust

A 1:1 port of Silverstripe 6 to Rust: the same database, assets, `.ss` templates and JavaScript. The split into
modules and classes, and their logic, follow PHP. `[x]` = done and verified against PHP, `[~]` = in progress,
`[ ]` = missing.

**Per-class list:** [docs/roadmap/](docs/roadmap/README.md). Each package has a file with all of its PHP classes,
their public methods and the target `.rs` file (`python3 tools/roadmap-gen.py` regenerates it and keeps the
states). This file tracks features and the order of work.

Verification: `tools/test-all.sh` (everything), `compare.sh` (anonymous), `tools/login-flow.sh` (login),
`tools/session-compare.sh` (logged in, live and draft), `tools/sc-compare.sh` (shortcodes, HTMLValue),
`tools/image-compare.sh` and `tools/assets-flow.sh` (images, protected files), `cargo test`, `bench.sh` (performance).

## Structure rules

1. **Package = crate.** `vendor/<vendor>/<package>` → `crates/<vendor>/<package>` (package name
   `silverstripe-<package>`, a short name in code, e.g. `framework`, `template_engine`). Order and dependencies
   follow `composer.json`.
2. **Class = struct in a file of the same name.** `src/Control/HTTPRequest.php` → `src/control/http_request.rs`,
   struct `HTTPRequest` with the same methods in snake_case (`getURL` → `get_url`). The target is in docs/roadmap.
3. **Inheritance** through composition of the parent (`Page { site_tree: SiteTree }`) and traits for shared
   behaviour; **interface** = trait; **extension** = trait with the same hooks (`onBeforeHTTPError`, `updateLink`…),
   registered at startup in `app/src/main.rs` (in place of Injector/Extension config).
4. **Circular PHP dependencies** (framework ↔ template-engine ↔ assets, cms ↔ errorpage) are not allowed in Rust:
   the lower crate defines a trait (like the PHP `TemplateEngine` interface) and the higher one implements and
   registers it.
5. **Third-party PHP libraries** (symfony, guzzle, intervention, flysystem…) are replaced by Rust crates; they are
   ported 1:1 only where the output must match byte for byte (masterminds/html5 with the libxml serializer,
   egulias/email-validator, symfony/cache…).
6. Method logic is ported from PHP line by line; the doc comment above a function names the PHP method
   (`/// SiteTree::canView()`).

Where the code still differs from these rules (fixed when the package is revisited):
- several classes in one file (e.g. `cms/src/view.rs`, `framework/src/security/mod.rs`, `framework/src/forms/legacy.rs`);
- DBField types live in `framework/src/view/dbfield.rs` and `view/field_type/*.rs` (the template side) instead of
  `orm/field_type/*.rs`.

## 0. Foundation (app/)

- [x] `.env`, MySQL connection pool, axum/tokio server
- [x] Static files from `public/`, dotfiles denied (`.protected`, `.htaccess`)
- [x] Comparison scripts and benchmark (compare.sh, bench.sh)
- [x] Cargo workspace mirroring `vendor/`, binary in `app/`
- [x] Installer `ss-rust new` (the counterpart of `composer create-project silverstripe/installer`)
- [x] CLI `sake` (`db:build`, tasks)
- [ ] Manifest of project page types (instead of the fixed list in the binary)
- [ ] Deployment (systemd/docker, nginx in front of the Rust server)

## 1. masterminds/html5

- [x] HTML5 parser (port of masterminds/html5) and libxml serializer, HTMLValue

## 2. silverstripe/framework

### Control
- [x] Director/routing, normaliseTrailingSlash, join_links, absolute URLs
- [x] HTTPResponse headers (etag, cache-control, vary), 301/302/404
- [x] HTTPRequest (method, POST body, cookies, IP, headers)
- [x] Session shared with PHP (`sess_*` files, PHP serialize format, id regeneration, destroy)
- [x] Cookies (several Set-Cookie headers, force_expiry)
- [x] RateLimit for /Security, private cache with a session, no-store with `?stage=Stage`
- [x] Email (Mailer) for "lost password": symfony/mime multipart + QP, MAILER_DSN `smtp://` and `null://`
- [ ] Middleware: CanonicalURL (https/www), FlushMiddleware

### ORM
- [x] Reading SiteTree and subclasses, ErrorPage, RedirectorPage, VirtualPage, SiteConfig, File
- [x] Generic DataObject: class registry (`ClassSpec`, DataObjectSchema), `write()` 1:1 (validate → onBeforeWrite →
  writeBaseRecord → writeManipulation → Database::manipulate), `delete()` (onBeforeDelete, cascade_deletes), change
  tracking CHANGE_STRICT/VALUE (tools/orm-compare.sh)
- [x] Group, Permission, PermissionRole
- [x] DataList, SQLSelect, DataQuery, SearchContext, search filters, many_many and many_many through
- [x] Versioned writes: `Version`, `{table}_Versions`, `{table}_Live`, stage-aware DataList
- [x] Schema and `db:build` (creating and altering tables as DataObjectSchema does)
- [~] Hierarchy (allowed_children config and some tree methods are missing)

### Security
- [x] canView (Anyone, LoggedInUsers, OnlyTheseUsers/Members, Inherit, SiteConfig, ADMIN/SITETREE_VIEW_ALL)
- [x] Login: /Security/login (login-forms template), bcrypt passwords, default admin from `.env`
- [x] LoginAttempt, FailedLoginCount, account lockout, LoginSession (session-manager)
- [x] Logout with SecurityID and the confirmation form
- [x] Groups (including parents), permission codes and roles
- [x] "Remember me" (RememberLoginHash, `alc_enc`/`alc_device` cookies)
- [x] Lost password, change password, password expiry (tools/security-flow.sh: 0 differences)
- [x] BasicAuth, sudo mode
- [ ] MFA (if the module is added)

### Forms
- [x] Form, FormField and the field classes (TextField, TextareaField, EmailField, PasswordField, HiddenField,
  CheckboxField, DropdownField, OptionsetField, NumericField, DateField, DatetimeField, TimeField, CurrencyField,
  CheckboxSetField, ListboxField, ConfirmedPasswordField, FieldGroup, CompositeField, TabSet…)
- [x] SecurityToken (CSRF), form messages in the session
- [x] Validators: RequiredFieldsValidator, CompositeValidator, FieldValidator classes
- [x] FormSchema (getSchema, getState, getErrors, getMultipartSchema)
- [x] FormRequestHandler (submission, CSRF, validation, ajax responses)
- [x] Readonly/disabled transformations
- [x] HTMLEditorField, HTMLEditorSanitiser, TinyMCEConfig
- [x] TreeDropdownField, SelectionGroup, GridField and its components
- [x] `tools/forms-compare.sh`: all cases match PHP
- [ ] Localised input for NumericField/DateField

### View (SSViewer, ThemeResourceLoader, i18n, DBField)
- [x] ThemeResourceLoader (themes, `$default`), Layout/Includes
- [x] Template selection by record and controller class
- [x] i18n: `i18n.default_locale`, `lang/<locale>.yml` with fallbacks, plurals, ICU date data per locale
- [x] DBField types and their template methods (DBString, DBText, DBVarchar, DBHTMLText, DBInt, DBDate, DBDatetime,
  DBBoolean, DBCurrency, DBDecimal, DBFloat, DBPercentage, DBEnum, DBTime, DBMoney, DBLocale, DBMultiEnum…),
  verified against PHP output
- [x] URLSegmentFilter and Transliterator
- [x] Requirements, SimpleResourceURLGenerator
- [x] ShortcodeParser

## 3. silverstripe/template-engine

- [x] `.ss` parser (text byte for byte), `$Var`, `{$Var}`, methods with arguments, `.RAW/.XML/.ATT/.JS`
- [x] `<% if %>`, `<% loop %>`, `<% with %>`, `$Up`/`$Top`, iterator variables
- [x] `<% include %>` with arguments, `<% require %>`
- [x] `<% base_tag %>`, rewriteHashLinks, `<%t %>` translations
- [x] `<% cached %>` / `<% uncached %>` with PHP-compatible keys
- [x] Classes as in PHP: BasicIteratorSupport, ScopeManager, SSTemplateParser, TemplateParser,
  TemplateIteratorProvider, SSTemplateParseException

## 4. silverstripe/versioned

- [x] Live stage, `?stage=Stage` for logged-in users, SilverStripeNavigator
- [x] Version writes: writeToStage, publishSingle, doUnpublish, doArchive, copyVersionToStage
- [x] publishRecursive through ChangeSet/ChangeSetItem
- [ ] rollback, getAtVersion, archive view (`?archiveDate=`)

## 5. silverstripe/assets

- [x] File/Image, `/assets/…` URLs, `[file_link]` and `[image]` shortcodes
- [x] Image manipulations (Fill, Pad, Scale*, Crop*, Quality…) with the same variant names and HTML as PHP; GD
  resampling ported (JPEG bytes differ because the encoder differs, dimensions always match)
- [x] Protected files (`.protected`, ProtectedFileController, grants in the shared session)
- [x] File/Folder writes: FileNameFilter, unique names, updateFilesystem, AssetControlExtension
- [ ] Upload in the CMS (Files section)

## 6. silverstripe/siteconfig

- [x] The whole package 1:1: SiteConfig, SiteConfigLeftAndMain, SiteConfigPagePermissions

## 7. silverstripe/cms

- [x] RootURLController, ModelAsController, nested URLs, `/home` redirect
- [x] Menu, Children, Breadcrumbs, LinkingMode, Metatags
- [x] RedirectorPage, VirtualPage, OldPageRedirector, `[sitetree_link]`
- [x] SiteTree writes: Sort, URLSegment, link tracking, dependent pages
- [x] ErrorPage publishing writes the static `error-{code}.html`
- [ ] Search (SearchForm / Results)
- [ ] Custom page types of a project (extensibility from `app/`)
- [ ] `[embed]` cache flush

## 8. silverstripe/errorpage

- [x] The whole package 1:1: ErrorPage, ErrorPageController, ErrorPageControllerExtension, ErrorPageErrorFormatter,
  ErrorPageFileExtension

## 9. Admin modules

- [x] CMS shell /admin: AdminRootController, LeftAndMain, CMSMenu, client config, `/admin/schema`, CMS_ACCESS permissions
- [x] Pages: tree, EditForm save/publish/unpublish/archive, batch actions, revert and restore, add page
- [x] History viewer (versioned-admin): version list, revert, version and compare forms
- [x] Files (asset-admin): browsing, file and folder forms, save/publish/delete, folders, move
- [x] Security admin: members, groups, roles, sudo mode, GridField actions, CSV import, My Profile
- [x] Settings (siteconfig), reports
- [x] htmleditor-tinymce, session-manager, login-forms, mimevalidator: whole packages 1:1
- [ ] Files: upload and the remaining forms (insert, editorLink, search)
- [ ] Login session list in the member form (SessionManagerField)

## 10. Performance and operations

- [x] Benchmark against PHP (req/s, latency, memory): [docs/02_Developer_Guides/08_Performance/02_Benchmark.md](docs/02_Developer_Guides/08_Performance/02_Benchmark.md)
- [ ] Deployment guide
