#!/bin/zsh
# CMSMainAddForm doAdd/doCancel PHP vs Rust: each case (POST to admin/pages/AddForm) runs on a restored
# test DB of the slot; compares status, headers (Location, X-Status, X-Pjax, X-Controller), body and DB contents
# (times masked). At the end the DB is returned to its state before the test. Logs in once on each side.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d); ok=0; bad=0
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
login() {
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/lp
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$au" --data-urlencode "Password=$ap" \
    --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
login $T/jp $PHP_URL; login $T/jr $RS_URL
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
reset() { $MYSQL $TEST_DB < $T/base.sql 2>/dev/null }
dump() { $MYSQLDUMP --no-create-info --skip-extended-insert --compact --skip-dump-date --skip-comments $TEST_DB 2>/dev/null | grep -v "INSERT INTO \`LoginSession\`" | sed -E "s/'[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}'/'T'/g" }
# run <jar> <url> <out> <data> [curl args]
run() {
  local jar=$1 url=$2 out=$3 data=$4; shift 4
  curl -s -b $jar -c $jar -H "Host: $PHP_HOST" "$url/admin/pages/add" -o $T/add
  data=${data//@TOKEN@/$(tok $T/add)}
  curl -s -m 30 -D $out.h -b $jar -c $jar -H "Host: $PHP_HOST" "$@" --data "$data" "$url/admin/pages/AddForm" | sed -E 's/[0-9a-f]{40}/TOKEN/g' > $out.b
  { head -1 $out.h | tr -d '\r'; grep -iE '^(location|x-status|x-pjax|x-controller|x-controllerurl|content-type):' $out.h | tr -d '\r' | tr 'A-Z' 'a-z' | sort; } > $out.hh
}
AJAX=(-H "X-Requested-With: XMLHttpRequest" -H "X-Pjax: CurrentForm,Breadcrumbs")
cases=(
  "top Page|ParentModeField=top&ParentID=0&RecordType=Page&SecurityID=@TOKEN@&action_doAdd=Create|"
  "child RedirectorPage ajax|ParentModeField=child&ParentID=1&RecordType=SilverStripe%5CCMS%5CModel%5CRedirectorPage&SecurityID=@TOKEN@&action_doAdd=Create|ajax"
  "child of a child (Sort)|ParentModeField=child&ParentID=7&RecordType=Page&SecurityID=@TOKEN@&action_doAdd=Create|"
  "nonexistent parent|ParentModeField=child&ParentID=9999&RecordType=SilverStripe%5CErrorPage%5CErrorPage&SecurityID=@TOKEN@&action_doAdd=Create|"
  "default action (no action_)|ParentModeField=top&RecordType=Page&SecurityID=@TOKEN@|"
  "doCancel|SecurityID=@TOKEN@&action_doCancel=Cancel|"
  "doCancel ajax|SecurityID=@TOKEN@&action_doCancel=Cancel|ajax"
  "missing SecurityID|ParentModeField=top&RecordType=Page&action_doAdd=Create|"
  "missing SecurityID ajax|ParentModeField=top&RecordType=Page&action_doAdd=Create|ajax"
)
for c in $cases; do
  name=${c%%|*}; rest=${c#*|}; data=${rest%%|*}; mode=${rest#*|}
  args=(); [ "$mode" = ajax ] && args=($AJAX)
  reset; run $T/jp $PHP_URL $T/p "$data" $args; dump > $T/dp
  reset; run $T/jr $RS_URL $T/r "$data" $args; dump > $T/dr
  if cmp -s $T/p.hh $T/r.hh && cmp -s $T/p.b $T/r.b && cmp -s $T/dp $T/dr; then echo "OK    $name"; ok=$((ok+1))
  else echo "DIFF  $name"; diff $T/p.hh $T/r.hh | head -10; diff $T/p.b $T/r.b | head -10; diff $T/dp $T/dr | head -20; bad=$((bad+1)); fi
done
reset
echo "OK $ok, DIFF $bad"
rm -rf $T
