#!/bin/zsh
# CMSMain::restore() and revert() PHP vs Rust: prepares the state in the slot DB (archives pages 12 and 7 via the PHP CMS
# archive action, deletes page 10 from draft only), runs tools/cms-write-flow.sh with tools/cms-restore-cases.txt
# and restores the DB to its original state.   Usage: [CASES=…] tools/cms-restore-flow.sh [filter]
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
curl -s -b $T/j -c $T/j -H "Host: $PHP_HOST" "$PHP_URL/Security/login" -o $T/lp
curl -s -o /dev/null -b $T/j -c $T/j -H "Host: $PHP_HOST" --data-urlencode "Email=$au" --data-urlencode "Password=$ap" \
  --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$PHP_URL/Security/login/default/LoginForm"
for id in 12 7; do
  curl -s -b $T/j -c $T/j "$PHP_URL/admin/pages/edit/show/$id" > $T/fp
  curl -s -o /dev/null -b $T/j -c $T/j -H "X-Requested-With: XMLHttpRequest" -H "X-Pjax: CurrentForm" \
    --data "$(python3 tools/form-data.py Form_EditForm action_archive=1 < $T/fp)" "$PHP_URL/admin/pages/edit/EditForm/$id"
done
$MYSQL $TEST_DB -e 'DELETE FROM SiteTree WHERE ID = 10; DELETE FROM Page WHERE ID = 10' 2>/dev/null
CASES=${CASES:-$ROOT/tools/cms-restore-cases.txt} tools/cms-write-flow.sh "$@"; rc=$?
$MYSQL $TEST_DB < $T/base.sql 2>/dev/null
rm -rf $T
exit $rc
