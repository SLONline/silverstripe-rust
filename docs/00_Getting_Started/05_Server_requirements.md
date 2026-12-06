# Server requirements

| | |
|---|---|
| Rust | stable, edition 2024 (to build `ss-rust`) |
| Database | MySQL 8 or MariaDB; the same database a PHP Silverstripe 6 site would use |
| Operating system | macOS and Linux are tested; anything Rust and MySQL run on should work |
| Web server | none needed: `ss-rust` serves `public/` and the pages itself; a reverse proxy (nginx, Caddy) in front of it is recommended for TLS |
| PHP, Composer | not needed to run a site; only for the comparison scripts in `tools/` |
| Optional | Memcached or Redis for the in-memory cache, an SMTP server for email |

Image manipulation (resampling, thumbnails) is done in Rust with the `image` crate. It writes variants under
the same file names as PHP's Intervention Image with GD, so `public/assets` can be shared; the pixels are close
to GD's output but not byte-identical (`tools/image-compare.sh` reports the difference).

Official counterpart: [Server requirements](https://docs.silverstripe.org/en/6/getting_started/server_requirements/).
