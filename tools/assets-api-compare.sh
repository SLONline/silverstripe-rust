#!/bin/zsh
# GET API and FormSchema of the Files section (AssetAdmin): fetch each URL in the list from PHP and Rust as admin
# (ajax + X-FormSchema-Request) and compare the status and masked body.
# Usage: JARS=<directory with ap/ar from cms-compare.sh> tools/assets-api-compare.sh [filter]
#   CASES=<file> (default tools/assets-api-cases.txt: line "name|URL[|role[|pjax]]", role admin/editor,
#   pjax = X-Pjax value instead of X-FormSchema-Request, "-" = neither)
cd ${0:A:h}; source ./env.sh
CASES=${CASES:-$PWD/assets-api-cases.txt}
[[ -n $JARS ]] || { echo "JARS=<directory with cookie jars> (JARS=… CASES=/dev/null tools/cms-compare.sh)"; exit 1; }
UA="curl/$(curl --version | head -1 | awk '{print $2}')"
T=$(mktemp -d); ok=0; fail=0
mask() { sed -E 's/[0-9a-f]{40}/TOKEN/g;s/[0-9]+ (sec|min|hour|day)s? ago/N ago/g' $1 }
while IFS='|' read -r name url role pjax; do
  [[ -z $name || $name == \#* ]] && continue
  [[ -n $1 && $name != *$1* ]] && continue
  [[ $role == editor ]] && { jp=$JARS/ep; jr=$JARS/er } || { jp=$JARS/ap; jr=$JARS/ar }
  h=(-A "$UA" -H "Host: $PHP_HOST" -H "X-Requested-With: XMLHttpRequest")
  case $pjax in
    '') h+=(-H "X-FormSchema-Request: schema,state,errors") ;;
    -) ;;
    *) h+=(-H "X-Pjax: $pjax") ;;
  esac
  a=$(curl -g -s -o $T/p -w "%{http_code}" -b $jp "${h[@]}" "$PHP_URL$url")
  b=$(curl -g -s -o $T/r -w "%{http_code}" -b $jr "${h[@]}" "$RS_URL$url")
  if [[ $a == $b ]] && cmp -s <(mask $T/p) <(mask $T/r); then echo "OK    $a $name"; ok=$((ok+1))
  else echo "DIFF  $a/$b $name  $url"; [[ -n $KEEP ]] && { mask $T/p > $KEEP/${name// /_}.php; mask $T/r > $KEEP/${name// /_}.rs }; fail=$((fail+1)); fi
done < $CASES
rm -rf $T
echo "OK $ok, DIFF $fail"
