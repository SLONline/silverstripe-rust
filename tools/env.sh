# Shared settings for tools/*.sh: ports and DB by worktree slot (.wt.env in the repo root),
# otherwise the main checkout (PHP :8082, Rust :8083, DB ss_rust_test).
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)
[ -f $ROOT/.wt.env ] && source $ROOT/.wt.env
PHP_PORT=${PHP_PORT:-8082}
RS_PORT=${RS_PORT:-8083}
TEST_DB=${TEST_DB:-ss_rust_test}
# DB copies for tools/orm-compare.sh: separate for each slot so that parallel runs do not overwrite each other
ORM_DB=ss_rust_orm${TEST_DB#ss_rust}
# local SMTP capture of e-mails (tools/mail-sink.py): PHP and Rust separately, nothing goes out
MAIL_PHP_PORT=$((PHP_PORT+5))
MAIL_RS_PORT=$((PHP_PORT+6))
MAIL_DIR=$ROOT/out/mail
PHP_URL=http://127.0.0.1:$PHP_PORT
RS_URL=http://127.0.0.1:$RS_PORT
PHP_HOST=127.0.0.1:$PHP_PORT
# PHP reference environment; the defaults are for macOS with MAMP PRO, override them in the environment
PHPDIR=${PHPDIR:-/Applications/MAMP/bin/php/php8.5.3/bin}
INI=${INI:-"/Library/Application Support/appsolute/MAMP PRO/conf/php8.5.3.ini"}
# session.save_path of that PHP, so the Rust server shares sessions with it
export SS_SESSION_PATH=${SS_SESSION_PATH:-/Applications/MAMP/tmp/php}
MYSQL=("$(cd "$(dirname "${BASH_SOURCE[0]:-${(%):-%x}}")" && pwd)/mysql-locked.sh" -uroot -proot)
MYSQLDUMP=(/usr/local/opt/mysql@8.0/bin/mysqldump -uroot -proot)
# ss-php and php-server sit next to the checkout (or next to the worktree directory ../ss-rust-wt/<slot>)
_SIBLINGS=$(cd "$ROOT/.." && pwd); [ -d "$_SIBLINGS/ss-php" ] || _SIBLINGS=$(cd "$ROOT/../.." && pwd)
export SS_PHP=${SS_PHP:-$_SIBLINGS/ss-php}
PHP_SERVER=${PHP_SERVER:-$_SIBLINGS/php-server}
