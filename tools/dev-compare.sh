#!/bin/zsh
# HTTP /dev (DevelopmentAdmin, TaskRunner, dev-urls confirmation) PHP vs Rust: status, headers, body.
# Cases: anonymous, editor (403 login), administrator (SS_DEFAULT_ADMIN from the project .env) including
# the confirmation flow (GET → /dev/confirm/dev-urls → POST doConfirm / doRefuse → original URL).
# Usage: tools/dev-compare.sh [filter]   (outputs in out/devhttp/cmp)
source ${0:A:h}/env.sh
O=$ROOT/out/devhttp/cmp; mkdir -p $O; rm -f $O/*
FILTER=${1:-}
ok=0; fail=0
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
enc() { python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=""))' "$1" }
login() { # $1 jar $2 url $3 email $4 password
  rm -f $1
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $O/lp
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" \
    --data-urlencode "Password=$4" --data-urlencode "SecurityID=$(tok $O/lp)" \
    --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
# normalisation: random tokens, confirmation cookie names (sha512 salts), run time, content-based ETag/m=
norm_body() {
  sed -E -e 's/[0-9a-f]{40}/TOKEN/g' -e 's#name="[A-Za-z0-9+/]{86}=="#name="HASH"#g' -e 's#id="Form_Form_[A-Za-z0-9_]{60,86}"#id="Form_Form_HASH"#g' \
    -e "s/(completed successfully|failed) in [^<']*/\1 in TIME/g" -e 's/^[0-9a-f]{32,128}$/<token>/' -e 's#<code>[0-9a-f]{32,128}<br>#<code><token><br>#' -e 's#edit/show/-[0-9]+#edit/show/-ID#' -e 's/urlspecialstoken=[0-9a-f]{8}/urlspecialstoken=TOKEN/g'
}
norm_head() {
  grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|keep-alive\):" | tr -d '\r' | \
    sed -E -e 's/^set-cookie: [0-9a-f]{128}=deleted/set-cookie: CONFIRMCOOKIE=deleted/I' -e 's/^etag: .*/etag: ETAG/I' -e 's/^(set-cookie: PHPSESSID)=[0-9a-f]+/\1=SID/I' -e 's/urlspecialstoken=[0-9a-f]{8}/urlspecialstoken=TOKEN/' | \
    tr 'A-Z' 'a-z' | grep -v '^$' | sort
}
# $1 case name, $2 PHP jar, $3 Rust jar, $4 path, [$5 POST data (for PHP), $6 POST data (for Rust)]
req() {
  local n=$1 jp=$2 jr=$3 u=$4
  local dp=() dr=()
  [ -n "$5" ] && dp=(--data "$5") && dr=(--data "${6:-$5}")
  curl -s -D $O/$n.php.h -b $jp -c $jp "${dp[@]}" "$PHP_URL$u" -o $O/$n.php.raw
  curl -s -D $O/$n.rs.h -b $jr -c $jr -H "Host: $PHP_HOST" "${dr[@]}" "$RS_URL$u" -o $O/$n.rs.raw
}
cmpcase() { # $1 name
  local n=$1
  norm_body < $O/$n.php.raw > $O/$n.php.b; norm_body < $O/$n.rs.raw > $O/$n.rs.b
  norm_head < $O/$n.php.h > $O/$n.php.hh; norm_head < $O/$n.rs.h > $O/$n.rs.hh
  if cmp -s $O/$n.php.b $O/$n.rs.b && cmp -s $O/$n.php.hh $O/$n.rs.hh; then ok=$((ok+1)); echo "OK   $n"
  else fail=$((fail+1)); echo "DIFF $n"; diff $O/$n.php.hh $O/$n.rs.hh; diff $O/$n.php.b $O/$n.rs.b | head -${DIFFLINES:-15}; fi
}
step() { # $1 name $2 PHP jar $3 Rust jar $4 url [$5 data]
  [ -n "$FILTER" ] && [[ "$1" != *$FILTER* ]] && return
  req "$@"; cmpcase $1
}
# GET url → confirmation → POST doConfirm (or doRefuse) → redirected URL
# (URLSpecialsMiddleware: after confirmation a redirect with urlspecialstoken, and the next request is "flushed")
flow() { # $1 name $2 url $3 action (doConfirm|doRefuse) $4 confirmation storage (dev-urls|url-specials)
  [ -n "$FILTER" ] && [[ "$1" != *$FILTER* ]] && return
  local n=$1 act=${3:-doConfirm} cid=${4:-dev-urls}
  req $n-1 $JP $JR "$2"; cmpcase $n-1
  req $n-2 $JP $JR /dev/confirm/$cid; cmpcase $n-2
  local hp=$(grep -o 'name="[A-Za-z0-9+/=]*==" value="1"' $O/$n-2.php.raw | head -1 | sed 's/name="//;s/" value="1"//')
  local hr=$(grep -o 'name="[A-Za-z0-9+/=]*==" value="1"' $O/$n-2.rs.raw | head -1 | sed 's/name="//;s/" value="1"//')
  local label=$([ $act = doConfirm ] && echo "Run+the+action" || echo "Cancel")
  req $n-3 $JP $JR "/dev/confirm/$cid/Form?stage=Stage" "$(enc "$hp")=1&SecurityID=$(tok $O/$n-2.php.raw)&action_$act=$label" \
    "$(enc "$hr")=1&SecurityID=$(tok $O/$n-2.rs.raw)&action_$act=$label"
  cmpcase $n-3
  if [ $act = doConfirm ]; then req $n-4 $JP $JR "$2"; cmpcase $n-4; fi
  local loc=$(grep -i '^location: .*urlspecialstoken' $O/$n-4.php.h | tr -d '\r' | sed -E 's#^[^:]*: (https?://[^/]*)?##')
  if [ -n "$loc" ]; then req $n-5 $JP $JR "$loc"; cmpcase $n-5; fi
}

AN=$O/anon; ANR=$O/anonr; touch $AN $ANR
for u in /dev /dev/ /dev/tasks /dev/build /dev/bogus /dev/confirm/dev-urls /dev/tasks/xyz "/dev/build?quiet=1"; do
  step "anon$(echo $u | tr -c 'a-zA-Z0-9\n' '_')" $AN $ANR "$u"
done

EP=$O/ep; ER=$O/er
login $EP $PHP_URL editor@example.test Rust-Test-Pass-2026; login $ER $RS_URL editor@example.test Rust-Test-Pass-2026
for u in /dev /dev/tasks /dev/build /dev/confirm/dev-urls; do
  step "editor$(echo $u | tr -c 'a-zA-Z0-9\n' '_')" $EP $ER "$u"
done

au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
JP=$O/jp; JR=$O/jr
login $JP $PHP_URL "$au" "$ap"; login $JR $RS_URL "$au" "$ap"
step admin_dev $JP $JR /dev
step admin_dev_index $JP $JR /dev/index
step admin_bogus $JP $JR /dev/bogus
step admin_confirm_empty $JP $JR /dev/confirm/dev-urls
flow admin_tasks /dev/tasks
flow admin_refuse /dev/tasks doRefuse
flow admin_token "/dev/generatesecuretoken?algorithm=md5"
flow admin_gc /dev/tasks/LoginSessionGarbageCollectionTask
flow admin_notask /dev/tasks/NoSuchTask
# command found on a parent path (/dev/generatesecuretoken/x): command output, then 404
# (dev/build over HTTP is not run here: ErrorPage would write static pages into ss-php/public/assets)
flow admin_token_sub /dev/generatesecuretoken/x
# URLSpecialsMiddleware: ?flush on a live page (url-specials confirmation)
step anon_flush $AN $ANR "/about-us?flush=1"
flow admin_flush "/about-us?flush=1" doConfirm url-specials
flow admin_flush_refuse "/?flush" doRefuse url-specials
echo "== $ok OK, $fail DIFF"
