<?php
// URLSegmentFilter output for url_segment_cases.txt (default and allow_multibyte), one per line.
// Run: php gen_url_segment.php /path/to/ss-php > url_segment_expected.txt
chdir($argv[1] ?? __DIR__ . '/../../../../../../../ss-php');
require 'vendor/autoload.php';
$k = new SilverStripe\Core\CoreKernel(BASE_PATH);
$k->boot(false);
$f = SilverStripe\View\Parsers\URLSegmentFilter::create();
$m = SilverStripe\View\Parsers\URLSegmentFilter::create();
$m->setAllowMultibyte(true);
foreach (file(__DIR__ . '/url_segment_cases.txt', FILE_IGNORE_NEW_LINES) as $line) {
    echo $f->filter($line), "\t", $m->filter($line), "\n";
}
