#!/bin/bash
# dev/build (sake db:build) PHP vs Rust: command output, schema (SHOW CREATE TABLE) and data.
# Scenarios: fresh  – the database does not exist (Creating database, all tables, default records)
#           again  – a second build on a finished DB (nothing changes, record counts)
#           schema – fresh with --no-populate (tables only)
#           existing – build on a copy of $TEST_DB (data from seeds: record counts, enum values, nothing new)
#           alter  – copy of $TEST_DB with a modified schema (column type, missing index/column/table,
#                    different index, empty table without fields): changed/created/obsolete messages
#           cross  – PHP builds the DB, Rust rebuilds it (and vice versa): the second build must not change anything
# Each side gets the same DB name ($TEST_DB_build) so that the header matches too.
# Assets go to isolated directories (out/dbbuild/{php,rs}-assets), never to ss-php/public/assets.
source "$(dirname "$0")/env.sh"
SS_PHP=${SS_PHP:-$(cd "$ROOT/../.." && pwd)/ss-php}
[ -d "$SS_PHP" ] || SS_PHP=$(cd "$ROOT/.." && pwd)/ss-php
DB=${TEST_DB}_build
OUT=$ROOT/out/dbbuild
mkdir -p "$OUT"
SCEN=${1:-fresh}

dump() { # $1 = prefix
    local p=$1
    "${MYSQL[@]}" -N -e "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA='$DB' ORDER BY TABLE_NAME" 2>/dev/null > "$OUT/$p-tables.txt"
    : > "$OUT/$p-schema.txt"
    : > "$OUT/$p-data.txt"
    while read -r t; do
        "${MYSQL[@]}" -N -e "SHOW CREATE TABLE \`$DB\`.\`$t\`" 2>/dev/null | cut -f2- | sed -E 's/ AUTO_INCREMENT=[0-9]+//' >> "$OUT/$p-schema.txt"
        # data without timestamps and passwords (Created/LastEdited/salt differ on every run)
        cols=$("${MYSQL[@]}" -N -e "SELECT GROUP_CONCAT(CONCAT('\`',COLUMN_NAME,'\`') ORDER BY ORDINAL_POSITION) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA='$DB' AND TABLE_NAME='$t' AND COLUMN_NAME NOT IN ('Created','LastEdited','Password','Salt','PasswordExpiry','LastVisited')" 2>/dev/null)
        echo "## $t" >> "$OUT/$p-data.txt"
        "${MYSQL[@]}" -N -e "SELECT $cols FROM \`$DB\`.\`$t\` ORDER BY 1" 2>/dev/null >> "$OUT/$p-data.txt"
    done < "$OUT/$p-tables.txt"
}

run_php() {
    ISO_ASSETS=$OUT/php-assets SS_PHP_ROOT=$SS_PHP SS_DATABASE_NAME=$DB \
        $PHPDIR/php -c "$INI" "$ROOT/tools/sake-iso.php" db:build "$@" 2>&1
}

run_rs() {
    SS_BASE_PATH=$SS_PHP SS_RUST_ASSETS_PATH=$OUT/rs-assets SS_DATABASE_NAME=$DB \
        "$ROOT/target/release/ss-rust" sake db:build "$@" 2>&1
}

side() { # $1 = php|rs, the rest = db:build arguments
    local s=$1; shift
    "${MYSQL[@]}" -e "DROP DATABASE IF EXISTS \`$DB\`" 2>/dev/null
    rm -rf "$OUT/$s-assets"; mkdir -p "$OUT/$s-assets"
    case $SCEN in
        fresh|schema) run_$s "$@" > "$OUT/$s-out.txt" ;;
        again) run_$s "$@" > /dev/null; run_$s "$@" > "$OUT/$s-out.txt" ;;
        existing)
            "${MYSQL[@]}" -e "CREATE DATABASE \`$DB\`" 2>/dev/null
            "${MYSQLDUMP[@]}" "$TEST_DB" 2>/dev/null | "${MYSQL[@]}" "$DB" 2>/dev/null
            run_$s "$@" > "$OUT/$s-out.txt" ;;
        alter)
            "${MYSQL[@]}" -e "CREATE DATABASE \`$DB\`" 2>/dev/null
            "${MYSQLDUMP[@]}" "$TEST_DB" 2>/dev/null | "${MYSQL[@]}" "$DB" 2>/dev/null
            "${MYSQL[@]}" "$DB" 2>/dev/null <<'SQL'
SET sql_mode = 'ANSI';
ALTER TABLE "Member" MODIFY "FirstName" varchar(100);
ALTER TABLE "Member" MODIFY "Locale" varchar(10) DEFAULT 'de_DE';
ALTER TABLE "SiteTree" DROP INDEX "URLSegment";
ALTER TABLE "SiteTree_Live" DROP INDEX "Sort", ADD INDEX "Sort" ("Sort", "ParentID");
ALTER TABLE "Group" ADD COLUMN "Foo" int;
ALTER TABLE "Permission" DROP COLUMN "Arg";
ALTER TABLE "File" MODIFY "ShowInSearch" tinyint unsigned not null default '0';
DROP TABLE "LoginAttempt";
CREATE TABLE "Obsolete_Thing" ("ID" int not null auto_increment primary key);
SQL
            run_$s "$@" > "$OUT/$s-out.txt" ;;
        cross)
            # the other side builds, this one rebuilds
            if [ $s = php ]; then run_rs "$@" > /dev/null; else run_php "$@" > /dev/null; fi
            run_$s "$@" > "$OUT/$s-out.txt" ;;
    esac
    dump "$s"
}

ARGS=()
[ "$SCEN" = schema ] && ARGS=(--no-populate)
side php "${ARGS[@]}"
side rs "${ARGS[@]}"
"${MYSQL[@]}" -e "DROP DATABASE IF EXISTS \`$DB\`" 2>/dev/null

fail=0
for k in out tables schema data; do
    if diff -q "$OUT/php-$k.txt" "$OUT/rs-$k.txt" > /dev/null; then
        echo "OK   $SCEN $k ($(wc -l < "$OUT/php-$k.txt") lines)"
    else
        echo "DIFF $SCEN $k: diff $OUT/php-$k.txt $OUT/rs-$k.txt"
        fail=1
    fi
done
if [ "$SCEN" != schema ]; then
    if diff -r "$OUT/php-assets" "$OUT/rs-assets" > /dev/null; then echo "OK   $SCEN assets"; else echo "DIFF $SCEN assets: diff -r $OUT/php-assets $OUT/rs-assets"; fail=1; fi
fi
exit $fail
