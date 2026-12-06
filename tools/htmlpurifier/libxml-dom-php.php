<?php
// libxml2 HTML parser reference for tools/htmlpurifier-libxml-compare.sh (Rust: `cargo run -p
// ezyang-htmlpurifier --example libxml-dom`): DOMDocument::loadHTML exactly as HTMLPurifier_Lexer_DOMLex
// calls it, then a dump of the whole document tree.
// Usage: php libxml-dom-php.php <cases file>
// Case line: `<options>\t<JSON HTML>` (options: the libxml flags passed to loadHTML, 0 = none).
// Output per case: `=== <line>` then one JSON line with the tree:
// element ["E", tagName, [[name, value], ...], [children]], text ["T", data], CDATA ["C", data],
// comment ["M", data], PI ["P", target, data], DTD ["D", name, publicId, systemId].
$J = JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_LINE_TERMINATORS | JSON_INVALID_UTF8_SUBSTITUTE;

function dumpNode($n)
{
    switch ($n->nodeType) {
        case XML_ELEMENT_NODE:
            $attrs = [];
            foreach ($n->attributes as $a) {
                $attrs[] = [$a->name, $a->value];
            }
            $children = [];
            foreach ($n->childNodes as $c) {
                $children[] = dumpNode($c);
            }
            return ['E', $n->tagName, $attrs, $children];
        case XML_TEXT_NODE:
            return ['T', $n->data];
        case XML_CDATA_SECTION_NODE:
            return ['C', $n->data];
        case XML_COMMENT_NODE:
            return ['M', $n->data];
        case XML_PI_NODE:
            return ['P', $n->target, $n->data];
        case XML_DOCUMENT_TYPE_NODE:
            return ['D', $n->name, $n->publicId, $n->systemId];
    }
    return ['?', $n->nodeType];
}

foreach (explode("\n", file_get_contents($argv[1])) as $line) {
    if (trim($line) === '' || $line[0] === '#') {
        continue;
    }
    [$options, $html] = explode("\t", $line, 2);
    $html = json_decode($html);
    $options = (int) $options;
    $doc = new DOMDocument();
    $doc->encoding = 'UTF-8';
    set_error_handler(function () {
    });
    if ($options) {
        $doc->loadHTML($html, $options);
    } else {
        $doc->loadHTML($html);
    }
    restore_error_handler();
    $out = [];
    foreach ($doc->childNodes as $c) {
        $out[] = dumpNode($c);
    }
    echo "=== $line\n", json_encode($out, $J, 100000), "\n";
}
