<?php
// Test data for protected files (assets work): a draft image, an image and a PDF for logged-in users only,
// page /protected-files with shortcodes. Files are prefixed "prot-" so they don't clash with other DBs in the shared assets/.
// Run: SS_DATABASE_NAME=ss_rust_wt3 php tools/seed-protected.php
$db = getenv('SS_DATABASE_NAME');
if (!$db || $db === 'ss_rust_ref') { fwrite(STDERR, "not for $db\n"); exit(1); }
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';

use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\CMS\Model\SiteTree;
use SilverStripe\Assets\File;
use SilverStripe\Assets\Image;
use SilverStripe\Assets\Folder;
use SilverStripe\Versioned\Versioned;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    Versioned::set_stage(Versioned::DRAFT);
    if (SiteTree::get()->filter('URLSegment', 'protected-files')->exists()) { echo "already seeded\n"; return; }
    $tmp = sys_get_temp_dir() . '/ss-rust-seed-prot';
    @mkdir($tmp);
    $im = imagecreatetruecolor(300, 400);
    imagefilledrectangle($im, 0, 0, 299, 399, imagecolorallocate($im, 200, 60, 60));
    imagefilledellipse($im, 150, 200, 160, 260, imagecolorallocate($im, 40, 200, 120));
    imagejpeg($im, "$tmp/prot-draft.jpg", 85);
    $png = imagecreatetruecolor(240, 240);
    imagesavealpha($png, true);
    imagefill($png, 0, 0, imagecolorallocatealpha($png, 0, 0, 0, 127));
    imagefilledellipse($png, 120, 120, 200, 140, imagecolorallocatealpha($png, 20, 90, 220, 30));
    imagepng($png, "$tmp/prot-members.png");
    file_put_contents("$tmp/prot-members.pdf", "%PDF-1.4\n" . str_repeat("members only\n", 300));

    $folder = Folder::find_or_make('Uploads');
    $mk = function ($class, $name, $title, $canView, $publish) use ($folder, $tmp) {
        $f = $class::create();
        $f->setFromLocalFile("$tmp/$name", 'Uploads/' . $name);
        $f->ParentID = $folder->ID;
        $f->Title = $title;
        $f->CanViewType = $canView;
        $f->write();
        if ($publish) {
            $f->publishSingle();
        }
        return $f;
    };
    $draft = $mk(Image::class, 'prot-draft.jpg', 'Draft image', 'Inherit', false);
    $members = $mk(Image::class, 'prot-members.png', 'Members image', 'LoggedInUsers', true);
    $pdf = $mk(File::class, 'prot-members.pdf', 'Members PDF', 'LoggedInUsers', true);

    $content = '<p>Members [image id="' . $members->ID . '" width="240" height="240"] resized [image id="' . $members->ID . '" width="120" height="120"]</p>'
        . '<p>PDF <a href="[file_link,id=' . $pdf->ID . ']">members pdf</a> and draft [image id="' . $draft->ID . '" width="300" height="400"]</p>';
    $p = SiteTree::create();
    $p->Title = 'Protected Files';
    $p->Content = $content;
    $p->Sort = 30;
    $p->write();
    $p->publishSingle();
    echo "seeded protected: draft={$draft->ID} members={$members->ID} pdf={$pdf->ID} page={$p->ID}\n";
});
