#!/bin/zsh
# The SQL queries one request runs on PHP and on Rust, in order (MySQL general_log to a table).
#   tools/query-log.sh <path> [curl arguments…]
# Logs in as SS_DEFAULT_ADMIN (cookie jars in $JARS, default out/jars), then for each server: empty the log,
# send the request, read the Query/Execute statements of other connections than this one. Nothing else may
# query the MySQL server meanwhile. general_log is switched off again at the end.
# OUT=<directory> keeps php.sql / rust.sql (default out/query-log); the summary is the number of statements.
source ${0:A:h}/env.sh
P=$1; shift
JARS=${JARS:-$ROOT/out/jars}; mkdir -p $JARS
OUT=${OUT:-$ROOT/out/query-log}; mkdir -p $OUT
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
login() {
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $JARS/lp
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" --data-urlencode "Password=$4" \
    --data-urlencode "SecurityID=$(tok $JARS/lp)" --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
[[ -s $JARS/ap ]] || login $JARS/ap $PHP_URL "$au" "$ap"
[[ -s $JARS/ar ]] || login $JARS/ar $RS_URL "$au" "$ap"
M=(/usr/local/opt/mysql@8.0/bin/mysql -uroot -proot -N --raw)
$M -e "SET GLOBAL log_output='TABLE'; SET GLOBAL general_log=1" 2>/dev/null
capture() { # $1 name $2 url $3 jar
  # a warm-up request (caches, session), then the measured one
  curl -s -o /dev/null -b $3 -c $3 -H "Host: $PHP_HOST" "$@[4,-1]" "$2$P"
  $M -e "TRUNCATE mysql.general_log" 2>/dev/null
  curl -s -o $OUT/$1.html -b $3 -c $3 -H "Host: $PHP_HOST" "$@[4,-1]" "$2$P"
  $M -e "SELECT REPLACE(REPLACE(argument, '\n', ' '), '\r', ' ') FROM mysql.general_log WHERE command_type IN ('Query','Execute') AND thread_id <> CONNECTION_ID() AND argument NOT LIKE '%general_log%' ORDER BY event_time" 2>/dev/null \
    | sed -E "s/'[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{8}'/'DATETIME'/g" > $OUT/$1.sql
}
capture php $PHP_URL $JARS/ap "$@"
capture rust $RS_URL $JARS/ar "$@"
$M -e "SET GLOBAL general_log=0; TRUNCATE mysql.general_log" 2>/dev/null
echo "php: $(wc -l < $OUT/php.sql) queries, rust: $(wc -l < $OUT/rust.sql) queries ($OUT/{php,rust}.sql)"
