#!/bin/bash
# sake commands PHP vs Rust: output (stdout+stderr), exit code and DB data after the command.
# Every case runs on the same DB: $TEST_DB_build built by PHP db:build (once, saved to
# out/sake/base.sql) + seed.sql (login sessions, orphaned subclass rows, a temporary test DB).
# Usage: tools/sake-compare.sh            – all cases
#        tools/sake-compare.sh 'db:cleanup' – only cases whose command contains the text
# Assets go to isolated directories (out/sake/{php,rs}-assets), never to ss-php/public/assets.
source "$(dirname "$0")/env.sh"
SS_PHP=${SS_PHP:-$(cd "$ROOT/../.." && pwd)/ss-php}
[ -d "$SS_PHP" ] || SS_PHP=$(cd "$ROOT/.." && pwd)/ss-php
DB=${TEST_DB}_build
OUT=$ROOT/out/sake
mkdir -p "$OUT"
FILTER=${1:-}

# cases: one line = sake arguments (space separated; @ = no arguments)
CASES=(
    "@"
    "list"
    "list --raw"
    "list db"
    "list d"
    "list db:x"
    "list --format=xml"
    "tasks"
    "tasks --raw"
    "dev/tasks"
    "dev"
    "db"
    "d"
    "bogus"
    "db:bogus"
    "help"
    "help db:build"
    "help list"
    "help tasks"
    "help nope"
    "db:build --help"
    "tasks:InvalidateAllSessions -h"
    "generatesecuretoken --help"
    "db:b --help"
    "-h"
    "-V"
    "--version"
    "flush"
    "flush --no-ansi"
    "db:build --foo"
    "db:build -x"
    "generatesecuretoken extra"
    "generatesecuretoken"
    "generatesecuretoken --algorithm=md5"
    "generatesecuretoken --algorithm md5"
    "generatesecuretoken algorithm=md5"
    "dev/generatesecuretoken"
    "db:defaults"
    "dev/build/defaults"
    "db:cleanup"
    "dev/build/cleanup"
    "db:cleanup -q"
    "tasks:InvalidateAllSessions"
    "dev/tasks/InvalidateAllSessions"
    "tasks:LoginSessionGarbageCollectionTask"
    "tasks:CleanupTestDatabasesTask"
    "tasks:InterventionBackendCacheFlushTask"
    "tasks:Inv"
    "db:def"
    "db:build --no-populate -q"
    "db:build dont_populate=1 -q"
    "tasks:CheckExternalLinksTask"
    "dev/tasks/CheckExternalLinksTask"
    "navigate /"
    "navigate about-us"
    "navigate /about-us/ -v"
    "navigate nope -v"
    "navigate about-us q=test arrayval[]=value1 arrayval[]=value2"
    "navigate Security/login"
    "navigate admin -v"
)

if [ ! -f "$OUT/base.sql" ]; then
    "${MYSQL[@]}" -e "DROP DATABASE IF EXISTS \`$DB\`" 2>/dev/null
    mkdir -p "$OUT/php-assets"
    ISO_ASSETS=$OUT/php-assets SS_PHP_ROOT=$SS_PHP SS_DATABASE_NAME=$DB \
        $PHPDIR/php -c "$INI" "$ROOT/tools/sake-iso.php" db:build -q > /dev/null 2>&1
    "${MYSQLDUMP[@]}" "$DB" 2>/dev/null > "$OUT/base.sql"
fi

# one fixed time for all runs, so the PHP and Rust data differ only by what the command did
T=$(date -u '+%Y-%m-%d %H:%M:%S')
cat > "$OUT/seed.sql" <<SQL
SET sql_mode = 'ANSI';
-- login sessions: expired, fresh, persistent with an expired / valid / no hash
INSERT INTO "LoginSession" ("ID","ClassName","Created","LastEdited","LastAccessed","IPAddress","UserAgent","Persistent","MemberID") VALUES
 (101,'SilverStripe\\\\SessionManager\\\\Models\\\\LoginSession',NOW(),NOW(),TIMESTAMP('$T') - INTERVAL 2 DAY,'127.0.0.1','old',0,1),
 (102,'SilverStripe\\\\SessionManager\\\\Models\\\\LoginSession',NOW(),NOW(),TIMESTAMP('$T'),'127.0.0.1','fresh',0,1),
 (103,'SilverStripe\\\\SessionManager\\\\Models\\\\LoginSession',NOW(),NOW(),TIMESTAMP('$T'),'127.0.0.1','persistent-expired-hash',1,1),
 (104,'SilverStripe\\\\SessionManager\\\\Models\\\\LoginSession',NOW(),NOW(),TIMESTAMP('$T'),'127.0.0.1','persistent-valid-hash',1,1),
 (105,'SilverStripe\\\\SessionManager\\\\Models\\\\LoginSession',NOW(),NOW(),TIMESTAMP('$T') - INTERVAL 2 DAY,'127.0.0.1','persistent-no-hash',1,1);
INSERT INTO "RememberLoginHash" ("ID","ClassName","Created","LastEdited","DeviceID","Hash","ExpiryDate","LoginSessionID","MemberID") VALUES
 (201,'SilverStripe\\\\Security\\\\RememberLoginHash',NOW(),NOW(),'d1','h1',TIMESTAMP('$T') - INTERVAL 1 DAY,103,1),
 (202,'SilverStripe\\\\Security\\\\RememberLoginHash',NOW(),NOW(),'d2','h2',TIMESTAMP('$T') + INTERVAL 30 DAY,104,1),
 (203,'SilverStripe\\\\Security\\\\RememberLoginHash',NOW(),NOW(),'d3','h3',TIMESTAMP('$T') - INTERVAL 5 DAY,0,1);
-- orphans for db:cleanup: a Page whose ID also has a RedirectorPage / VirtualPage row, an Image row of a File
INSERT INTO "RedirectorPage" ("ID","RedirectionType","ExternalURL","LinkToID") VALUES (1,'Internal',NULL,0);
INSERT INTO "VirtualPage" ("ID","VersionNumber","CopyContentFromID") VALUES (2,0,0);
INSERT INTO "SiteTree_Live" ("ID","ClassName","Version","URLSegment","Title","Sort","ParentID") VALUES (90,'SilverStripe\\\\CMS\\\\Model\\\\RedirectorPage',1,'gone','Gone',9,0);
SQL

# CheckExternalLinksTask: links to a local mock server (tools/http-status-mock.py) in page content;
# dev/tasks/… additionally resumes a running state (processed, unprocessed and missing page)
MOCK=$((PHP_PORT+7)); M=http://127.0.0.1:$MOCK
cat > "$OUT/seed-links.sql" <<SQL
SET sql_mode = 'ANSI';
UPDATE "SiteTree" SET "Content" = '<p><a href="$M/200">ok</a> <a class="btn" href="$M/404">missing</a> <a href="/about-us">internal</a></p>' WHERE "ID" = 1;
UPDATE "SiteTree" SET "Content" = '<p><a class="ss-broken x" href="$M/301">moved</a><a href="$M/500?a=1&amp;b=2">err</a><a href="https://127.0.0.1:1/x">refused</a></p><div>unclosed' WHERE "ID" = 2;
UPDATE "SiteTree" SET "Title" = 'Tom''s "best" <hosting>', "Content" = '<a href="mailto:x@y.z">m</a> <A HREF="HTTP://127.0.0.1:$MOCK/403">up</A>' WHERE "ID" = 3;
SQL
cat > "$OUT/seed-links-running.sql" <<SQL
SET sql_mode = 'ANSI';
INSERT INTO "BrokenExternalPageTrackStatus" ("ID","ClassName","Created","LastEdited","Status","JobInfo") VALUES (50,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrackStatus',NOW(),NOW(),'Running','Creating new tracking object');
INSERT INTO "BrokenExternalPageTrack" ("ID","ClassName","Created","LastEdited","Processed","PageID","StatusID") VALUES
 (60,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),1,1,50),
 (61,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),0,2,50),
 (62,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),0,999,50);
SQL

dump() { # $1 = file
    : > "$1"
    for t in $("${MYSQL[@]}" -N -e "SELECT TABLE_NAME FROM information_schema.TABLES WHERE TABLE_SCHEMA='$DB' ORDER BY TABLE_NAME" 2>/dev/null); do
        cols=$("${MYSQL[@]}" -N -e "SELECT GROUP_CONCAT(CONCAT('\`',COLUMN_NAME,'\`') ORDER BY ORDINAL_POSITION) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA='$DB' AND TABLE_NAME='$t' AND COLUMN_NAME NOT IN ('Created','LastEdited','Password','Salt','PasswordExpiry','LastVisited')" 2>/dev/null)
        echo "## $t" >> "$1"
        "${MYSQL[@]}" -N -e "SELECT $cols FROM \`$DB\`.\`$t\` ORDER BY 1" 2>/dev/null >> "$1"
    done
    "${MYSQL[@]}" -N -e "SHOW DATABASES LIKE 'ss\\_tmpdb\\_%'" 2>/dev/null >> "$1"
}

prepare() { # $1 = case
    "${MYSQL[@]}" -e "DROP DATABASE IF EXISTS \`$DB\`; CREATE DATABASE \`$DB\` DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci" 2>/dev/null
    "${MYSQL[@]}" "$DB" < "$OUT/base.sql" 2>/dev/null
    "${MYSQL[@]}" "$DB" < "$OUT/seed.sql" 2>/dev/null
    if [[ "$1" == *CheckExternalLinks* ]]; then
        "${MYSQL[@]}" "$DB" < "$OUT/seed-links.sql" 2>/dev/null
        [[ "$1" == dev/* ]] && "${MYSQL[@]}" "$DB" < "$OUT/seed-links-running.sql" 2>/dev/null
    fi
    # a leftover test database for tasks:CleanupTestDatabasesTask (created and dropped here only)
    "${MYSQL[@]}" -e "CREATE DATABASE IF NOT EXISTS ss_tmpdb_1700000000_4242" 2>/dev/null
}

# differences that are not errors: random token, task run time
norm() {
    sed -E -e 's/^[0-9a-f]{32,40}$/<token>/' -e 's/name="SecurityID" value="[0-9a-f]{40}"/name="SecurityID" value="TOKEN"/' -e "s/(completed successfully|failed) in .*'?$/\1 in <time>/" -e 's/ +$//'
}

run_php() {
    ISO_ASSETS=$OUT/php-assets SS_PHP_ROOT=$SS_PHP SS_DATABASE_NAME=$DB COLUMNS=120 \
        $PHPDIR/php -c "$INI" "$ROOT/tools/sake-iso.php" "$@" < /dev/null 2>&1
    echo "[exit $?]"
}

run_rs() {
    SS_BASE_PATH=$SS_PHP SS_RUST_ASSETS_PATH=$OUT/rs-assets SS_DATABASE_NAME=$DB COLUMNS=120 SAKE_SCRIPT=$ROOT/tools/sake-iso.php \
        "$ROOT/target/release/ss-rust" sake "$@" < /dev/null 2>&1
    echo "[exit $?]"
}

ok=0; bad=0
: > "$OUT/report.txt"
if [ -z "$FILTER" ] || [[ "CheckExternalLinksTask" == *"$FILTER"* ]]; then
    python3 "$ROOT/tools/http-status-mock.py" $MOCK & MOCK_PID=$!
    trap 'kill $MOCK_PID 2>/dev/null' EXIT
    sleep 0.3
fi
for c in "${CASES[@]}"; do
    [ -n "$FILTER" ] && [[ "$c" != *"$FILTER"* ]] && continue
    # CleanupTestDatabasesTask drops every ss_tmpdb_*: only when there is no other one than ours
    if [[ "$c" == *CleanupTestDatabases* ]] && "${MYSQL[@]}" -N -e "SHOW DATABASES LIKE 'ss\\_tmpdb\\_%'" 2>/dev/null | grep -qv '^ss_tmpdb_1700000000_4242$'; then
        echo "SKIP $c (other ss_tmpdb_* databases exist)" | tee -a "$OUT/report.txt"; continue
    fi
    args=()
    [ "$c" != "@" ] && read -r -a args <<< "$c"
    slug=$(echo "$c" | tr -c 'a-zA-Z0-9\n' '_')
    for s in php rs; do
        prepare "$c"
        rm -rf "$OUT/$s-assets"; mkdir -p "$OUT/$s-assets"
        run_$s "${args[@]}" | norm > "$OUT/$s-$slug.out"
        dump "$OUT/$s-$slug.data"
    done
    if diff -q "$OUT/php-$slug.out" "$OUT/rs-$slug.out" > /dev/null && diff -q "$OUT/php-$slug.data" "$OUT/rs-$slug.data" > /dev/null; then
        ok=$((ok+1)); echo "OK   $c" | tee -a "$OUT/report.txt"
    else
        bad=$((bad+1)); echo "DIFF $c" | tee -a "$OUT/report.txt"
        diff "$OUT/php-$slug.out" "$OUT/rs-$slug.out" | head -20
        diff "$OUT/php-$slug.data" "$OUT/rs-$slug.data" | head -10
    fi
done
"${MYSQL[@]}" -e "DROP DATABASE IF EXISTS ss_tmpdb_1700000000_4242" 2>/dev/null
echo "== $ok OK, $bad DIFF" | tee -a "$OUT/report.txt"
