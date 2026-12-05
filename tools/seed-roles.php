<?php
// Test roles and a subgroup for the group and role detail views in the Security admin: role "Content reviewer"
// (CMS_ACCESS_CMSMain, VIEW_DRAFT_CONTENT) on group "Senior Authors" (subgroup of Content Authors) and role
// "Admin only role" (OnlyAdminCanApply, SITETREE_GRANT_ACCESS) on Content Authors. Idempotent.
// Run with SS_DATABASE_NAME=ss_rust_test or a worktree slot DB (ss_rust_wt<N>).
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Security\Group;
use SilverStripe\Security\PermissionRole;
use SilverStripe\Security\PermissionRoleCode;
$db = getenv('SS_DATABASE_NAME');
if ($db !== 'ss_rust_test' && !preg_match('/^ss_rust_wt\d+$/', (string)$db)) { fwrite(STDERR, "only for ss_rust_test / ss_rust_wt<N>\n"); exit(1); }
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    $role = function (string $title, array $codes, bool $adminOnly) {
        $r = PermissionRole::get()->filter('Title', $title)->first() ?: PermissionRole::create();
        $r->Title = $title;
        $r->OnlyAdminCanApply = $adminOnly;
        $r->write();
        foreach ($codes as $code) {
            if (!$r->Codes()->filter('Code', $code)->exists()) {
                $c = PermissionRoleCode::create();
                $c->Code = $code;
                $c->RoleID = $r->ID;
                $c->write();
            }
        }
        return $r;
    };
    $reviewer = $role('Content reviewer', ['CMS_ACCESS_CMSMain', 'VIEW_DRAFT_CONTENT'], false);
    $adminOnly = $role('Admin only role', ['SITETREE_GRANT_ACCESS'], true);
    $authors = Group::get()->filter('Code', 'content-authors')->first();
    $senior = Group::get()->filter('Code', 'senior-authors')->first() ?: Group::create();
    $senior->Title = 'Senior Authors';
    $senior->Code = 'senior-authors';
    $senior->Description = 'Authors & <reviewers>';
    $senior->ParentID = $authors->ID;
    $senior->write();
    $senior->Roles()->add($reviewer);
    $authors->Roles()->add($adminOnly);
    echo "Roles {$reviewer->ID}, {$adminOnly->ID}; Group {$senior->ID}\n";
});
