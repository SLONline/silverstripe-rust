<?php
// DBField types from the ORM write point of view – reference for tools/dbfield-orm-compare.sh (Rust: `ss-rust dbfield-orm`).
// Case line: `<spec>\t<JSON value>`; output: JSON [getValue, exists, prepValueForDB, nullValue,
// writeToManipulation, validate messages, scaffoldFormField class].
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\ORM\FieldType\DBField;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    foreach (explode("\n", $CASES) as $line) {
        if (trim($line) === '' || $line[0] === '#') {
            continue;
        }
        [$spec, $json] = explode("\t", $line, 2);
        echo "=== $spec $json\n";
        try {
            // DBUrl, DBIp …: no short Injector name in SS6
            $class = str_starts_with($spec, 'DB') ? 'SilverStripe\\ORM\\FieldType\\' . $spec : $spec;
            $f = DBField::create_field($class, json_decode($json), 'F');
            $m = ['fields' => []];
            $f->writeToManipulation($m);
            $scaffold = $f->scaffoldFormField();
            echo json_encode([
                $f->getValue(),
                $f->exists(),
                $f->prepValueForDB($f->getValue()),
                $f->nullValue(),
                $m['fields'],
                array_map(fn($x) => $x['message'], $f->validate()->getMessages()),
                $scaffold ? get_class($scaffold) : null,
            ], JSON_PRESERVE_ZERO_FRACTION) . "\n";
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
