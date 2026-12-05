#!/bin/zsh
# Security flows against PHP and Rust (ports from tools/env.sh): RequiredFields, logout confirmation,
# "Remember me" (alc_enc/alc_device), lost password with e-mail (tools/mail-sink.py) and password change.
# Compares status, headers, body and session files (tokens, times and ids masked) and the captured e-mails.
# Each flow (cookie jar) has its own Host <flow>-<run>.test so the /Security rate limit (10 per minute) does not slow it down.
# Changes the test DB ($TEST_DB): LoginAttempt, LoginSession, RememberLoginHash, MemberPassword and the editor's
# password, which is restored to the original (Rust-Test-Pass-2026) at the end.
cd ${0:A:h}; source ./env.sh
SESS=${SESS:-/Applications/MAMP/tmp/php}
EDITOR=editor@example.test; PASS=Rust-Test-Pass-2026
T=$(mktemp -d); fail=0; RUN=$RANDOM
jar() { echo $T/j$1$2 }   # jar <side p|r> <name>
mask() { sed -E "s/-$RUN\.test/.test/g" | sed -E 's/[0-9a-f]{40,128}/TOKEN/g;s/PHPSESSID=[0-9a-f]{32}/PHPSESSID=X/g;s/(expires=)[^;]*/\1N/I;s/^(date|x-ratelimit-reset): .*/\1: N/I;s/remaining: [0-9]+/remaining: N/;s/activeLoginSession\|i:[0-9]+/activeLoginSession|i:N/;s/s:[0-9]+:"TOKEN"/s:N:"TOKEN"/g;s/s:[0-9]+:"\$2y\$[^"]*"/s:N:"HASH"/g;s/[0-9]+%3ATOKEN/ID%3ATOKEN/' }
hdrs() { grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\):" $1 | tr -d '\r' | mask | tr 'A-Z' 'a-z' | sort }
sid() { awk '/PHPSESSID/{print $7}' $1 | tail -1 }
sess() { local s=$(sid $1); [ -n "$s" ] && cat $SESS/sess_$s 2>/dev/null | sed -E 's/(s:[0-9]+:"[^"]*";)/\1\n/g' | mask | sed -E 's/O:45:"SilverStripe.Core.Validation.ValidationResult"/VR/' }
tok() { local s=$(sid $1); [ -n "$s" ] && grep -o 'SecurityID|s:40:"[0-9a-f]*"' $SESS/sess_$s | sed 's/.*:"//;s/"//' }
# both <label> <jar> [curl args…] <path>; @TOK@ in the arguments = the side's SecurityID
both() {
  local label=$1 name=$2; shift 2; local host=$name-$RUN.test
  local p=${@[-1]}; local args=("${@[1,-2]}")
  for s in p r; do
    local url=$PHP_URL; [ $s = r ] && url=$RS_URL
    local j=$(jar $s $name); touch $j
    local t=$(tok $j); local a=("${(@)args//@TOK@/$t}"); [ -n "$DEBUG" ] && echo "  $s sid=$(sid $j) tok=$t" >&2
    curl -s -D $T/h$s -o $T/b$s -b $j -c $j -H "Host: $host" "${a[@]}" "$url${p//@HOST@/$host}"
  done
  local ok=1
  diff <(hdrs $T/hp) <(hdrs $T/hr) > $T/d1 || ok=0
  diff <(mask < $T/bp) <(mask < $T/br) > $T/d2 || ok=0
  diff <(sess $(jar p $name)) <(sess $(jar r $name)) > $T/d3 || ok=0
  if [ $ok = 1 ]; then echo "OK    $label $(head -1 $T/hp | tr -d '\r') $(grep -i '^location' $T/hp | tr -d '\r' | mask)"
  else echo "DIFF  $label"; cat $T/d1 $T/d3; head -20 $T/d2; fail=$((fail+1)); fi
}
mails() { ls $MAIL_DIR/$1/*.eml 2>/dev/null | wc -l | tr -d ' ' }
lastmail() { ls $MAIL_DIR/$1/*.eml | tail -1 }
mmask() { perl -0pe 's/=\r?\n//g' | sed -E "s/-$RUN\.test/.test/g" | sed -E 's/^(Message-ID|Date): .*/\1: N/;s/boundary=[A-Za-z0-9_-]{8}/boundary=B/;s/^--[A-Za-z0-9_-]{8}(--)?$/--B\1/' }
resettoken() { perl -0pe 's/=\r?\n//g' $1 | grep -o 't=3D[0-9a-f]*' | head -1 | sed 's/t=3D//' }
M=("${MYSQL[@]}" -N $TEST_DB)
SAVED=$($M -e "select concat_ws('|', Password, Salt, PasswordEncryption) from Member where Email='$EDITOR'" 2>/dev/null)

echo "— RequiredFields"
both "login GET" a /Security/login
both "login POST empty" a -X POST -d "Email=&Password=&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "login after error" a /Security/login
both "login POST without password" a -X POST -d "Email=a%40b.c&Password=&Remember=1&BackURL=%2Fabout-us&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "login after error 2" a /Security/login
both "login bad token" a -X POST -d "Email=x%40y.z&Password=p&SecurityID=bad&action_doLogin=Log+in" /Security/login/default/LoginForm
both "login after bad token" a /Security/login
both "login without token" a -X POST -d "Email=x%40y.z&Password=p&action_doLogin=Log+in" /Security/login/default/LoginForm
echo "— Ajax validation (form as HTML, errors as JSON)"
both "login GET" x /Security/login
both "ajax POST empty" x -X POST -H "X-Requested-With: XMLHttpRequest" -d "Email=&Password=&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "ajax POST empty JSON" x -X POST -H "X-Requested-With: XMLHttpRequest" -H "Accept: application/json" -d "Email=&Password=&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "login after ajax error" x /Security/login

echo "— Logged-in member"
both "login GET" k /Security/login
both "login editor" k -X POST -d "Email=editor%40example.test&Password=$PASS&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "login logged in" k /Security/login
both "lostpassword logged in" k /Security/lostpassword
both "changepassword logged in" k /Security/changepassword
both "change: wrong current password" k -X POST -d "Password%5B_CurrentPassword%5D=wrong&Password%5B_Password%5D=a&Password%5B_ConfirmPassword%5D=a&SecurityID=@TOK@&action_doChangePassword=Change+Password" /Security/changepassword/ChangePasswordForm
both "change: form after wrong password" k /Security/changepassword
both "change: without current password" k -X POST -d "Password%5B_Password%5D=a&Password%5B_ConfirmPassword%5D=a&SecurityID=@TOK@&action_doChangePassword=Change+Password" /Security/changepassword/ChangePasswordForm
both "change: form without current" k /Security/changepassword

echo "— Lost password"
both "lostpassword GET" l /Security/lostpassword
both "lostpassword empty" l -X POST -d "Email=&SecurityID=@TOK@&action_forgotPassword=Send" /Security/lostpassword/lostPasswordForm
both "lostpassword after error" l /Security/lostpassword
both "lostpassword invalid e-mail" l -X POST -d "Email=notanemail&SecurityID=@TOK@&action_forgotPassword=Send" /Security/lostpassword/lostPasswordForm
both "lostpassword after error 2" l /Security/lostpassword
both "lostpassword non-existent" l -X POST -d "Email=nobody%40example.test&SecurityID=@TOK@&action_forgotPassword=Send" /Security/lostpassword/lostPasswordForm
both "passwordsent" l /Security/lostpassword/passwordsent
both "changepassword not logged in" c /Security/changepassword
both "changepassword bad token" c "/Security/changepassword?m=2&t=abc"

echo "— Password reset by e-mail (whole PHP flow, then Rust)"
host=reset-$RUN.test
for s in p r; do
  url=$PHP_URL; side=php; [ $s = r ] && { url=$RS_URL; side=rust; }
  j=$(jar $s reset); touch $j; before=$(mails $side)
  curl -s -o /dev/null -b $j -c $j -H "Host: $host" $url/Security/lostpassword
  curl -s -D $T/h1$s -o /dev/null -b $j -c $j -H "Host: $host" -X POST -d "Email=editor%40example.test&SecurityID=$(tok $j)&action_forgotPassword=Send" $url/Security/lostpassword/lostPasswordForm
  if [ $(mails $side) = $before ]; then echo "DIFF  $side: e-mail was not captured"; fail=$((fail+1)); continue; fi
  cp $(lastmail $side) $T/mail$s; t=$(resettoken $T/mail$s)
  curl -s -D $T/h2$s -o /dev/null -b $j -c $j -H "Host: $host" "$url/Security/changepassword?m=2&t=$t"
  th=$(grep -i '^location' $T/h2$s | grep -o 'th=[0-9a-f]*' | sed 's/th=//')
  curl -s -D $T/h3$s -o $T/b3$s -b $j -c $j -H "Host: $host" "$url/Security/changepassword?th=$th"
  cp $SESS/sess_$(sid $j) $T/s3$s 2>/dev/null
  curl -s -D $T/h4$s -o /dev/null -b $j -c $j -H "Host: $host" -X POST -d "Password%5B_Password%5D=a&Password%5B_ConfirmPassword%5D=b&SecurityID=$(tok $j)&action_doChangePassword=Change+Password" $url/Security/changepassword/ChangePasswordForm
  curl -s -D $T/h5$s -o $T/b5$s -b $j -c $j -H "Host: $host" "$url/Security/changepassword"
  curl -s -D $T/h6$s -o /dev/null -b $j -c $j -H "Host: $host" -X POST -d "Password%5B_Password%5D=short&Password%5B_ConfirmPassword%5D=short&SecurityID=$(tok $j)&action_doChangePassword=Change+Password" $url/Security/changepassword/ChangePasswordForm
  curl -s -D $T/h7$s -o $T/b7$s -b $j -c $j -H "Host: $host" "$url/Security/changepassword"
  np="Flow-$RANDOM$RANDOM-$s-Xy9!q"
  curl -s -D $T/h8$s -o /dev/null -b $j -c $j -H "Host: $host" -X POST --data-urlencode "Password[_Password]=$np" --data-urlencode "Password[_ConfirmPassword]=$np" -d "SecurityID=$(tok $j)&action_doChangePassword=Change+Password" $url/Security/changepassword/ChangePasswordForm
  sess $j > $T/s8$s
  $M -e "select concat_ws('|', ifnull(AutoLoginHash,'NULL'), ifnull(AutoLoginTempHash,'NULL'), PasswordEncryption, ifnull(PasswordExpiry,'NULL'), FailedLoginCount) from Member where ID=2" 2>/dev/null > $T/db$s
done
cmpf() { if diff <(eval "$2 $T/${3}p" | mask) <(eval "$2 $T/${3}r" | mask) > $T/dd; then
    [ $2 = hdrs ] && info=" $(head -1 $T/${3}p | tr -d '\r') $(grep -i '^location' $T/${3}p | tr -d '\r' | mask)" || info=""; echo "OK    $1$info"; else echo "DIFF  $1"; head -30 $T/dd; fail=$((fail+1)); fi }
cmpf "reset e-mail" "mmask <" mail
cmpf "reset POST" hdrs h1
cmpf "changepassword ?m&t" hdrs h2
cmpf "changepassword ?th" hdrs h3
cmpf "changepassword ?th body" cat b3
cmpf "changepassword ?th session" "sed -E 's/(s:[0-9]+:\"[^\"]*\";)/\1\n/g' <" s3
cmpf "change: passwords do not match" hdrs h4
cmpf "change: form after error" cat b5
cmpf "change: weak password" hdrs h6
cmpf "change: form after weak" cat b7
cmpf "change: OK" hdrs h8
cmpf "change: session" cat s8
cmpf "change: Member in DB" cat db

# restore the editor's password
$M -e "update Member set Password='${SAVED%%|*}', Salt='$(echo $SAVED | cut -d'|' -f2)', PasswordEncryption='${SAVED##*|}' where Email='$EDITOR'" 2>/dev/null

echo "— Remember me"
# whole flow first on PHP, then on Rust: logout deletes the LoginSession and with it the RememberLoginHash, which
# the other side would otherwise find in the shared DB (LoginSession::find by IP, UA and member)
host=alc-$RUN.test
for s in p r; do
  url=$PHP_URL; [ $s = r ] && url=$RS_URL
  lj=$(jar $s m); touch $lj
  curl -s -o /dev/null -b $lj -c $lj -H "Host: m-$RUN.test" "$url/Security/login"
  curl -s -D $T/l$s -o $T/lb$s -b $lj -c $lj -H "Host: m-$RUN.test" -X POST -d "AuthenticationMethod=x&Email=editor%40example.test&Password=$PASS&Remember=1&BackURL=%2Fabout-us&SecurityID=$(tok $lj)&action_doLogin=Log+in" "$url/Security/login/default/LoginForm"
  sess $lj > $T/ls$s
  c=$(grep -i '^set-cookie: alc_' $T/l$s | sed -E 's/^set-cookie: ([^;]*);.*/\1/I' | tr -d '\r' | tail -2 | paste -sd';' -)
  echo $c > $T/alc$s
  j=$(jar $s alc); touch $j
  # curl sends secure cookies only over https, so the whole Cookie header is set by hand (-c without -b forgets the old session)
  # ck runs in a subshell, so cur is updated via upd in the main shell
  cur=; upd() { local i=$(sid $j); [ -n "$i" ] && cur=$i }; ck() { echo "${cur:+PHPSESSID=$cur; }${c//;/; }" }
  stok() { grep -o 'SecurityID|s:40:"[0-9a-f]*"' $SESS/sess_$cur | sed 's/.*:"//;s/"//' }
  curl -s -D $T/a1$s -o $T/ab1$s -c $j -H "Host: $host" -H "Cookie: $(ck)" "$url/Security/login"
  grep -c "logged in as" $T/ab1$s >> $T/as1$s; sess $j >> $T/as1$s
  upd; curl -s -D $T/a2$s -o $T/ab2$s -c $j -H "Host: $host" -H "Cookie: $(ck)" "$url/Security/logout"
  grep -c 'action_doLogout' $T/ab2$s >> $T/as1$s; upd
  upd; curl -s -D $T/a3$s -o $T/ab3$s -c $j -H "Host: $host" -H "Cookie: $(ck)" -X POST -d "BackURL=%2F&SecurityID=$(stok)&action_doLogout=Log+out" "$url/Security/logout?SecurityID=$(stok)"
  $M -e "select count(*) from RememberLoginHash where DeviceID='${${c#*alc_device=}%%;*}'" 2>/dev/null > $T/ad$s
done
cmpf "login with Remember" hdrs l
cmpf "login with Remember session" cat ls
cmpf "cookie login" hdrs a1
cmpf "cookie login body" cat ab1
cmpf "cookie login session" cat as1
cmpf "logout confirmation" hdrs a2
cmpf "logout confirmation body" cat ab2
cmpf "logout POST" hdrs a3
cmpf "RememberLoginHash deleted" cat ad

echo "— Expired password (PasswordExpirationMiddleware: without the redirect the member is not logged in)"
EXP=$($M -e "select ifnull(PasswordExpiry,'NULL') from Member where Email='$EDITOR'" 2>/dev/null)
$M -e "update Member set PasswordExpiry='2000-01-01' where Email='$EDITOR'" 2>/dev/null
both "login GET" e /Security/login
both "login expired" e -X POST -d "Email=editor%40example.test&Password=$PASS&SecurityID=@TOK@&action_doLogin=Log+in" /Security/login/default/LoginForm
both "password change after expiry" e /Security/changepassword
both "login page after expiry" e /Security/login
both "admin after expiry" e /admin/pages
if [ "$EXP" = NULL ]; then $M -e "update Member set PasswordExpiry=NULL where Email='$EDITOR'" 2>/dev/null
else $M -e "update Member set PasswordExpiry='$EXP' where Email='$EDITOR'" 2>/dev/null; fi

echo "differences: $fail"; [ -n "$KEEP" ] || rm -rf $T; [ $fail -eq 0 ]
