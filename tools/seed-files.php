<?php
// Test data, part 2: files, images, shortcodes, HTML edge-case content, a RedirectorPage to a file.
// Run: SS_DATABASE_NAME=ss_rust_test php tools/seed-files.php (SS_PHP = the PHP project, default ../ss-php next to this repo)
if (getenv('SS_DATABASE_NAME') !== 'ss_rust_test') { fwrite(STDERR, "only for ss_rust_test\n"); exit(1); }
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';

use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\CMS\Model\SiteTree;
use SilverStripe\CMS\Model\RedirectorPage;
use SilverStripe\Assets\File;
use SilverStripe\Assets\Image;
use SilverStripe\Assets\Folder;
use SilverStripe\Versioned\Versioned;

$kernel = new CoreKernel(BASE_PATH);
$app = new HTTPApplication($kernel);
$app->execute(new HTTPRequest('GET', '/'), function () {
    Versioned::set_stage(Versioned::DRAFT);
    if (SiteTree::get()->filter('URLSegment', 'files-page')->exists()) { echo "already seeded\n"; return; }

    $tmp = sys_get_temp_dir() . '/ss-rust-seed';
    @mkdir($tmp);
    // 400x300 image as PNG and JPEG via GD
    $im = imagecreatetruecolor(400, 300);
    imagefilledrectangle($im, 0, 0, 399, 299, imagecolorallocate($im, 30, 120, 200));
    imagefilledellipse($im, 200, 150, 200, 120, imagecolorallocate($im, 250, 200, 40));
    imagepng($im, "$tmp/blue-sun.png");
    imagejpeg($im, "$tmp/photo.jpg", 85);
    file_put_contents("$tmp/brochure.pdf", "%PDF-1.4\n" . str_repeat("test pdf content\n", 900));

    $folder = Folder::find_or_make('Uploads');
    $mk = function ($class, $path, $name, $title) use ($folder) {
        $f = $class::create();
        $f->setFromLocalFile($path, 'Uploads/' . $name);
        $f->ParentID = $folder->ID;
        $f->Title = $title;
        $f->write();
        $f->publishSingle();
        return $f;
    };
    $png = $mk(Image::class, "$tmp/blue-sun.png", 'blue-sun.png', 'Blue "sun" & sky');
    $jpg = $mk(Image::class, "$tmp/photo.jpg", 'photo.jpg', 'Photo');
    $pdf = $mk(File::class, "$tmp/brochure.pdf", 'brochure.pdf', 'Brochure');
    $services = SiteTree::get()->filter('URLSegment', 'services')->first();

    $content = '<p>Download <a href="[file_link,id=' . $pdf->ID . ']">brochure</a> or [file_link id=' . $pdf->ID . ']the PDF[/file_link].</p>'
        . '<p>Missing file: <a href="[file_link,id=9999]">gone</a></p>'
        . '<p>[image src="/assets/Uploads/blue-sun.png" id="' . $png->ID . '" width="400" height="300" class="leftAlone ss-htmleditorfield-file image" title="Sun &amp; sky" alt="Sunny"]</p>'
        . '<p>Text before [image src="/assets/Uploads/photo.jpg" id="' . $jpg->ID . '" width="200" height="150" class="left ss-htmleditorfield-file image" alt=""] text after</p>'
        . '<p>Only width [image id="' . $jpg->ID . '" width="250" alt="w"] and eager [image id="' . $png->ID . '" width="400" height="300" loading="eager"]</p>'
        . '<div><p>Centered <em>[image id="' . $png->ID . '" width="100" height="75" class="center"]</em> split</p></div>'
        . '<p>Missing image [image id="9999" width="10" height="10"]</p>'
        . '<p>Escaped [[sitetree_link,id=' . $services->ID . ']] and link <a href="[sitetree_link,id=' . $services->ID . ']" title="It\'s &quot;x&quot; &amp; y">s</a></p>'
        . '<p>Entities: &nbsp;&copy;&amp;&lt;&gt;&quot;&#39; “é” <br/> line<br>two</p><hr/><p></p>'
        . '<table><tr><td>cell</td></tr></table>'
        . '<ul><li>one<li>two</ul>'
        . '<!-- comment --><input type="checkbox" checked disabled><script>if (a < b && c) {}</script>'
        . '<p class="x" data-a=\'1"2\'>attr</p><span>unclosed';
    $p = SiteTree::create();
    $p->Title = 'Files Page';
    $p->Content = $content;
    $p->Sort = 20;
    $p->write();
    $p->publishSingle();

    $r = RedirectorPage::create();
    $r->Title = 'Get Brochure';
    $r->RedirectionType = 'File';
    $r->LinkToFileID = $pdf->ID;
    $r->Sort = 21;
    $r->write();
    $r->publishSingle();
    echo "seeded files: png={$png->ID} jpg={$jpg->ID} pdf={$pdf->ID} page={$p->ID}\n";
});
