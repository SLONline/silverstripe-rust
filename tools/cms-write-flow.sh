#!/bin/zsh
# CMSMain write actions PHP vs Rust (savetreenode, batch actions …): each case runs on a restored
# test DB of the slot; compares status, headers (Location, X-Status, X-Pjax, X-Controller, Content-Type),
# body and DB contents (times masked). At the end the DB is returned to its state before the test.
# Case: "name|path|POST data (@TOKEN@ = SecurityID, also in the path; @FORM:path@k=v … = form fields, @ITEM: ItemEditForm)|ajax? editor? json? schema?"
# curfield = header X-Pjax: CurrentField (GridField alter actions). multipart = multipart/form-data (k=@file uploads a file). get = GET (data as query), json = body as application/json, schema = header X-FormSchema-Request: schema,state,errors.
# ASSETS=1: restores and compares the whole public/assets (except _tinymce, including .protected) – file writes.
# MASKHASH=1 (with ASSETS=1): images re-encoded differently in PHP (GD) and Rust – hash masked in the DB, bodies and paths,
#   images compared by dimensions and a rough fingerprint (tools/asset-sig.py).
# KEEP=dir: outputs of each case into dir/<sequence>/.
# Usage: [ASSETS=1] [CASES=…] tools/cms-write-flow.sh [filter]
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d); ok=0; bad=0
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
login() { # $1 jar $2 url $3 email $4 password; on 429 (rate limit /Security/login, both PHP and Rust) wait and retry
  local i
  for i in 1 2 3; do
    [[ $(curl -s -w '%{http_code}' -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/lp) != 429 ]] && break
    sleep 61
  done
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" --data-urlencode "Password=$4" \
    --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
login $T/ap $PHP_URL "$au" "$ap"; login $T/ar $RS_URL "$au" "$ap"
login $T/ep $PHP_URL editor@example.test Rust-Test-Pass-2026; login $T/er $RS_URL editor@example.test Rust-Test-Pass-2026
# sudo = case in a separate session with sudo mode activated (SudoModeController::activate), logged in only on first use
sudo_jar() { # $1 role a/e, $2 p/r → path to a jar with active sudo mode
  local j=$T/$1$2s url=$PHP_URL pw=$ap em=$au; [[ $2 == r ]] && url=$RS_URL; [[ $1 == e ]] && { pw=Rust-Test-Pass-2026; em=editor@example.test }
  if [[ ! -s $j ]]; then login $j $url "$em" "$pw"
    curl -s -b $j -c $j -H "Host: $PHP_HOST" "$url/admin/pages" -o $T/pg
    local token=$(grep -o 'SecurityID":"[0-9a-f]*"' $T/pg | head -1 | sed 's/.*:"//;s/"//')
    curl -s -o /dev/null -b $j -c $j -H "Host: $PHP_HOST" -H "X-SecurityID: $token" --data-urlencode "Password=$pw" "$url/admin/sudomode/activate"; fi
  echo $j }
# sudo jars are created before the DB backup (LoginSession), only if some case needs sudo
if grep -v '^#' ${CASES:-tools/cms-write-cases.txt} | grep -q '|[^|]*sudo[^|]*$'; then for r in a e; do for s in p r; do sudo_jar $r $s > /dev/null; done; done; fi
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
# static error pages (ErrorPage::writeStaticPage) are restored and compared too
mkdir -p $T/err; cp $SS_PHP/public/assets/error-*.html $T/err/
[[ -n $ASSETS ]] && rsync -a --exclude _tinymce $SS_PHP/public/assets/ $T/assets/
# assets are shared with the other worktrees: static pages are only overwritten with the originals, never deleted
# the PHP persistent permission cache (InheritedPermissions, CreatableChildren) is not tied to the DB: flush it after restoring
reset() { $MYSQL $TEST_DB < $T/base.sql 2>/dev/null; cp $T/err/error-*.html $SS_PHP/public/assets/ 2>/dev/null; SS_PHP=$SS_PHP php tools/flush-permissions.php >/dev/null 2>&1
  [[ -n $ASSETS ]] && rsync -a --delete --exclude _tinymce $T/assets/ $SS_PHP/public/assets/ }
dump() { for f in $SS_PHP/public/assets/error-*.html; do echo "== ${f:t}"; sed -E 's/[0-9a-f]{40}/TOKEN/g' $f; done
  [[ -n $ASSETS && -z $MASKHASH ]] && (cd $SS_PHP/public/assets && find . -path ./_tinymce -prune -o -type f -print | sort | while read f; do echo "== $f $(shasum < $f | cut -c1-12)"; done)
  [[ -n $ASSETS && -n $MASKHASH ]] && python3 -I $ROOT/tools/asset-sig.py $SS_PHP/public/assets
  $MYSQLDUMP --no-create-info --skip-extended-insert --compact --skip-dump-date --skip-comments $TEST_DB 2>/dev/null | grep -v "INSERT INTO \`LoginSession\`" | sed -E "s/'\\\$2y\\\$10\\\$[^']{53}'/'HASH'/g;s/'10\\\$[0-9a-zA-Z.\/]{22}'/'SALT'/g;s/'[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}'/'T'/g;s/ at [A-Z][a-z]{2} [0-9]{1,2}, [0-9]{4}, [0-9]{1,2}:[0-9]{2}[^A-Z]{1,4}[AP]M/ at NICE/g" | { [[ -n $MASKHASH ]] && sed -E "s/'[0-9a-f]{40}'/'SHA'/g" || cat } }
# run <jar> <url> <out> <path> <data> [curl args]
run() {
  local jar=$1 url=$2 out=$3 p=$4 data=$5; shift 5
  curl -s -b $jar -c $jar -H "Host: $PHP_HOST" "$url/admin/pages" -o $T/pg
  local token=$(grep -o 'SecurityID":"[0-9a-f]*"' $T/pg | head -1 | sed 's/.*:"//;s/"//')
  data=${data//@TOKEN@/$token}; p=${p//@TOKEN@/$token}
  # multipart: k=v fields (url-encoded values), k=@file is uploaded as a file
  local body=(--data "$data")
  if [[ -n $MULTIPART ]]; then body=(); for kv in ${(s:&:)data}; do local k=${kv%%=*} v=${kv#*=}
    if [[ $v == @* ]]; then body+=(-F "$k=$v;type=text/csv"); else body+=(--form-string "$k=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.unquote_plus(sys.argv[1]))' "$v")"); fi; done; fi
  curl -s -m 30 -D $out.h -b $jar -c $jar -H "Host: $PHP_HOST" "$@" "${body[@]}" "$url$p" | sed -E 's/[0-9a-f]{40}/TOKEN/g;s/[0-9]{4}-[0-9]{2}-[0-9]{2}[ T][0-9]{2}:[0-9]{2}:[0-9]{2}/T/g;s/SudoModePasswordField-[0-9a-f]{13}/SudoModePasswordField-UNIQID/g;s#^Failed to parse [^ ]+#Failed to parse UPLOAD_TMP#;s/[0-9]+ (sec|min)s? ago/N ago/g' | { [[ -n $MASKHASH ]] && sed -E 's#/[0-9a-f]{10}/#/HASH/#g;s#data:image/[a-z]+;base64,[A-Za-z0-9+/=]+#data:BASE64#g;s/"size":[0-9]+/"size":N/g' || cat } > $out.b
  { head -1 $out.h | tr -d '\r'; grep -iE '^(location|x-status|x-pjax|x-controller|x-controllerurl|x-reload|content-type):' $out.h | tr -d '\r' | tr 'A-Z' 'a-z' | sort; } > $out.hh
}
AJAX=(-H "X-Requested-With: XMLHttpRequest")
while IFS= read -r c; do
  [[ -z $c || $c == \#* ]] && continue
  [[ -n $1 && $c != *$1* ]] && continue
  IFS='|' read -r name p data mode <<< "$c"
  args=(); [[ $mode == *ajax* ]] && args=($AJAX)
  [[ $mode == *json* ]] && args+=(-H "Content-Type: application/json")
  [[ $mode == *schema* ]] && args+=(-H "X-FormSchema-Request: schema,state,errors")
  [[ $mode == *get* ]] && args+=(-G)
  MULTIPART=; [[ $mode == *multipart* ]] && MULTIPART=1
  [[ $mode == *pjax* ]] && args+=(-H "X-Pjax: CurrentForm,Breadcrumbs,ValidationResult")
  [[ $mode == *curfield* ]] && args+=(-H "X-Pjax: CurrentField")
  role=a; [[ $mode == *editor* ]] && role=e
  # data "@FORM:<path>@k=v&…": Form_EditForm fields from the PHP page <path> (as a browser would send them) with k=v overridden
  # "@ITEM:<path>@…": Form_ItemEditForm fields (GridFieldDetailForm); for a sudo case taken from the sudo-mode jar
  jp=$T/${role}p; jr=$T/${role}r
  [[ $mode == *sudo* ]] && { jp=$T/${role}ps; jr=$T/${role}rs }
  if [[ $data == @FORM:* || $data == @ITEM:* ]]; then
    fid=Form_EditForm; [[ $data == @ITEM:* ]] && fid=Form_ItemEditForm
    fp=${${data#@*:}%%@*}; ov=${data#@*:*@}
    reset; curl -s -b $jp -c $jp -H "Host: $PHP_HOST" "$PHP_URL$fp" > $T/fp
    # Rust also renders the form in its session (Form::forTemplate() clears the form state in the session)
    curl -s -o /dev/null -b $jr -c $jr -H "Host: $PHP_HOST" "$RS_URL$fp"
    data="$(python3 tools/form-data.py $fid SecurityID=@DROP ${(s:&:)ov} < $T/fp)&SecurityID=@TOKEN@"
  fi
  reset; run $jp $PHP_URL $T/p "$p" "$data" $args; dump > $T/dp
  reset; run $jr $RS_URL $T/r "$p" "$data" $args; dump > $T/dr
  n=$((ok+bad+1)); [[ -n $KEEP ]] && { mkdir -p $KEEP/$n; cp $T/p.b $T/r.b $T/p.h $T/r.h $T/p.hh $T/r.hh $T/dp $T/dr $KEEP/$n/ }
  if cmp -s $T/p.hh $T/r.hh && cmp -s $T/p.b $T/r.b && { cmp -s $T/dp $T/dr || { [[ -n $MASKHASH ]] && python3 -I $ROOT/tools/asset-sig.py --cmp $T/dp $T/dr } }; then echo "OK    $name${KEEP:+ [$n]}"; ok=$((ok+1))
  else echo "DIFF  $name${KEEP:+ [$n]}"; diff $T/p.hh $T/r.hh | head -10; diff <(fold -w 200 $T/p.b) <(fold -w 200 $T/r.b) | head -${VERBOSE:+400}${VERBOSE:-10}; diff $T/dp $T/dr | head -20; bad=$((bad+1)); fi
done < ${CASES:-tools/cms-write-cases.txt}
reset
echo "cms-write: OK $ok, DIFF $bad"
rm -rf $T
[ $bad = 0 ]
