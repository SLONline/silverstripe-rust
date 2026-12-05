#!/bin/zsh
# ORM writes PHP vs Rust: each case from tools/orm-cases.txt (separated by ----) runs on a fresh copy
# of the test DB (${ORM_DB}_php via the SS ORM, ${ORM_DB}_rs via `ss-rust orm`), then the script output
# and the contents of the whole DB are compared (LastEdited/Created times masked).
source ${0:A:h}/env.sh
cd $ROOT
FILE=${1:-tools/orm-cases.txt}
T=$(mktemp -d); ok=0; bad=0
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
reset() { $MYSQL -e "DROP DATABASE IF EXISTS \`$1\`; CREATE DATABASE \`$1\` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci" 2>/dev/null; $MYSQL $1 < $T/base.sql 2>/dev/null }
dump() { $MYSQLDUMP --no-create-info --skip-extended-insert --compact --skip-dump-date --skip-comments $1 2>/dev/null | sed -E "s/'[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}'/'T'/g;s/ at [A-Z][a-z]{2} [0-9]{1,2}, [0-9]{4}, [0-9]{1,2}:[0-9]{2}[^A-Z]{1,4}[AP]M/ at NICE/g" }
python3 -c "
import sys
for i,c in enumerate(open('$FILE').read().strip().split('\n----\n')):
    open('$T/case%03d'%i,'w').write(c.strip()+'\n')
"
# isolated copies of the asset store (without _tinymce) per case and side; the real public/assets is never written
assets() { mkdir -p $T/$1; rsync -a --exclude _tinymce $SS_PHP/public/assets/ $T/$1/ }
tree() { (cd $T/$1 && find . -mindepth 1 | sort | while read -r x; do if [[ -f $x ]]; then echo "$x $(shasum $x | cut -c1-10)"; else echo "$x/"; fi; done) }
for f in $T/case*; do
  reset ${ORM_DB}_php; reset ${ORM_DB}_rs
  rm -rf $T/a_php $T/a_rs; assets a_php; assets a_rs
  ORM_ASSETS=$T/a_php SS_PROTECTED_ASSETS_PATH=$T/a_php/.protected SS_DATABASE_NAME=${ORM_DB}_php perl -e "alarm 120; exec @ARGV" $PHPDIR/php -c "$INI" tools/orm-php.php < $f > $T/op 2>&1
  SS_RUST_ASSETS_PATH=$T/a_rs SS_PROTECTED_ASSETS_PATH=$T/a_rs/.protected SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=${ORM_DB}_rs perl -e "alarm 120; exec @ARGV" ./target/release/ss-rust orm < $f > $T/or 2>&1
  # times written during the run (today's date, local or UTC) in the script output (e.g. a DataDifferencer diff of LastEdited)
  sed -i '' -E "s/($(date +%Y-%m-%d)|$(date -u +%Y-%m-%d)) [0-9]{2}:[0-9]{2}:[0-9]{2}/NOW/g" $T/op $T/or
  dump ${ORM_DB}_php > $T/dp; dump ${ORM_DB}_rs > $T/dr
  tree a_php >> $T/dp; tree a_rs >> $T/dr
  title=$(grep -v '^#' $f | head -1)
  if cmp -s $T/op $T/or && cmp -s $T/dp $T/dr; then echo "OK    $title"; ok=$((ok+1))
  else echo "DIFF  $title"; diff $T/op $T/or | head -10; diff $T/dp $T/dr | head -20; bad=$((bad+1)); fi
done
echo "OK $ok, DIFF $bad"
rm -rf $T
