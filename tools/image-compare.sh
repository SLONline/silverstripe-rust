#!/bin/bash
# Compare rendering of $Image templates PHP vs Rust (tools/image-cases.txt: "FileID|Stage|template", separated by ----).
# 1) PHP renders first (generates the variants), then Rust must produce byte-identical HTML and grants.
# 2) Rust generates the same variants into a temporary store (SS_RUST_ASSETS_PATH) and dimensions
#    and the average pixel difference against the PHP (GD) version are compared.
FILE=${1:-tools/image-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
TMP=$(mktemp -d); ok=0; bad=0
python3 -c "
import sys
for i,c in enumerate(open('$FILE').read().strip().split('\n----\n')):
    open('$TMP/case-%03d'%i,'w').write(c)
"
for f in $TMP/case-*; do
  IFS='|' read -r id stage rest < $f
  tail=$(cut -d'|' -f3- $f)
  p=$(printf '%s' "$tail" | SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/image-tpl-php.php $id $stage; echo x)
  r=$(printf '%s' "$tail" | SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust image-tpl $id $stage; echo x)
  if [ "$p" == "$r" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "=== DIFF $id $stage: $(head -c 150 <<< "$tail")"; diff <(echo "$p") <(echo "$r") | head -20; fi
  printf '%s\n' "$id|$stage|$tail" >> $TMP/all
done
echo "HTML: OK $ok, DIFF $bad"

# 2) regenerate the variants with Rust into a copy of the store with the originals
S=$TMP/store; mkdir -p $S
(cd $SS_PHP/public/assets && find . -type f ! -name '*__*' ! -name '.htaccess' ! -name 'web.config' | while read -r x; do mkdir -p "$S/$(dirname "$x")"; cp -p "$x" "$S/$x"; done)
for f in $TMP/case-*; do
  IFS='|' read -r id stage rest < $f
  cut -d'|' -f3- $f | SS_RUST_ASSETS_PATH=$S SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust image-tpl $id $stage > /dev/null
done
python3 tools/image-diff.py "$SS_PHP/public/assets" "$S"
rm -rf $TMP
