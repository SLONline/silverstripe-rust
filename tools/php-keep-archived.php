<?php
// Slot front controller with keep_archived_assets=true (the shared config is not changed): php-cgi -d auto_prepend_file=<this file>
// handles the request itself like public/index.php, but sets File/AssetControlExtension.keep_archived_assets after the kernel boots.
// As CLI: `fixture` creates archived files for tools/archive-files-cases.txt, `cleanup` removes them again (together with the
// ArchiveTest folder and its files in assets) from the slot DB.
use SilverStripe\Assets\AssetControlExtension;
use SilverStripe\Assets\File;
use SilverStripe\Assets\Folder;
use SilverStripe\Assets\Image;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\HTTPRequestBuilder;
use SilverStripe\Control\Middleware\HTTPMiddleware;
use SilverStripe\Core\Config\Config;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Versioned\Versioned;

$root = getenv('SS_PHP') ?: dirname($_SERVER['SCRIPT_FILENAME'] ?? __DIR__) . '/..';
require $root . '/vendor/autoload.php';

function keep_archived_assets(): void
{
    Config::modify()->set(AssetControlExtension::class, 'keep_archived_assets', true);
    Config::modify()->set(File::class, 'keep_archived_assets', true);
}

if (PHP_SAPI === 'cli' && ($argv[1] ?? '') === 'cleanup') {
    chdir($root);
    $app = new HTTPApplication(new CoreKernel(BASE_PATH));
    $app->execute(new HTTPRequest('GET', '/'), function () {
        $folder = \SilverStripe\ORM\DB::query("SELECT \"RecordID\" FROM \"File_Versions\" WHERE \"FileFilename\" = 'ArchiveTest/' OR \"Name\" = 'ArchiveTest' LIMIT 1")->value();
        if (!$folder) {
            return;
        }
        $ids = \SilverStripe\ORM\DB::query("SELECT DISTINCT \"RecordID\" FROM \"File_Versions\" WHERE \"RecordID\" = $folder OR \"ParentID\" = $folder")->column();
        $in = implode(',', array_map('intval', $ids));
        foreach (['File', 'File_Live', 'File_Versions'] as $table) {
            $col = $table === 'File_Versions' ? 'RecordID' : 'ID';
            \SilverStripe\ORM\DB::query("DELETE FROM \"$table\" WHERE \"$col\" IN ($in)");
        }
        foreach (['File', 'File_Live', 'File_Versions'] as $table) {
            \SilverStripe\ORM\DB::query("ALTER TABLE \"$table\" AUTO_INCREMENT = 1");
        }
        foreach ([PUBLIC_PATH . '/assets/ArchiveTest', PUBLIC_PATH . '/assets/.protected/ArchiveTest'] as $dir) {
            if (is_dir($dir)) {
                \SilverStripe\Assets\Filesystem::removeFolder($dir);
            }
        }
        echo "removed $in\n";
    });
    exit;
}

if (PHP_SAPI === 'cli') {
    chdir($root);
    $app = new HTTPApplication(new CoreKernel(BASE_PATH));
    $app->execute(new HTTPRequest('GET', '/'), function () {
        keep_archived_assets();
        Versioned::set_stage(Versioned::DRAFT);
        $folder = Folder::find_or_make('ArchiveTest');
        $folder->publishSingle();
        // an archived file (kept in the protected store), an image and a file whose content was deleted (no Restore action)
        foreach ([
            ['ArchiveTest/archived-doc.txt', File::class, 'archived document'],
            ['ArchiveTest/archived-pic.png', Image::class, base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==')],
            ['ArchiveTest/missing-content.txt', File::class, 'gone'],
        ] as [$name, $class, $data]) {
            $file = File::get()->filter('FileFilename', $name)->first() ?: $class::create();
            $file->setFromString($data, $name);
            $file->ParentID = $folder->ID;
            $file->write();
            $file->publishSingle();
            $id = $file->ID;
            $file->doArchive();
            echo "$id $name\n";
            if (str_starts_with(basename($name), 'missing')) {
                $v = Versioned::get_latest_version(File::class, $id);
                \SilverStripe\Core\Injector\Injector::inst()->get(\SilverStripe\Assets\Storage\AssetStore::class)
                    ->delete($v->FileFilename, $v->FileHash);
            }
        }
    });
    exit;
}

chdir($root . '/public');
$request = HTTPRequestBuilder::createFromEnvironment();
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->addMiddleware(new class implements HTTPMiddleware {
    public function process(HTTPRequest $request, callable $delegate)
    {
        keep_archived_assets();
        return $delegate($request);
    }
});
$app->handle($request)->output();
exit;
