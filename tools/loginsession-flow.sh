#!/bin/zsh
# session-manager PHP vs Rust: LoginSessionController (DELETE /loginsession/$ID and the remove action) with a logged-in
# member – bad token, bad ID, another member's session, revoking another own session (the second login loses
# its login, LoginSessionMiddleware), logout (LogOutAuthenticationHandler deletes the LoginSession).
# Compares status, Content-Type, body and LoginSession rows (IDs and times masked). 3 logins per side.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d); ok=0; bad=0
UA="Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.2 Safari/605.1.15"
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
login() { # $1 jar $2 url $3 email $4 password $5 user agent
  curl -s -A "$5" -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/lp
  curl -s -A "$5" -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" --data-urlencode "Password=$4" \
    --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
token() { curl -s -A "$UA" -b $1 -c $1 -H "Host: $PHP_HOST" "$2/admin/pages" | grep -o 'SecurityID":"[0-9a-f]*"' | head -1 | sed 's/.*:"//;s/"//' }
last_session() { $MYSQL -N $TEST_DB -e "SELECT MAX(ID) FROM LoginSession" 2>/dev/null }
rows() { $MYSQL -N $TEST_DB -e "SELECT MemberID, IPAddress, UserAgent, Persistent FROM LoginSession ORDER BY ID" 2>/dev/null }
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
reset() { $MYSQL $TEST_DB < $T/base.sql 2>/dev/null }
side() { # $1 p|r → output $T/$1.out
  local url=$PHP_URL; [[ $1 == r ]] && url=$RS_URL
  local o=$T/$1.out; reset; rm -f $T/$1?.jar(N)
  login $T/$1a.jar $url "$au" "$ap" "$UA"; local mine=$(last_session)
  login $T/$1b.jar $url "$au" "$ap" "curl/second"; local other=$(last_session)
  login $T/$1e.jar $url editor@example.test Rust-Test-Pass-2026 "$UA"; local editors=$(last_session)
  local t=$(token $T/$1a.jar $url)
  req() { # name, method, path, [token header]
    local name=$1 m=$2 p=$3; shift 3
    echo "== $name" >> $o
    curl -s -A "$UA" -X $m -D $T/h -b $T/$1a.jar -c $T/$1a.jar -H "Host: $PHP_HOST" "$@" "$url$p" > $T/b
    { head -1 $T/h | tr -d '\r'; grep -iE '^(content-type|location):' $T/h | tr -d '\r' | tr 'A-Z' 'a-z'; sed -E 's/[0-9a-f]{40}/TOKEN/g' $T/b | head -c 300; echo } >> $o
  }
  req "no token" DELETE /loginsession/$other
  req "bad token" DELETE /loginsession/$other -H "X-SecurityID: bad"
  req "non-numeric ID" DELETE /loginsession/abc -H "X-SecurityID: $t"
  req "non-existent ID" DELETE /loginsession/999999 -H "X-SecurityID: $t"
  req "another member's session" DELETE /loginsession/$editors -H "X-SecurityID: $t"
  req "remove with token in query" GET "/loginsession/remove/$editors?SecurityID=$t"
  rows >> $o
  req "another own session" DELETE /loginsession/$other -H "X-SecurityID: $t"
  rows >> $o
  echo "== second login after revocation" >> $o
  curl -s -A "curl/second" -o /dev/null -w "%{http_code} %{redirect_url}\n" -b $T/$1b.jar -c $T/$1b.jar -H "Host: $PHP_HOST" "$url/admin/pages" >> $o
  echo "== logout" >> $o
  local te=$(token $T/$1e.jar $url)
  curl -s -A "$UA" -o /dev/null -w "%{http_code} %{redirect_url}\n" -b $T/$1e.jar -c $T/$1e.jar -H "Host: $PHP_HOST" "$url/Security/logout?SecurityID=$te" >> $o
  curl -s -A "$UA" -o /dev/null -w "%{http_code} %{redirect_url}\n" -b $T/$1e.jar -c $T/$1e.jar -H "Host: $PHP_HOST" "$url/admin/pages" >> $o
  rows >> $o
  sed -i "" -E "s#$url#URL#g;s#http://$PHP_HOST#URL#g" $o
}
side p; side r
python3 - $T/p.out $T/r.out <<'PY'
import sys
p = open(sys.argv[1]).read().split('== '); r = open(sys.argv[2]).read().split('== ')
ok = bad = 0
for a, b in zip(p, r):
    if not a: continue
    title = a.splitlines()[0]
    if a == b: ok += 1; print('OK   ', title)
    else:
        bad += 1; print('DIFF ', title); import difflib; print('\n'.join(difflib.unified_diff(a.splitlines(), b.splitlines(), lineterm='', n=0)))
print(f'differences: {bad} (OK {ok})')
PY
reset
rm -rf $T
