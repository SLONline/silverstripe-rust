<?php
// DBField classes (ORM\FieldType) – reference for tools/dbfield-class/compare.sh (Rust: `ss-rust dbfield-class`).
// Case line: `<spec>\t<JSON value>[\t<JSON [[method, arg…], …]>[\t<locale>]]`; output: JSON list [key, value].
$CASES = file_get_contents($argv[1]);
ini_set('display_errors', 'stderr');
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\Forms\NullableField;

function attempt(callable $f)
{
    try {
        return $f();
    } catch (Throwable $e) {
        return 'EXCEPTION ' . get_class($e) . ': ' . $e->getMessage();
    }
}

function spec_norm($spec)
{
    if (!is_array($spec)) {
        return $spec;
    }
    $parts = $spec['parts'] ?? [];
    $out = ['type' => $spec['type'], 'datatype' => $parts['datatype'] ?? null,
        'precision' => isset($parts['precision']) ? (string)$parts['precision'] : null,
        'default' => $parts['default'] ?? null, 'enums' => $parts['enums'] ?? null];
    if (isset($spec['generated'])) {
        $out['generated'] = $spec['generated'];
    }
    return $out;
}

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    foreach (explode("\n", $CASES) as $line) {
        if (trim($line) === '' || $line[0] === '#') {
            continue;
        }
        $parts = explode("\t", $line);
        [$spec, $json] = $parts;
        $calls = isset($parts[2]) ? json_decode($parts[2], true) : [];
        \SilverStripe\i18n\i18n::set_locale($parts[3] ?? 'en_US');
        echo "=== $line\n";
        try {
            $class = preg_match('/^DB[A-Z]/', $spec) ? 'SilverStripe\\ORM\\FieldType\\' . $spec : $spec;
            $f = Injector::inst()->createWithArgs($class, ['F']);
            if (str_contains($spec, '(')) {
                [$c, $a] = \SilverStripe\Core\ClassInfo::parse_class_spec($class);
                $f = Injector::inst()->createWithArgs($c, array_merge(['F'], $a));
            }
            $f->setValue(json_decode($json, true), null, false);
        } catch (Throwable $e) {
            echo json_encode([['EXCEPTION', get_class($e) . ': ' . $e->getMessage()]]) . "\n";
            continue;
        }
        $out = [];
        $add = function ($k, callable $c) use (&$out) {
            $out[] = [$k, attempt($c)];
        };
        $add('name', fn() => $f->getName());
        $add('value', fn() => $f->getValue());
        $add('exists', fn() => $f->exists());
        $add('prep', fn() => $f->prepValueForDB($f->getValue()));
        $add('null', fn() => $f->nullValue());
        $add('manip', function () use ($f) {
            $m = ['fields' => []];
            $f->writeToManipulation($m);
            return $m['fields'];
        });
        $add('indexType', fn() => $f->getIndexType());
        $add('indexSpecs', fn() => $f->getIndexSpecs());
        $add('default', fn() => $f->getDefaultValue());
        $add('options', fn() => $f->getOptions());
        foreach (['forTemplate', 'XML', 'ATT', 'HTMLATT', 'URLATT', 'RAWURLATT', 'JS', 'JSON', 'CDATA', 'HTML', 'RAW', 'debug', 'getSchemaValue', 'scalarValueOnly', 'getMinValue', 'getMaxValue'] as $m) {
            $add($m, fn() => $f->$m());
        }
        $add('validate', fn() => array_map(fn($x) => $x['message'], $f->validate()->getMessages()));
        $add('scaffold', function () use ($f) {
            $s = $f->scaffoldFormField();
            if (!$s) {
                return null;
            }
            $c = get_class($s);
            if ($s instanceof NullableField) {
                $c .= '/' . get_class($s->valueField);
            }
            return $c;
        });
        $add('searchFilter', fn() => get_class($f->defaultSearchFilter()));
        $add('fieldSpec', fn() => method_exists($f, 'getFieldSpec') ? spec_norm($f->getFieldSpec()) : 'NO METHOD');
        foreach ($calls as $call) {
            $m = array_shift($call);
            $add($m, function () use ($f, $m, $call) {
                $r = $f->$m(...$call);
                return is_object($r) ? 'OBJECT' : $r;
            });
        }
        echo json_encode($out, JSON_PRESERVE_ZERO_FRACTION) . "\n";
    }
});
