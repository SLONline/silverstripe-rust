#!/bin/zsh
# Compare the CMS (/admin) between PHP and Rust: anonymous, editor (Content Authors).
# Section pages with forms (GridField, page tree…) are compared without the contents of <main>.
# Usage: tools/admin-compare.sh   (1 login on each side – PHP limit 10/min)
source ${0:A:h}/env.sh
cd $ROOT/tools
T=$(mktemp -d); jp=$T/jp; jr=$T/jr
ok=0; fail=0
step() { if ./login-compare.sh "$@" >$T/out; then ok=$((ok+1)); else fail=$((fail+1)); cat $T/out; fi }
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
login() { # $1 jar $2 url [$3 email $4 password]
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/Security/login" -o $T/lp
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" --data-urlencode "Email=${3:-editor@example.test}" \
    --data-urlencode "Password=${4:-Rust-Test-Pass-2026}" --data-urlencode "SecurityID=$(tok $T/lp)" \
    --data-urlencode "action_doLogin=Log in" "$2/Security/login/default/LoginForm"
}
# skeleton: the whole page except the contents of <main> (section forms come with FormSchema/GridField)
skel() {
  mask() { sed -E 's/[0-9a-f]{40}/TOKEN/g' | perl -0pe 's/<main(.*?)>.*?<\/main>/<main$1>MAIN<\/main>/s' }
  curl -s -D $T/hp -b $jp -c $jp "$PHP_URL$1" | mask > $T/bp
  curl -s -D $T/hr -b $jr -c $jr -H "Host: $PHP_HOST" "$RS_URL$1" | mask > $T/br
  grep -iv "^\(server\|x-powered-by\|transfer-encoding\|connection\|content-length\|date\|set-cookie\):" $T/hp | tr 'A-Z' 'a-z' | sort > $T/hp2
  grep -iv "^\(content-length\|date\|set-cookie\):" $T/hr | tr 'A-Z' 'a-z' | sort > $T/hr2
  if cmp -s $T/bp $T/br && cmp -s $T/hp2 $T/hr2; then ok=$((ok+1))
  else fail=$((fail+1)); echo "DIFF  skeleton $1"; diff $T/hp2 $T/hr2; diff $T/bp $T/br | head -20; fi
}

# anonymous: redirect to login with BackURL
for u in /admin /admin/ /admin/pages "/admin/pages?x=1&y=a%20b" /admin/security /admin/sudomode /admin/schema/EditForm /admin/nonexist; do
  step "$u" /dev/null /dev/null
done

login $jp $PHP_URL; login $jr $RS_URL
U=(
  /admin /admin/ /admin/index /admin/show /admin/show/5 /admin/Index /admin/SHOW /admin/AddForm /admin/index/1/2 "/admin/index?ID=3"
  /admin/nonexist /admin/foo/bar/baz /admin/ping /admin/LeftAndMain /admin/methodSchema /admin/EditForm /admin/BatchActionsForm
  /admin/index/1/2/3 /admin/schema /admin/schema/x /admin/schema/EditForm /admin/schema/EditForm/5 /admin/schema/BatchActionsForm
  /admin/schema/Menu /admin/sudomode /admin/modals /admin/historyviewer /admin/externallinks /admin/externallinks/index /admin/sudomode/foo
  /admin/security /admin/settings /admin/archive /admin/security/groups /admin/reports/foo /admin/pages/foo /admin/assets/foo
  /admin/myprofile/foo /admin/pages/edit/foo /admin/pages/settings/foo /admin/pages/history/foo /admin/assets-open/foo
)
# CMSMainAddForm (page, ajax listview dialog) and childfilter
ADD=(/admin/pages/add "/admin/pages/add?ParentID=1" "/admin/pages/add?ParentID=2&RecordType=SilverStripe%5CCMS%5CModel%5CVirtualPage"
  "/admin/pages/add?RecordType=Foo" "/admin/pages/childfilter?ParentID=1" "/admin/pages/childfilter?ParentID=999" /admin/pages/childfilter
  # TreeDropdownField::tree() (FormRequestHandler::handleField)
  /admin/pages/AddForm/field/ParentID/tree "/admin/pages/AddForm/field/ParentID/tree?format=json" "/admin/pages/AddForm/field/ParentID/tree?ID=6"
  "/admin/pages/AddForm/field/ParentID/tree?format=json&ID=6" "/admin/pages/AddForm/field/ParentID/tree/6?format=json"
  "/admin/pages/AddForm/field/ParentID/tree?format=json&search=se&flatList=1" "/admin/pages/AddForm/field/ParentID/tree?search=ab"
  "/admin/pages/AddForm/field/ParentID/tree?format=json&forceValue=8" "/admin/pages/AddForm/field/ParentID/tree?format=json&forceFullTree=1&ID=6"
  /admin/pages/AddForm/field/Foo/tree /admin/pages/AddForm/field/ParentID/bar /admin/pages/AddForm/x/y/z)
addf() { for u in $ADD; do step "$u" $jp $jr; step "$u" $jp $jr -H "X-Requested-With: XMLHttpRequest"; done }
for u in $U; do step "$u" $jp $jr; done
addf
for u in /admin/pages /admin/reports /admin/assets /admin/myprofile /admin/pages/edit /admin/assets-open; do skel $u; done

# administrator (SS_DEFAULT_ADMIN from the project .env): all sections in the menu
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
rm -f $jp $jr; login $jp $PHP_URL "$au" "$ap"; login $jr $RS_URL "$au" "$ap"
for u in /admin /admin/index /admin/settings/foo /admin/sudomode /admin/schema/EditForm; do step "$u" $jp $jr; done
addf
for u in /admin/pages /admin/security /admin/settings /admin/archive /admin/reports /admin/myprofile; do skel $u; done
# FormRequestHandler::getSchema() (`EditForm[/ID]/schema`) and FormSchemaController::schema() with schema/state
for u in /admin/settings/EditForm/schema /admin/settings/EditForm/1/schema /admin/settings/EditForm/schema/x /admin/settings/EditForm/SCHEMA \
  /admin/settings/EditForm/x /admin/pages/edit/EditForm/1/schema /admin/pages/edit/EditForm/1/x /admin/pages/edit/EditForm/1/schema/x \
  /admin/pages/edit/EditForm/999/schema /admin/pages/edit/EditForm/schema /admin/pages/EditForm/1/schema /admin/pages/settings/EditForm/1/schema \
  /admin/pages/history/EditForm/1/schema /admin/myprofile/EditForm/schema /admin/pages/edit/EditForm/abc \
  /admin/settings/schema/EditForm /admin/pages/schema/EditForm/1 /admin/pages/schema/EditForm/999 /admin/pages/schema/EditForm/abc \
  /admin/pages/settings/schema/EditForm/1 /admin/pages/history/schema/EditForm/1 /admin/myprofile/schema/EditForm; do
  step $u $jp $jr -H "X-Formschema-Request: schema,state"
done
for u in /admin/settings/EditForm/schema /admin/pages/edit/EditForm/1/schema /admin/pages/edit/EditForm/1/schema/x; do step $u $jp $jr -X POST; done
step /admin/settings/EditForm/schema $jp $jr
# ConfirmedPasswordField::strength() (Member Password in ItemEditForm)
sudo() { # SudoModeController::activate on jar $1
  curl -s -b $1 -c $1 -H "Host: $PHP_HOST" "$2/admin/pages" -o $T/pg
  curl -s -o /dev/null -b $1 -c $1 -H "Host: $PHP_HOST" -H "X-SecurityID: $(grep -o 'SecurityID":"[0-9a-f]*"' $T/pg | head -1 | sed 's/.*:"//;s/"//')" \
    --data-urlencode "Password=$ap" "$2/admin/sudomode/activate"
}
SU=/admin/security/users/EditForm/field/users/item/1/ItemEditForm/field/Password/strength
step $SU $jp $jr --data-raw '{"password":"abc"}'  # without sudo mode: read-only field
sudo $jp $PHP_URL; sudo $jr $RS_URL
step $SU $jp $jr
for d in '{"password":"abc"}' '{"password":"Rust-Test-Pass-2026"}' '{"password":""}' '{"password":12345}' '{"password":true}' \
  '{"password":null}' '{"password":[1]}' '{"password":1.5}' '{"x":1}' '[]' 'not-json' '{"password":"Größe café/ü"}'; do
  step $SU $jp $jr -H "Content-Type: application/json" --data-raw "$d"
done
step /admin/security/users/EditForm/field/users/item/1/ItemEditForm/field/Email/strength $jp $jr --data-raw '{"password":"a"}'
rm -rf $T
echo "admin: OK $ok, DIFF $fail"
[ $fail = 0 ]
