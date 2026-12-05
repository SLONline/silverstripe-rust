#!/bin/bash
# Compare Dev\YamlFixture/FixtureFactory/FixtureBlueprint: PHP tools/fixture-php.php vs `ss-rust fixture-load`
# on two copies of the test DB (ss_rust_fx_php, ss_rust_fx_rs): fixture IDs and written rows.
FILE=${1:-tools/fixture-cases.yml}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
FILE=$(cd "$(dirname "$FILE")" && pwd)/$(basename "$FILE")
BIN=${SS_RUST_BIN:-./target/release/ss-rust}
MYSQL="/usr/local/opt/mysql@8.0/bin/mysql -uroot -proot"
TMP=$(mktemp -d)
/usr/local/opt/mysql@8.0/bin/mysqldump -uroot -proot $TEST_DB > $TMP/base.sql 2>/dev/null
for d in ss_rust_fx_php ss_rust_fx_rs; do
  $MYSQL -e "CREATE DATABASE IF NOT EXISTS $d" 2>/dev/null
  $MYSQL $d < $TMP/base.sql 2>/dev/null
done
SS_DATABASE_NAME=ss_rust_fx_php "$PHPBIN" -c "$INI" tools/fixture-php.php "$SS_PHP" "$FILE" > $TMP/php.txt 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=ss_rust_fx_rs $BIN fixture-load "$FILE" > $TMP/rs.txt 2>&1
diff $TMP/php.txt $TMP/rs.txt && echo "fixture IDs: OK"
# the rows of every table that changed (Created/LastEdited of the run differ by the clock)
for t in $($MYSQL -N -e "select table_name from information_schema.tables where table_schema='$TEST_DB'" 2>/dev/null); do
  for d in php rs; do
    $MYSQL -N ss_rust_fx_$d -e "select * from \`$t\` order by 1" 2>/dev/null | sed -E -e 's/20[0-9]{2}-[0-9]{2}-[0-9]{2} [0-9:]{8}/NOW/g' -e 's/[$]2y[$]10[$][^[:space:]]*/HASH/g' -e 's/10[$][0-9a-f]{22}/SALT/g' > $TMP/$t.$d
  done
  diff -q $TMP/$t.php $TMP/$t.rs > /dev/null || { echo "DIFF $t"; diff $TMP/$t.php $TMP/$t.rs | head -10; }
done
echo "done ($TMP)"
