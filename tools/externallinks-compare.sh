#!/bin/zsh
# /admin/externallinks (CMSExternalLinksController getJobStatus, start) PHP vs Rust: status, headers, body
# and the tables that start writes. Both servers run on the slot DB: the affected tables are restored from
# a backup before every case and returned to their original state at the end. Links in page content point to
# a local mock (tools/http-status-mock.py).
# Usage: tools/externallinks-compare.sh [filter]   (outputs in out/extlinks)
source ${0:A:h}/env.sh
O=$ROOT/out/extlinks; mkdir -p $O; rm -f $O/*
FILTER=${1:-}
DB=$TEST_DB
ok=0; fail=0
TABLES=(SiteTree SiteTree_Live SiteTree_Versions VirtualPage VirtualPage_Versions BrokenExternalLink BrokenExternalPageTrack BrokenExternalPageTrackStatus)
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
login() { # $1 jar $2 url $3 email $4 password
  rm -f $1
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $O/lp
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" \
    --data-urlencode "Password=$4" --data-urlencode "SecurityID=$(tok $O/lp)" \
    --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
norm_head() {
  grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|keep-alive\|set-cookie\):" | tr -d '\r' | \
    tr 'A-Z' 'a-z' | grep -v '^$' | sort
}
dump() { # $1 file: tables without time columns
  : > $1
  for t in BrokenExternalLink BrokenExternalPageTrack BrokenExternalPageTrackStatus SiteTree SiteTree_Live; do
    cols=$("${MYSQL[@]}" -N -e "SELECT GROUP_CONCAT(CONCAT('\`',COLUMN_NAME,'\`') ORDER BY ORDINAL_POSITION) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA='$DB' AND TABLE_NAME='$t' AND COLUMN_NAME NOT IN ('Created','LastEdited')" 2>/dev/null)
    echo "## $t" >> $1
    "${MYSQL[@]}" -N -e "SELECT $cols FROM \`$DB\`.\`$t\` ORDER BY 1" 2>/dev/null >> $1
  done
}
restore() { "${MYSQL[@]}" $DB < $O/snapshot.sql 2>/dev/null }

MOCK=$((PHP_PORT+7)); M=http://127.0.0.1:$MOCK
cat > $O/seed-links.sql <<SQL
SET sql_mode = 'ANSI';
DELETE FROM "BrokenExternalLink"; DELETE FROM "BrokenExternalPageTrack"; DELETE FROM "BrokenExternalPageTrackStatus";
UPDATE "SiteTree" SET "Content" = '<p><a href="$M/200">ok</a> <a class="btn" href="$M/404">missing</a> <a href="/about-us">internal</a></p>' WHERE "ID" = 1;
UPDATE "SiteTree" SET "Content" = '<p><a class="ss-broken x" href="$M/301">moved</a><a href="$M/500?a=1&amp;b=2">err</a></p><div>unclosed' WHERE "ID" = 2;
UPDATE "SiteTree" SET "Content" = '<a href="mailto:x@y.z">m</a> <A HREF="HTTP://127.0.0.1:$MOCK/403">up</A>' WHERE "ID" = 3;
SQL
cat > $O/seed-running.sql <<SQL
SET sql_mode = 'ANSI';
INSERT INTO "BrokenExternalPageTrackStatus" ("ID","ClassName","Created","LastEdited","Status","JobInfo") VALUES (50,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrackStatus',NOW(),NOW(),'Running','Creating new tracking object');
INSERT INTO "BrokenExternalPageTrack" ("ID","ClassName","Created","LastEdited","Processed","PageID","StatusID") VALUES
 (60,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),1,1,50),
 (61,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),0,2,50);
SQL
# a version row of the virtual page 16 ahead of its record: its write violates the unique index
# (DuplicateEntryException → ValidationException, the task skips the page)
cat > $O/seed-dup.sql <<SQL
SET sql_mode = 'ANSI';
INSERT INTO "VirtualPage_Versions" ("RecordID","Version","VersionID","CopyContentFromID")
 SELECT "ID", "Version" + 1, 0, 2 FROM "SiteTree" WHERE "ID" = 16;
SQL
cat > $O/seed-completed.sql <<SQL
SET sql_mode = 'ANSI';
INSERT INTO "BrokenExternalPageTrackStatus" ("ID","ClassName","Created","LastEdited","Status","JobInfo") VALUES (50,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrackStatus',NOW(),NOW(),'Completed','Done');
INSERT INTO "BrokenExternalPageTrack" ("ID","ClassName","Created","LastEdited","Processed","PageID","StatusID") VALUES
 (60,'SilverStripe\\\\Reports\\\\ExternalLinks\\\\Model\\\\BrokenExternalPageTrack',NOW(),NOW(),1,1,50);
SQL

JP=$O/jp; JR=$O/jr
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
login $JP $PHP_URL "$au" "$ap"; login $JR $RS_URL "$au" "$ap"

"${MYSQLDUMP[@]}" $DB $TABLES 2>/dev/null > $O/snapshot.sql || { echo "backup failed"; exit 1; }
python3 $ROOT/tools/http-status-mock.py $MOCK > /dev/null 2>&1 & MOCK_PID=$!
trap 'kill $MOCK_PID 2>/dev/null; restore' EXIT
sleep 0.5

# $1 name, $2 seed (empty = links only), $3 method, $4 path
case_() {
  local n=$1 seed=$2 method=$3 u=$4
  [ -n "$FILTER" ] && [[ "$n" != *$FILTER* ]] && return
  for side in php rs; do
    restore; "${MYSQL[@]}" $DB < $O/seed-links.sql 2>/dev/null
    [ -n "$seed" ] && "${MYSQL[@]}" $DB < $O/$seed.sql 2>/dev/null
    local url=$([ $side = php ] && echo $PHP_URL || echo $RS_URL) jar=$([ $side = php ] && echo $JP || echo $JR)
    curl -s -X $method -D $O/$n.$side.h -b $jar -H "Host: $PHP_HOST" -H 'X-Requested-With: XMLHttpRequest' "$url$u" -o $O/$n.$side.b
    norm_head < $O/$n.$side.h > $O/$n.$side.hh
    dump $O/$n.$side.db
  done
  if cmp -s $O/$n.php.b $O/$n.rs.b && cmp -s $O/$n.php.hh $O/$n.rs.hh && cmp -s $O/$n.php.db $O/$n.rs.db; then ok=$((ok+1)); echo "OK   $n"
  else fail=$((fail+1)); echo "DIFF $n"; diff $O/$n.php.hh $O/$n.rs.hh; diff $O/$n.php.b $O/$n.rs.b | head -15; diff $O/$n.php.db $O/$n.rs.db | head -30; fi
}

case_ status-empty "" GET /admin/externallinks/getJobStatus
case_ status-running seed-running GET /admin/externallinks/getJobStatus
case_ status-completed seed-completed GET /admin/externallinks/getJobStatus
case_ start-running seed-running GET /admin/externallinks/start
case_ start seed-completed GET /admin/externallinks/start
case_ start-empty "" POST /admin/externallinks/start
case_ start-duplicate seed-dup GET /admin/externallinks/start
echo "== $ok OK, $fail DIFF"
