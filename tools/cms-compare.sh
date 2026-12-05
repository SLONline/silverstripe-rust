#!/bin/zsh
# Compare the read-only parts of the CMS (PJAX fragments, page tree, GridField) between PHP and Rust.
# Logs in as SS_DEFAULT_ADMIN (and editor), cases in tools/cms-cases.txt:
#   <role> <path> [curl arguments…]   (role: admin | editor; # comment)
# Usage: tools/cms-compare.sh [filter]   VERBOSE=1 shows the whole diff, DUMP=<directory> saves the bodies
source ${0:A:h}/env.sh
cd $ROOT/tools
# JARS=<directory> keeps logged-in sessions between runs (rate limit /Security/login)
T=${JARS:-$(mktemp -d)}
ok=0; fail=0
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
login() { # $1 jar $2 url $3 email $4 password; on 429 (rate limit /Security/login, both PHP and Rust) wait and retry
  local i
  for i in 1 2 3; do
    [[ $(curl -s -w '%{http_code}' -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/lp) != 429 ]] && break
    sleep 61
  done
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=$3" --data-urlencode "Password=$4" \
    --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
# tokens, uniqid() SudoModePasswordField, report, print and export times
mask() { sed -E 's/[0-9a-f]{40}/TOKEN/g;s/SudoModePasswordField-[0-9a-f]{13}/SudoModePasswordField-X/g;s/PHPSESSID=[0-9a-f]{32}/PHPSESSID=X/g;s/[0-9]{2}\\?\/[0-9]{2}\\?\/[0-9]{4} [0-9]{2}:[0-9]{2}:[0-9]{2}/DATETIME/g;s/Printed at [^<]*/Printed at X/;s/export-[0-9-]{16}\.csv/export-X.csv/g;s/edit\/show\/-[0-9]+/edit\/show\/-RANDOM/g' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
if [[ ! -s $T/ap ]]; then
login $T/ap $PHP_URL "$au" "$ap"; login $T/ar $RS_URL "$au" "$ap"
login $T/ep $PHP_URL editor@example.test Rust-Test-Pass-2026; login $T/er $RS_URL editor@example.test Rust-Test-Pass-2026
fi
while IFS= read -r line; do
  [[ -z $line || $line == \#* ]] && continue
  [[ -n $1 && $line != *$1* ]] && continue
  setopt localoptions noglob; eval "args=($line)"; role=$args[1]; u=$args[2]; extra=(${args[3,-1]})
  jp=$T/${role[1]}p; jr=$T/${role[1]}r
  # @TOKEN@ in a case: SecurityID of the logged-in session (from admin/pages)
  ep=("${extra[@]}"); er=("${extra[@]}"); up=$u; ur=$u
  if [[ $line == *@TOKEN@* ]]; then
    curl -s -b $jp -c $jp "$PHP_URL/admin/pages" -o $T/tp; curl -s -b $jr -c $jr -H "Host: $PHP_HOST" "$RS_URL/admin/pages" -o $T/tr
    jt() { grep -o '"SecurityID":"[0-9a-f]*"' $1 | head -1 | cut -d'"' -f4 }; kp=$(jt $T/tp); kr=$(jt $T/tr); ep=("${(@)extra//@TOKEN@/$kp}"); er=("${(@)extra//@TOKEN@/$kr}"); up=${u//@TOKEN@/$kp}; ur=${u//@TOKEN@/$kr}
  fi
  curl -s -D $T/hp -b $jp -c $jp $ep "$PHP_URL$up" | mask > $T/bp
  curl -s -D $T/hr -b $jr -c $jr -H "Host: $PHP_HOST" $er "$RS_URL$ur" | mask > $T/br
  grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|set-cookie\):" $T/hp | mask | tr 'A-Z' 'a-z' | sort > $T/hp2
  grep -iv "^\(content-length\|date\|set-cookie\):" $T/hr | mask | tr 'A-Z' 'a-z' | sort > $T/hr2
  # ETag hashes a body with a token (masked above): it differs by itself
  if grep -q TOKEN $T/bp; then sed -i '' '/^etag:/d' $T/hp2 $T/hr2; fi
  n=$((ok+fail+1))
  # DUMP=<directory> saves the response bodies (<n>.php, <n>.rs)
  [[ -n $DUMP ]] && { cp $T/bp $DUMP/$n.php; cp $T/br $DUMP/$n.rs; }
  if cmp -s $T/bp $T/br && cmp -s $T/hp2 $T/hr2; then ok=$((ok+1))
  else fail=$((fail+1)); echo "DIFF  $line"; diff $T/hp2 $T/hr2 | head -${VERBOSE:+400}${VERBOSE:-10}
    diff <(fold -w 200 $T/bp) <(fold -w 200 $T/br) | head -${VERBOSE:+400}${VERBOSE:-20}; fi
done < ${CASES:-cms-cases.txt}
[[ -z $JARS ]] && rm -rf $T
echo "cms: OK $ok, DIFF $fail"
[ $fail = 0 ]
