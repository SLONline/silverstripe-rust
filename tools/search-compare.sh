#!/bin/bash
# Page and file search (FulltextSearchable, SearchForm, MySQLDatabase::searchEngine()): PHP
# tools/search-php.php vs `ss-rust search-cases` (tools/search-cases.txt). Each side runs on its own
# copy of the test DB, where its db:build creates the SearchFields indexes (PHP: FulltextSearchable::enable() in
# the harness, Rust: SS_FULLTEXT_SEARCHABLE=1); the indexes of the SiteTree* and File* tables are compared too.
FILE=${1:-tools/search-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
BIN=${SS_RUST_BIN:-./target/release/ss-rust}
DB=ss_rust_search${TEST_DB#ss_rust}
T=$(mktemp -d)
"${MYSQLDUMP[@]}" --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
for s in php rs; do
  "${MYSQL[@]}" -e "DROP DATABASE IF EXISTS \`${DB}_$s\`; CREATE DATABASE \`${DB}_$s\` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci" 2>/dev/null
  "${MYSQL[@]}" ${DB}_$s < $T/base.sql 2>/dev/null
done
mkdir -p $T/a_php $T/a_rs
ISO_ASSETS=$T/a_php SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=${DB}_php "$PHPBIN" -c "$INI" tools/search-php.php build > $T/build_php.txt 2>&1
SS_FULLTEXT_SEARCHABLE=1 SS_RUST_ASSETS_PATH=$T/a_rs SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=${DB}_rs $BIN sake db:build --no-populate -q > $T/build_rs.txt 2>&1
indexes() {
  "${MYSQL[@]}" -N -e "SELECT TABLE_NAME, INDEX_NAME, INDEX_TYPE, GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX) FROM information_schema.STATISTICS WHERE TABLE_SCHEMA='$1' AND (TABLE_NAME LIKE 'SiteTree%' OR TABLE_NAME LIKE 'File%') GROUP BY TABLE_NAME, INDEX_NAME, INDEX_TYPE ORDER BY 1, 2" 2>/dev/null
}
indexes ${DB}_php > $T/ip.txt; indexes ${DB}_rs > $T/ir.txt
if diff -q $T/ip.txt $T/ir.txt > /dev/null; then echo "indexes: OK"; else echo "indexes: DIFF"; diff $T/ip.txt $T/ir.txt | head -20; fi
grep -v "^http	" "$FILE" > $T/cases.txt
SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=${DB}_php "$PHPBIN" -c "$INI" tools/search-php.php $T/cases.txt > $T/php.txt 2>&1
SS_FULLTEXT_SEARCHABLE=1 SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=${DB}_rs $BIN search-cases $T/cases.txt > $T/rs.txt 2>&1
# `http\t<URL>`: the page response (status and body) – PHP in-process, Rust through its own server on a spare port
PORT=$((RS_PORT+8))
SS_FULLTEXT_SEARCHABLE=1 SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=${DB}_rs LISTEN=127.0.0.1:$PORT $BIN > $T/server.log 2>&1 &
SERVER=$!
for i in 1 2 3 4 5 6 7 8 9 10; do curl -s -o /dev/null http://127.0.0.1:$PORT/ && break; sleep 0.5; done
grep "^http	" "$FILE" | while IFS=$'\t' read -r _ url; do
  echo "=== http	$url" >> $T/php.txt
  SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=${DB}_php "$PHPBIN" -c "$INI" tools/search-php.php http "$url" >> $T/php.txt 2>&1
  echo "=== http	$url" >> $T/rs.txt
  curl -s -w '%{http_code}' -o $T/body http://127.0.0.1:$PORT$url >> $T/rs.txt; echo >> $T/rs.txt
  sed "s|127.0.0.1:$PORT|127.0.0.1|g" $T/body >> $T/rs.txt; echo >> $T/rs.txt
done
kill $SERVER 2>/dev/null
python3 - "$T/php.txt" "$T/rs.txt" <<'PY'
import sys, difflib
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]; out[name] = []
        elif name is not None:
            out[name].append(line)
    return out
php, rs = cases(sys.argv[1]), cases(sys.argv[2])
ok = bad = 0
for name, lines in php.items():
    if rs.get(name) == lines:
        ok += 1
        continue
    bad += 1
    print('=== DIFF', name)
    for l in list(difflib.unified_diff(lines, rs.get(name, []), 'php', 'rust', lineterm='', n=0))[:20]:
        print(l[:600])
print('search: OK %d, DIFF %d' % (ok, bad))
PY
[ -n "$KEEP" ] && echo "$T" || rm -rf $T
