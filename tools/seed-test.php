<?php
// Fills the test DB (SS_DATABASE_NAME=ss_rust_test) with content for verifying the Rust frontend.
// Run: SS_DATABASE_NAME=ss_rust_test php tools/seed-test.php (SS_PHP = the PHP project, default ../ss-php next to this repo)
if (getenv('SS_DATABASE_NAME') !== 'ss_rust_test') { fwrite(STDERR, "only for ss_rust_test\n"); exit(1); }
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';

use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\CMS\Model\SiteTree;
use SilverStripe\CMS\Model\RedirectorPage;
use SilverStripe\CMS\Model\VirtualPage;
use SilverStripe\ORM\DataObject;
use SilverStripe\Versioned\Versioned;

$kernel = new CoreKernel(BASE_PATH);
$app = new HTTPApplication($kernel);
$app->execute(new HTTPRequest('GET', '/'), function () {
    Versioned::set_stage(Versioned::DRAFT);
    if (SiteTree::get()->filter('URLSegment', 'services')->exists()) { echo "already seeded\n"; return; }

    $mk = function ($class, $fields, $publish = true) {
        $p = $class::create();
        foreach ($fields as $k => $v) { $p->$k = $v; }
        $p->write();
        if ($publish) { $p->publishSingle(); }
        return $p;
    };
    $about = SiteTree::get()->filter('URLSegment', 'about-us')->first();

    $services = $mk('Page', ['Title' => 'Services', 'Content' => '<p>Our services.</p>', 'Sort' => 10]);
    $web = $mk('Page', ['Title' => 'Web Design', 'ParentID' => $services->ID, 'Content' => '<p>Web design.</p>']);
    $mk('Page', ['Title' => 'Responsive Layouts', 'ParentID' => $web->ID, 'Content' => '<p>Level three.</p>']);
    $mk('Page', ['Title' => 'Grids & Columns', 'ParentID' => $web->ID]);
    $mk('Page', ['Title' => "Tom's \"best\" <hosting>", 'MenuTitle' => 'Hosting & <Domains>', 'URLSegment' => 'hosting', 'ParentID' => $services->ID]);
    $mk('Page', ['Title' => 'Secret Child', 'ParentID' => $services->ID, 'ShowInMenus' => 0]);
    $mk('Page', ['Title' => 'Größe café über', 'Content' => '<p>Unicode &amp; entity &copy; – “quotes”</p>', 'Sort' => 11]);

    $mk('Page', [
        'Title' => 'Links Page', 'Sort' => 12,
        'Content' => '<p>See <a href="[sitetree_link,id=' . $services->ID . ']">services</a>, '
            . '<a href="[sitetree_link id=' . $web->ID . ']">web</a>, '
            . '<a href="[sitetree_link,id=9999]">missing</a> and [unknown_code foo="bar"] text.</p>',
        'MetaDescription' => 'Meta "description" & more',
        'ExtraMeta' => '<meta name="robots" content="noindex">',
    ]);
    $mk(RedirectorPage::class, ['Title' => 'Go To Services', 'RedirectionType' => 'Internal', 'LinkToID' => $services->ID, 'Sort' => 13]);
    $mk(RedirectorPage::class, ['Title' => 'External Link', 'RedirectionType' => 'External', 'ExternalURL' => 'https://www.silverstripe.org/', 'Sort' => 14]);
    $mk(VirtualPage::class, ['Title' => 'Virtual About', 'CopyContentFromID' => $about->ID, 'Sort' => 15]);
    $mk('Page', ['Title' => 'Members Only', 'CanViewType' => 'LoggedInUsers', 'Sort' => 16]);
    $mk('Page', ['Title' => 'Hidden Page', 'ShowInMenus' => 0, 'Sort' => 17, 'Content' => '<p>Not in menus.</p>']);

    $old = $mk('Page', ['Title' => 'Old Name', 'URLSegment' => 'old-name', 'Sort' => 18]);
    $old->URLSegment = 'new-name';
    $old->Title = 'New Name';
    $old->write();
    $old->publishSingle();

    $mk('Page', ['Title' => 'Draft Only', 'Sort' => 19], false);
    $about->Content = '<p>DRAFT CHANGE – must not be visible live</p>';
    $about->write();
    echo "seeded\n";
});
