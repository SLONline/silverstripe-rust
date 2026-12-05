<?php
// Masterminds\HTML5 – reference for tools/html5-compare.sh (Rust: `cargo run -p masterminds-html5 --example html5-cases`).
// Case line: `<JSON options>\t<JSON HTML>`; extra option "fragment": true = loadHTMLFragment().
// Case output: HTML5::saveHTML() (Serializer), getErrors() and, for a document with disable_html_ns, also
// DOMDocument::saveHTML() of the root element's children (as HTMLValue prints the children of <body>).
$CASES = file_get_contents($argv[1]);
require (getenv('SS_PHP') ?: __DIR__ . '/../../ss-php') . '/vendor/autoload.php';

use Masterminds\HTML5;

foreach (explode("\n", $CASES) as $line) {
    if (trim($line) === '' || $line[0] === '#') {
        continue;
    }
    [$opts, $html] = explode("\t", $line, 2);
    $options = json_decode($opts, true) ?: [];
    $input = json_decode($html);
    echo "=== $line\n";
    $fragment = !empty($options['fragment']);
    unset($options['fragment']);
    $html5 = new HTML5($options);
    $dom = $fragment ? $html5->loadHTMLFragment($input) : $html5->loadHTML($input);
    echo 'H5 ' . json_encode($html5->saveHTML($dom), JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES) . "\n";
    echo 'ERR ' . json_encode($html5->getErrors(), JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES) . "\n";
    if (!$fragment && !empty($options['disable_html_ns'])) {
        $root = $dom->documentElement;
        $out = '';
        if ($root) {
            foreach ($root->childNodes as $child) {
                $out .= $dom->saveHTML($child);
            }
        }
        echo 'LIBXML ' . json_encode($out, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES) . "\n";
    }
}
