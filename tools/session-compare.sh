#!/bin/zsh
# Logs in to both PHP and Rust (ports from tools/env.sh) as editor@example.test and compares the given URLs
# with the logged-in session (tools/login-compare.sh). Usage: tools/session-compare.sh /about-us '/about-us?stage=Stage' ...
cd ${0:A:h}; source ./env.sh
T=$(mktemp -d); jp=$T/jp; jr=$T/jr; touch $jp $jr
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
login() { # $1 jar $2 base
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/l; t=$(tok $T/l)
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" -X POST --data-urlencode "Email=editor@example.test" \
    --data-urlencode "Password=Rust-Test-Pass-2026" --data-urlencode "SecurityID=$t" --data-urlencode "action_doLogin=Log in" \
    "$2/Security/login/default/LoginForm"
}
login $jp $PHP_URL & login $jr $RS_URL & wait
fail=0
for u in "$@"; do ./login-compare.sh "$u" $jp $jr || fail=$((fail+1)); done
echo "total differences: $fail"; rm -rf $T; [ $fail -eq 0 ]
