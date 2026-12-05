#!/bin/zsh
# Full login flow against PHP and Rust (ports from tools/env.sh): each server has its own cookie jar;
# both the responses (tools/login-compare.sh) and the session file contents are compared.
# Writes to the test DB ($TEST_DB) (LoginAttempt, Member, LoginSession).
cd ${0:A:h}; source ./env.sh
SESS=${SESS:-/Applications/MAMP/tmp/php}
T=$(mktemp -d); jp=$T/jp; jr=$T/jr; touch $jp $jr
fail=0
step() { ./login-compare.sh "$@" || fail=$((fail+1)); }
sess() { # compares the session files of both servers
  sp=$(awk '/PHPSESSID/{print $7}' $jp); sr=$(awk '/PHPSESSID/{print $7}' $jr)
  a=$(cat $SESS/sess_$sp 2>/dev/null | sed -E 's/[0-9a-f]{40}/TOKEN/g;s/activeLoginSession\|i:[0-9]+/activeLoginSession|i:N/')
  b=$(cat $SESS/sess_$sr 2>/dev/null | sed -E 's/[0-9a-f]{40}/TOKEN/g;s/activeLoginSession\|i:[0-9]+/activeLoginSession|i:N/')
  if [ "$a" = "$b" ]; then echo "OK    session: $a"; else echo "DIFF  session"; echo " php: $a"; echo "rust: $b"; fail=$((fail+1)); fi
}
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
post() { # $1 = password
  curl -s -b $jp -c $jp "$PHP_URL/Security/login?BackURL=%2Fabout-us" -o $T/pp; tp=$(tok $T/pp)
  curl -s -b $jr -c $jr -H "Host: $PHP_HOST" "$RS_URL/Security/login?BackURL=%2Fabout-us" -o $T/rp; tr=$(tok $T/rp)
  for s in p r; do
    if [ $s = p ]; then t=$tp; j=$jp; url=$PHP_URL; h=(); else t=$tr; j=$jr; url=$RS_URL; h=(-H "Host: $PHP_HOST"); fi
    curl -s -D $T/h$s -o /dev/null -b $j -c $j $h -X POST --data-urlencode "AuthenticationMethod=SilverStripe\\Security\\MemberAuthenticator\\MemberAuthenticator" \
      --data-urlencode "Email=editor@example.test" --data-urlencode "Password=$1" ${=2} \
      --data-urlencode "SecurityID=$t" --data-urlencode "action_doLogin=Log in" $url/Security/login/default/LoginForm
  done
  m() { grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|x-ratelimit-reset\):" $1 | sed -E 's/PHPSESSID=[0-9a-f]{32}/PHPSESSID=X/;s/remaining: [0-9]+/remaining: N/' | tr 'A-Z' 'a-z' | sort }
  if diff <(m $T/hp) <(m $T/hr) >/dev/null; then echo "OK    POST $(head -1 $T/hp | tr -d '\r') $(grep -i '^location' $T/hp | tr -d '\r')"; else echo "DIFF  POST"; diff <(m $T/hp) <(m $T/hr); fail=$((fail+1)); fi
}
step "/Security/login?BackURL=%2Fabout-us" $jp $jr; sess
post wrong-password; sess
step "/Security/login" $jp $jr; sess
post wrong-password "--data-urlencode BackURL=/about-us"; sess
post Rust-Test-Pass-2026 "--data-urlencode BackURL=/about-us"; sess
step "/Security/login" $jp $jr; sess
tp=$(awk -F'"' '/SecurityID/{print}' $SESS/sess_$(awk '/PHPSESSID/{print $7}' $jp) | grep -o '[0-9a-f]\{40\}' | head -1)
tr=$(grep -o '[0-9a-f]\{40\}' $SESS/sess_$(awk '/PHPSESSID/{print $7}' $jr) | head -1)
curl -s -D $T/lp -o /dev/null -b $jp -c $jp "$PHP_URL/Security/logout?SecurityID=$tp"
curl -s -D $T/lr -o /dev/null -b $jr -c $jr -H "Host: $PHP_HOST" "$RS_URL/Security/logout?SecurityID=$tr"
m() { grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|x-ratelimit-reset\):" $1 | sed -E 's/remaining: [0-9]+/remaining: N/' | tr 'A-Z' 'a-z' | sort }
if diff <(m $T/lp) <(m $T/lr) >/dev/null; then echo "OK    logout $(grep -i '^location' $T/lp | tr -d '\r')"; else echo "DIFF  logout"; diff <(m $T/lp) <(m $T/lr); fail=$((fail+1)); fi
echo "differences: $fail"; rm -rf $T; [ $fail -eq 0 ]
