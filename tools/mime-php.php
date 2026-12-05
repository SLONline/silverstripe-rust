<?php
// MimeUploadValidator (Injector Upload_Validator) over the files of a directory – reference for tools/mime-compare.sh.
// For each file: finfo MIME, expected MIME types of the extension, result of validate() and errors.
$dir = $argv[1];
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
(new SilverStripe\Core\CoreKernel(BASE_PATH))->boot(false);
use SilverStripe\Core\Injector\Injector;
use SilverStripe\Assets\Upload_Validator;
// the files are not HTTP uploads: is_uploaded_file() of Upload_Validator::isValidUpload() is skipped (UPLOAD_ERR_OK)
$class = get_class(Injector::inst()->create(Upload_Validator::class));
if ($class !== SilverStripe\MimeValidator\MimeUploadValidator::class) { echo "Upload_Validator is $class\n"; }
$files = glob("$dir/*");
sort($files, SORT_STRING);
foreach ($files as $path) {
    $tmp = ['name' => basename($path), 'type' => 'application/octet-stream', 'tmp_name' => $path, 'error' => 0, 'size' => filesize($path)];
    $v = new class extends SilverStripe\MimeValidator\MimeUploadValidator {
        public function isValidUpload() { return true; }
    };
    $v->setTmpFile($tmp);
    $finfo = (new finfo(FILEINFO_MIME_TYPE))->file($path);
    try { $exp = implode(',', $v->getExpectedMimeTypes($tmp)); } catch (\Throwable $e) { $exp = 'error ' . $e->getMessage(); }
    $ok = $v->validate();
    echo basename($path) . " | $finfo | $exp | " . ($ok ? 'ok' : 'fail') . ' | ' . implode(' / ', $v->getErrors()) . "\n";
}
