<?php
// donatj\UserAgent\parse_user_agent() over the keys of a JSON corpus – reference for tools/useragent-compare.sh.
// Output: one line per user agent, JSON [platform, browser, version].
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
$parser = new \donatj\UserAgent\UserAgentParser();
foreach (array_keys(json_decode(file_get_contents($argv[1]), true)) as $ua) {
    $r = $parser->parse((string)$ua);
    echo json_encode([$r->platform(), $r->browser(), $r->browserVersion()], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
}
