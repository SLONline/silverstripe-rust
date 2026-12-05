#!/bin/zsh
# New worktree for parallel work on one area.
#   tools/wt-new.sh <area> <slot 1-9>
# Creates ../ss-rust-wt/<area> (branch wt/<area>), DB ss_rust_wt<slot> (copy of ss_rust_test),
# .wt.env with ports: PHP 81<slot>0, Rust 81<slot>1, FastCGI 91<slot>0.
set -e
AREA=$1; SLOT=$2
[[ -n $AREA && $SLOT == [1-9] ]] || { echo "usage: $0 <area> <slot 1-9>"; exit 1; }
source ${0:A:h}/env.sh
MAIN=${0:A:h:h}
WT=${MAIN:h}/ss-rust-wt/$AREA
DB=ss_rust_wt$SLOT
[ -e $WT ] && { echo "$WT already exists"; exit 1; }
git -C $MAIN worktree add -b wt/$AREA $WT
if [ -z "$($MYSQL -N -e "SHOW DATABASES LIKE '$DB'" 2>/dev/null)" ]; then
  $MYSQL -e "CREATE DATABASE \`$DB\` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci" 2>/dev/null
  $MYSQLDUMP --single-transaction ss_rust_test 2>/dev/null | $MYSQL $DB 2>/dev/null
  echo "DB $DB created from ss_rust_test"
else
  echo "DB $DB already exists – kept"
fi
cat > $WT/.wt.env <<EOT
AREA=$AREA
SLOT=$SLOT
TEST_DB=$DB
PHP_PORT=81${SLOT}0
RS_PORT=81${SLOT}1
FCGI_PORT=91${SLOT}0
EOT
echo "done: $WT  (PHP http://127.0.0.1:81${SLOT}0, Rust http://127.0.0.1:81${SLOT}1, DB $DB)"
echo "start: cd $WT && tools/wt-start.sh"
