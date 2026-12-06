# Debugging

- **Errors.** Uncaught errors are rendered like PHP's `SilverStripe\Logging` setup (`framework::logging`): in `dev`
  with the message, source and trace (`DetailedErrorFormatter`), otherwise with the friendly error page
  (`ErrorPage` content when it exists). The CLI always prints the details.
- **SQL.** `SS_RUST_DEBUG_SQL=1` prints every prepared query and its parameters to stderr. `?showqueries=1` works
  in `dev` as in PHP.
- **Debug output.** `framework::dev::debug` ports `Debug::message()`, `Debug::show()` and `Debug::dump()`.
- **Logs.** The server writes to stdout and stderr; redirect them to a file or a process supervisor.

Official counterpart: [Debugging](https://docs.silverstripe.org/en/6/developer_guides/debugging/).
