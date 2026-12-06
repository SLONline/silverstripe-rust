# Running side by side with PHP

The Rust and PHP servers can serve the same project folder and database at the same time. This allows a gradual
switch: put the Rust server behind the same reverse proxy, send some URLs (or a share of the traffic) to it, and
compare.

1. **Check the package versions.** Compare the project's `composer.lock` with
   `crates/silverstripe/installer/resources/composer.lock`. Packages that are not in it are not ported.
2. **Check the project code.** List what is in `app/src` and in third-party modules. Every DataObject, page type,
   extension and controller there needs a Rust counterpart before the pages that use it render the same; see
   [Porting project code](02_Porting_project_code.md).
3. **Share sessions.** Set `SS_SESSION_PATH` to PHP's `session.save_path` so a login on one server is valid on the
   other. With Memcached or Redis sessions or caches, point both at the same server.
4. **Build the database once** with either `vendor/bin/sake db:build` or `ss-rust sake db:build`; both produce the
   same schema.
5. **Start the Rust server** with `SS_BASE_PATH` pointing at the project and `LISTEN` on a free port, and route
   traffic to it from the proxy.
6. **Compare.** `compare.sh` in this repository diffs URLs between two servers byte for byte; run it against both
   servers of the project.

Writes from either server are visible to the other immediately, because there is no state outside the database,
`assets/`, sessions and caches.
