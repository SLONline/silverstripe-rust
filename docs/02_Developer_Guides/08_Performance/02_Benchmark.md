# Performance: Rust vs PHP

Both servers run on the same reference database (the default `silverstripe/installer` 6.3 site) with GET
requests only; the database does not change during the run. Tool: [`oha`](https://github.com/hatoo/oha),
2 s warm-up, then 15 s of measurement per URL and side (`./bench.sh 15 <concurrency> <urls…>`).

## Measurement of 2026-12-05

- Machine: Intel Core i5-1038NG7 (4 cores / 8 threads), macOS, MySQL 8.0.36. No other builds or tests were
  running; at concurrency 16 the measurement itself saturates the machine.
- PHP: nginx + php-cgi (FastCGI), PHP 8.5.3 with opcache.
- Rust: release build of the `ss-rust` server; `compare.sh` reported all 46 reference URLs byte-identical to PHP.

### Concurrency 1

| URL | PHP req/s | Rust req/s | Ratio | PHP p50 | Rust p50 | PHP p99 | Rust p99 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `/` | 10.4 | 136.8 | 13× | 93.3 ms | 7.0 ms | 170.2 ms | 10.8 ms |
| `/about-us` | 10.4 | 126.0 | 12× | 91.2 ms | 7.7 ms | 201.1 ms | 12.3 ms |
| `/contact-us` | 10.9 | 125.5 | 12× | 90.5 ms | 7.8 ms | 107.7 ms | 10.1 ms |
| `/nonexistent` (404) | 9.6 | 91.7 | 10× | 103.1 ms | 10.6 ms | 130.0 ms | 14.4 ms |
| `/admin/` (302) | 33.6 | 1368.5 | 41× | 29.2 ms | 0.7 ms | 44.8 ms | 1.5 ms |

### Concurrency 16

| URL | PHP req/s | Rust req/s | Ratio | PHP p50 | Rust p50 | PHP p99 | Rust p99 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `/` | 44.4 | 457.3 | 10× | 153.5 ms | 23.3 ms | 529.4 ms | 158.4 ms |
| `/about-us` | 46.1 | 592.2 | 13× | 169.8 ms | 25.4 ms | 336.7 ms | 125.9 ms |
| `/contact-us` | 53.7 | 634.1 | 12× | 149.0 ms | 24.6 ms | 190.1 ms | 37.2 ms |
| `/nonexistent` (404) | 41.5 | 417.6 | 10× | 188.6 ms | 20.6 ms | 307.2 ms | 148.1 ms |
| `/admin/` (302) | 114.4 | 6325.3 | 55× | 65.4 ms | 2.1 ms | 119.8 ms | 12.2 ms |

### Memory (RSS after the run)

| | MB |
|---|---:|
| PHP (php-cgi + nginx) | 256.2 |
| Rust server (one process) | 87.6 |

## Summary

On pages Rust serves 10 to 13 times more requests per second than PHP, with a median latency about 10 times
lower, and 40 to 55 times more on the `/admin/` redirect, using about a third of the memory.

`/Security/login` is not compared: after a few requests both sides answer 429 (the login rate limit), so only
the rejection would be measured.
