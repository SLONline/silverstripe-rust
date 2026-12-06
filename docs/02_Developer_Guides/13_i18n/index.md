# i18n

`framework::i18n` ports `i18n` with the YAML language files of every module (`lang/*.yml`), plural forms,
`_t()` with injection, `<%t %>` in templates and the locale data of PHP's `intl` (date and number formats).
The CMS and admin JavaScript translations (`client/lang`) are served unchanged.

`ss-rust sake tasks:i18nTextCollectorTask` collects the translatable strings like the PHP task; set
`SS_RUST_I18N_SAVE_PATH` to write them somewhere other than the module folders.

Official counterpart: [i18n](https://docs.silverstripe.org/en/6/developer_guides/i18n/).
