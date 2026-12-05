#!/bin/zsh
# Effect of SiteConfig settings (CanViewType, CanEditType, CanCreateTopLevelType + groups) on the site and the CMS:
# for each state it sets SiteConfig directly in the DB, clears the PHP permission cache (tools/flush-permissions.php,
# the InheritedPermissions cache is persistent) and compares the cases via cms-compare.sh. Restores the DB at the end.
# Role nobody = not logged in.
# Usage: tools/settings-perm-flow.sh [state filter]
source ${0:A:h}/env.sh
cd $ROOT
setopt pipefail; T=$(mktemp -d); bad=0; mkdir $T/jars
$MYSQLDUMP $TEST_DB SiteConfig SiteConfig_ViewerGroups SiteConfig_EditorGroups SiteConfig_CreateTopLevelGroups \
  SiteConfig_ViewerMembers SiteConfig_EditorMembers SiteConfig_CreateTopLevelMembers 2>/dev/null > $T/base.sql
# log in once (admin, editor) – /Security/login is rate limited
JARS=$T/jars CASES=/dev/null tools/cms-compare.sh >/dev/null
flush() { SS_PHP=$SS_PHP SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" tools/flush-permissions.php }
COMMON="nobody /
nobody /about-us/
nobody /members-only/
editor /
editor /about-us/
admin /about-us/
editor /admin/pages/getsubtree?ID=0 -H 'X-Requested-With: XMLHttpRequest'
editor /admin/pages/treeview -H 'X-Requested-With: XMLHttpRequest'
editor /admin/pages/edit/show/2 -H 'X-Requested-With: XMLHttpRequest' -H 'X-Pjax: CurrentForm'
editor /admin/pages/add -H 'X-Requested-With: XMLHttpRequest' -H 'X-Pjax: CurrentForm'
admin /admin/pages/add -H 'X-Requested-With: XMLHttpRequest' -H 'X-Pjax: CurrentForm'
editor /admin/settings -H 'X-Requested-With: XMLHttpRequest' -H 'X-Pjax: CurrentForm'"
# name|SQL
STATES=(
  "LoggedInUsers everywhere|UPDATE SiteConfig SET CanViewType='LoggedInUsers',CanEditType='LoggedInUsers',CanCreateTopLevelType='LoggedInUsers'"
  "view only Administrators|UPDATE SiteConfig SET CanViewType='OnlyTheseUsers'; INSERT INTO SiteConfig_ViewerGroups (SiteConfigID,GroupID) VALUES (1,2)"
  "view only member editor|UPDATE SiteConfig SET CanViewType='OnlyTheseUsers'; INSERT INTO SiteConfig_ViewerMembers (SiteConfigID,MemberID) VALUES (1,2)"
  "edit only Administrators|UPDATE SiteConfig SET CanEditType='OnlyTheseUsers'; INSERT INTO SiteConfig_EditorGroups (SiteConfigID,GroupID) VALUES (1,2)"
  "edit Content Authors|UPDATE SiteConfig SET CanEditType='OnlyTheseUsers'; INSERT INTO SiteConfig_EditorGroups (SiteConfigID,GroupID) VALUES (1,1)"
  "top level only Administrators|UPDATE SiteConfig SET CanCreateTopLevelType='OnlyTheseUsers'; INSERT INTO SiteConfig_CreateTopLevelGroups (SiteConfigID,GroupID) VALUES (1,2)"
  "top level member editor|UPDATE SiteConfig SET CanCreateTopLevelType='OnlyTheseUsers'; INSERT INTO SiteConfig_CreateTopLevelMembers (SiteConfigID,MemberID) VALUES (1,2)"
)
for s in $STATES; do
  name=${s%%|*}; sql=${s#*|}
  [[ -n $1 && $name != *$1* ]] && continue
  $MYSQL $TEST_DB < $T/base.sql 2>/dev/null; $MYSQL $TEST_DB -e "$sql" 2>/dev/null; flush
  print -r -- $COMMON > $T/cases
  echo "== $name"; JARS=$T/jars CASES=$T/cases tools/cms-compare.sh | sed 's/^/   /' || bad=$((bad+1))
done
$MYSQL $TEST_DB < $T/base.sql 2>/dev/null; flush; rm -rf $T
echo "settings-perm: states with differences: $bad"
[ $bad = 0 ]
