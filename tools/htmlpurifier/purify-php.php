<?php
// HTML Purifier 4.19.1 – reference for tools/htmlpurifier-compare.sh (Rust: `cargo run -p ezyang-htmlpurifier
// --example purify-cases`).
// Usage: php purify-php.php <cases file> [default lexer]
// Case line: `<JSON config>\t<JSON HTML>`; the config is an object of directives (Core.LexerImpl defaults to
// the second argument when given). Case output: the purified HTML, the E_USER_* errors triggered, the raw
// errors of the error collector (Core.CollectErrors) and the exception thrown, if any.
// The library comes from $HTMLPURIFIER_LIB (default: ../scratch-purifier/htmlpurifier/library next to ss-php).
$lib = getenv('HTMLPURIFIER_LIB') ?: dirname(getenv('SS_PHP') ?: __DIR__ . '/../../../ss-php') . '/scratch-purifier/htmlpurifier/library';
require $lib . '/HTMLPurifier.auto.php';

$CASES = file_get_contents($argv[1]);
$LEXER = $argv[2] ?? null;
$J = JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE;

$triggered = [];
set_error_handler(function ($no, $str) use (&$triggered) {
    if ($no & (E_USER_ERROR | E_USER_WARNING | E_USER_NOTICE)) {
        $triggered[] = "$no $str";
        return true;
    }
    return false;
});

foreach (explode("\n", $CASES) as $line) {
    if (trim($line) === '' || $line[0] === '#') {
        continue;
    }
    [$conf, $html] = explode("\t", $line, 2);
    $directives = json_decode($conf, true) ?: [];
    $input = json_decode($html);
    echo "=== $line\n";
    $triggered = [];
    try {
        $config = HTMLPurifier_Config::createDefault();
        $config->set('Cache.DefinitionImpl', null);
        if ($LEXER !== null && !array_key_exists('Core.LexerImpl', $directives)) {
            $config->set('Core.LexerImpl', $LEXER);
        }
        foreach ($directives as $k => $v) {
            $config->set($k, $v);
        }
        $purifier = new HTMLPurifier($config);
        $out = $purifier->purify($input);
        echo 'OUT ' . json_encode($out, $J) . "\n";
        if ($config->get('Core.CollectErrors')) {
            foreach ($purifier->context->get('ErrorCollector')->getRaw() as $e) {
                echo 'COLLECT ' . json_encode([$e[0], $e[1], $e[2]], $J) . "\n";
            }
        }
    } catch (Throwable $e) {
        echo 'EXC ' . get_class($e) . ': ' . $e->getMessage() . "\n";
    }
    foreach ($triggered as $t) {
        echo 'ERR ' . $t . "\n";
    }
}
