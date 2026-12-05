#!/bin/zsh
# Compares Security pages of PHP and Rust (ports from tools/env.sh) – tokens, session ids and times are masked.
# Usage: tools/login-compare.sh <path> [php-cookie-file] [rust-cookie-file] [curl args...]
source ${0:A:h}/env.sh
PHP=${PHP:-$PHP_URL}
RS=${RS:-$RS_URL}
u=$1; jp=${2:-/dev/null}; jr=${3:-/dev/null}; shift 3 2>/dev/null
T=$(mktemp -d)
mask() { sed -E 's/[0-9a-f]{40}/TOKEN/g;s/PHPSESSID=[0-9a-f]{32}/PHPSESSID=X/g;s/(reset|Date): .*/\1: N/I;s/remaining: [0-9]+/remaining: N/;s/etag: .*/etag: E/I' }
curl -s -D $T/hp -b $jp -c $jp "$@" "$PHP$u" | mask > $T/bp
curl -s -D $T/hr -b $jr -c $jr -H "Host: ${PHP#http://}" "$@" "$RS$u" | mask > $T/br
grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\):" $T/hp | mask | tr 'A-Z' 'a-z' | sort > $T/hp2
grep -iv "^\(content-length\|date\):" $T/hr | mask | tr 'A-Z' 'a-z' | sort > $T/hr2
if cmp -s $T/bp $T/br && cmp -s $T/hp2 $T/hr2; then echo "OK    $(head -1 $T/hp | tr -d '\r') $u"; r=0
else echo "DIFF  $u"; diff $T/hp2 $T/hr2; diff $T/bp $T/br | head -20; r=1; fi
rm -rf $T; exit $r
