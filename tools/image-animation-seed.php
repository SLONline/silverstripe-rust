<?php
// Adds the animated GIF tools/upload/animation.gif as a published Image in Uploads; prints its ID.
// Only for tools/image-animation-compare.sh (the DB and assets are restored afterwards).
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Assets\Image;
use SilverStripe\Assets\Folder;
use SilverStripe\Versioned\Versioned;
$src = $argv[1];
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($src) {
    Versioned::set_stage(Versioned::DRAFT);
    $folder = Folder::find_or_make('Uploads');
    $img = Image::create();
    $img->setFromLocalFile($src, 'Uploads/animation.gif');
    $img->ParentID = $folder->ID;
    $img->write();
    $img->publishSingle();
    echo $img->ID;
});
