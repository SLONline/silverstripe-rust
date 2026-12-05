#!/bin/zsh
# Protected files with a logged-in editor: log in via Rust, Rust renders /protected-files (grants
# AssetStore_Grants into the shared session), then the same /assets/… URLs with the same session cookie
# are compared between PHP and Rust (status, headers, body). Also checks that PHP understands grants written by Rust.
cd ${0:A:h}; source ./env.sh
SESS=${SESS:-/Applications/MAMP/tmp/php}
T=$(mktemp -d); j=$T/j; touch $j; fail=0
curl -s -b $j -c $j -H "Host: $PHP_HOST" "$RS_URL/Security/login" -o $T/p
t=$(grep -o 'name="SecurityID" value="[0-9a-f]*"' $T/p | head -1 | sed 's/.*value="//;s/"//')
curl -s -o /dev/null -b $j -c $j -H "Host: $PHP_HOST" -X POST --data-urlencode "AuthenticationMethod=SilverStripe\\Security\\MemberAuthenticator\\MemberAuthenticator" \
  --data-urlencode "Email=editor@example.test" --data-urlencode "Password=Rust-Test-Pass-2026" \
  --data-urlencode "SecurityID=$t" --data-urlencode "action_doLogin=Log in" $RS_URL/Security/login/default/LoginForm
sid=$(awk '/PHPSESSID/{print $7}' $j)
[ -n "$sid" ] || { echo "login failed"; exit 1; }
m() { grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|date\|keep-alive\|accept-ranges\|last-modified\|etag\|content-length\):" $1 | tr -d '\r' | tr 'A-Z' 'a-z' | sort }
cmp_url() { # $1 = URL; PHP aj Rust s tou istou session
  curl -s -D $T/hp -o $T/bp -b $j "$PHP_URL$1"; curl -s -D $T/hr -o $T/br -b $j -H "Host: $PHP_HOST" "$RS_URL$1"
  if diff <(m $T/hp) <(m $T/hr) >/dev/null && cmp -s $T/bp $T/br; then echo "OK    $(head -1 $T/hp | tr -d '\r' | cut -d' ' -f2) $1"
  else echo "DIFF  $1"; diff <(m $T/hp) <(m $T/hr); cmp $T/bp $T/br; fail=$((fail+1)); fi
}
before=$(grep -o 'AssetStore_Grants|[^}]*}' $SESS/sess_$sid)
for u in /assets/Uploads/2d88ec3379/prot-members.png /assets/Uploads/7b0016fe53/prot-members.pdf; do cmp_url $u; done
curl -s -b $j -c $j -H "Host: $PHP_HOST" "$RS_URL/protected-files" -o $T/page
grants=$(grep -o 'AssetStore_Grants|[^}]*}' $SESS/sess_$sid)
echo "grants before: ${before:-none}"; echo "grants after: $grants"
[ -n "$grants" ] || fail=$((fail+1))
for u in /protected-files "/protected-files?stage=Stage" /assets/Uploads/2d88ec3379/prot-members.png \
  /assets/Uploads/2d88ec3379/prot-members__ResizedImageWzEyMCwxMjBd.png /assets/Uploads/7b0016fe53/prot-members.pdf \
  /assets/Uploads/c46ef52103/prot-draft.jpg "/assets/Uploads/c46ef52103/prot-draft.jpg?stage=Stage" /assets/Uploads/prot-members.png \
  /assets/Uploads/nope.jpg; do cmp_url $u; done
echo "differences: $fail"; rm -rf $T; [ $fail -eq 0 ]
