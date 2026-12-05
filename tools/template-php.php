<?php
// SSTemplateParser / SSTemplateEngine / ScopeManager – reference for tools/template-compare.sh (Rust: `ss-rust template-cases`).
// Each line of tools/template-cases.txt = one template (`¶` = newline); the data is the same on both sides. Output is renderString()
// or the exception class and message.
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Model\ArrayData;
use SilverStripe\Model\List\ArrayList;
use SilverStripe\ORM\FieldType\DBField;
use SilverStripe\TemplateEngine\SSTemplateEngine;
use SilverStripe\View\ViewLayerData;

function item($title, $num, $children = [])
{
    return ArrayData::create(['Title' => $title, 'Num' => $num, 'Children' => ArrayList::create(array_map(fn($c) => ArrayData::create(['Title' => $c]), $children))]);
}

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    $data = fn() => ArrayData::create([
        'Title' => 'Hello & <World>',
        'Name' => 'Hello',
        'Num' => 5,
        'Zero' => 0,
        'Str5' => '5',
        'Float' => '7.5',
        'Empty' => '',
        'Null' => null,
        'T' => true,
        'F' => false,
        'Html' => DBField::create_field('HTMLFragment', '<b>bold</b>'),
        'Items' => ArrayList::create([item('a', 1, ['a1', 'a2']), item('b', 2), item('c', 3, ['c1'])]),
        'Rec' => ArrayData::create(['Name' => 'inner', 'Deep' => ArrayData::create(['Name' => 'deep'])]),
    ]);
    foreach (explode("\n", $CASES) as $line) {
        if ($line === '' || $line[0] === '#') {
            continue;
        }
        echo "=== $line\n";
        try {
            echo (new SSTemplateEngine())->renderString(str_replace('¶', "\n", $line), new ViewLayerData($data()), [], false), "\n";
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
