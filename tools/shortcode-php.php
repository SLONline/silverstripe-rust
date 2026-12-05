<?php
// Reference ShortcodeParser/HTMLValue from PHP: reads HTML from stdin, prints the result.
// Mode: argv[1] = parse | roundtrip
// PHP diagnostics (E_WARNING from html_entity_decode() in ShortcodeParser) go to stderr: not part of the result
ini_set('display_errors', 'stderr');
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\View\Parsers\ShortcodeParser;
use SilverStripe\View\Parsers\HTMLValue;
use SilverStripe\Versioned\Versioned;
$in = stream_get_contents(STDIN);
$mode = $argv[1] ?? 'parse';
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($in, $mode) {
    Versioned::set_stage(Versioned::LIVE);
    if ($mode === 'roundtrip') {
        echo HTMLValue::create($in)->getContent();
    } else {
        echo ShortcodeParser::get_active()->parse($in);
    }
});
