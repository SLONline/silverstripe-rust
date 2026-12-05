<?php
// Test CMS editor in ss_rust_test (group Content Authors). Run with SS_DATABASE_NAME=ss_rust_test.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Security\Member;
use SilverStripe\Security\Group;
if (getenv('SS_DATABASE_NAME') !== 'ss_rust_test') { fwrite(STDERR, "only for ss_rust_test\n"); exit(1); }
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    $email = 'editor@example.test';
    $m = Member::get()->filter('Email', $email)->first() ?: Member::create();
    $m->Email = $email;
    $m->FirstName = 'Test';
    $m->Surname = 'Editor';
    $m->changePassword('Rust-Test-Pass-2026');
    $m->write();
    $g = Group::get()->filter('Code', 'content-authors')->first();
    $g->Members()->add($m);
    echo "Member {$m->ID}\n";
});
