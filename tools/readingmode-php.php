<?php
// SilverStripe\Versioned\ReadingMode and Versioned::get_stage()/current_archived_*() over the cases in
// tools/readingmode-cases.json – reference for tools/readingmode-compare.sh. Output: one JSON line per case.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Versioned\ReadingMode;
use SilverStripe\Versioned\Versioned;
foreach (json_decode(file_get_contents($argv[1]), true) as [$fn, $arg]) {
    try {
        switch ($fn) {
            case 'toDataQueryParams': $r = ReadingMode::toDataQueryParams($arg); break;
            case 'toQueryString': $r = ReadingMode::toQueryString($arg); break;
            case 'fromDataQueryParams': $r = ReadingMode::fromDataQueryParams($arg); break;
            case 'fromQueryString': $r = ReadingMode::fromQueryString($arg); break;
            case 'validateStage': ReadingMode::validateStage($arg); $r = 'ok'; break;
            case 'mode':
                // Versioned::choose_site_stage(): query mode, else the default reading mode
                $mode = ReadingMode::fromQueryString($arg) ?: Versioned::get_default_reading_mode();
                Versioned::set_reading_mode($mode);
                $r = [$mode, Versioned::get_stage(), Versioned::current_archived_date(), Versioned::current_archived_stage()];
                break;
        }
    } catch (\Throwable $e) {
        $r = ['error' => get_class($e) . ': ' . $e->getMessage()];
    }
    echo json_encode($r, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
}
