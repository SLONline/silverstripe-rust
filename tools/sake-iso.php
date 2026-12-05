<?php
// vendor/bin/sake with ASSETS_PATH in an isolated directory (ISO_ASSETS): db:build writes static
// error pages (error-404.html …), which must not overwrite the project's public/assets.
$assets = getenv('ISO_ASSETS');
if (!$assets) {
    fwrite(STDERR, "ISO_ASSETS not set\n");
    exit(2);
}
define('ASSETS_PATH', $assets);
chdir(getenv('SS_PHP_ROOT') ?: dirname(__DIR__, 2) . '/ss-php');
$_SERVER['argv'][0] = getcwd() . '/vendor/bin/sake';
$argv = $_SERVER['argv'];
include getcwd() . '/vendor/silverstripe/framework/bin/sake';
