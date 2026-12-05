#!/bin/zsh
# AllowedHostsMiddleware + TrustedProxyMiddleware PHP vs Rust: starts a temporary PHP (php -S) and Rust server
# with SS_ALLOWED_HOSTS / SS_TRUSTED_PROXY_IPS on ports PHP_PORT+8 / +9 and compares status, Location and body.
# Usage: tools/hosts-compare.sh
source ${0:A:h}/env.sh
O=$ROOT/out/hosts; mkdir -p $O; rm -f $O/*(N)
PP=$((PHP_PORT+8)); RP=$((PHP_PORT+9))
ALLOWED="good.test, 127.0.0.1:$PP, 127.0.0.1:$RP"
TRUSTED="127.0.0.1"
SS_ALLOWED_HOSTS=$ALLOWED SS_TRUSTED_PROXY_IPS=$TRUSTED SS_DATABASE_NAME=$TEST_DB \
  $PHPDIR/php -c "$INI" -S 127.0.0.1:$PP -t $SS_PHP/public $SS_PHP/public/index.php > $O/php.log 2>&1 & PPID_=$!
SS_ALLOWED_HOSTS=$ALLOWED SS_TRUSTED_PROXY_IPS=$TRUSTED SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB LISTEN=127.0.0.1:$RP \
  ./target/release/ss-rust > $O/rust.log 2>&1 & RPID_=$!
trap 'kill $PPID_ $RPID_ 2>/dev/null' EXIT
sleep 2
ok=0; fail=0
c() { # $1 name, then curl arguments
  local n=$1; shift
  for side in php rs; do
    local port=$([ $side = php ] && echo $PP || echo $RP)
    curl -s -o $O/$n.$side.b -w '%{http_code} %{redirect_url}\n' "$@" "http://127.0.0.1:$port/about-us/" | sed "s/:$port//" > $O/$n.$side.s
    sed -i '' "s/:$port//g" $O/$n.$side.b
  done
  if cmp -s $O/$n.php.s $O/$n.rs.s && cmp -s $O/$n.php.b $O/$n.rs.b; then ok=$((ok+1)); echo "OK   $n $(cat $O/$n.php.s)"
  else fail=$((fail+1)); echo "DIFF $n"; diff $O/$n.php.s $O/$n.rs.s; diff $O/$n.php.b $O/$n.rs.b | head -5; fi
}
c allowed -H 'Host: good.test'
c bad-host -H 'Host: evil.test'
c forwarded-host -H 'Host: evil.test' -H 'X-Forwarded-Host: good.test, other'
c forwarded-bad -H 'Host: good.test' -H 'X-Forwarded-Host: evil.test'
c forwarded-empty -H 'Host: good.test' -H 'X-Forwarded-For: 8.8.8.8'
c forwarded-proto -H 'Host: good.test' -H 'X-Forwarded-Proto: https'
echo "== $ok OK, $fail DIFF"
