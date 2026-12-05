<?php
// Renders dbfield_cases.txt with PHP SilverStripe and writes dbfield_expected.txt (outputs separated by "\n@@@\n").
// Run from the ss-php project: SS_DATABASE_NAME=… php gen_dbfield.php /path/to/ss-php
chdir($argv[1] ?? __DIR__ . '/../../../../../../../ss-php');
require 'vendor/autoload.php';
$k = new SilverStripe\Core\CoreKernel(BASE_PATH);
$k->boot(false);

use SilverStripe\i18n\i18n;
use SilverStripe\Model\ArrayData;
use SilverStripe\ORM\FieldType\DBField;
use SilverStripe\TemplateEngine\SSTemplateEngine;
use SilverStripe\View\ViewLayerData;

$_REQUEST['Search'] = 'yet another';
// Rust test renders with RequestContext http://x
SilverStripe\Control\Director::config()->set('alternate_base_url', 'http://x/');
$f = fn($t, $v) => DBField::create_field($t, $v);
$mk = fn() => ArrayData::create([
    'T' => $f('Text', "Hello <b>world</b>.\nLine two & more! Third? yes. Dr. Who came. Final sentence here"),
    'L' => $f('Text', "This is the first paragraph of a longer text with quite a few words in it, written to test the summary methods properly. It has a second sentence too.\n\nThe second paragraph starts here and continues with yet another sentence that keeps going and going for a while! Is this the third sentence? Yes it is."),
    'U' => $f('Text', "Über già naïf Zürich. Ålborg fête où là! A première?"),
    'W' => $f('Text', "no sentence end at all in this short text"),
    'E' => $f('Text', ''),
    'H' => $f('HTMLText', "<p>First <b>para</b> &amp; text.</p>\n<p>Second para<br/>line &eacute; &nbsp;x &lt;tag&gt;</p>"),
    'V' => $f('Varchar', 'example.com/path'),
    'V2' => $f('Varchar', 'https://example.com/'),
    'V3' => $f('Varchar', "Über\nline"),
    'VE' => $f('Varchar', ''),
    'N' => $f('Int', 1234567),
    'M' => $f('Int', -1234),
    'D' => $f('Date', '2026-03-05'),
    'DT' => $f('Datetime', '2026-03-05 14:07:09'),
    'DT2' => $f('Datetime', '2025-12-21 00:05:00'),
    'F' => $f('Datetime', '2031-06-01 10:00:00'),
    // relative to now, so Ago/TimeDiff outputs stay stable from day to day
    'R1' => $f('Datetime', date('Y-m-d H:i:s', time() - 347 * 86400 - 300)),
    'R2' => $f('Datetime', date('Y-m-d H:i:s', time() + 1638 * 86400)),
    'Items' => SilverStripe\Model\List\ArrayList::create([['Name' => 'a'], ['Name' => 'b'], ['Name' => 'c'], ['Name' => 'd']]),
    'One' => SilverStripe\Model\List\ArrayList::create([['Name' => 'x']]),
    'MO' => $f('Money', ['Amount' => 1234.565, 'Currency' => 'EUR']),
    'MO2' => $f('Money', ['Amount' => '-1234.5', 'Currency' => 'USD']),
    'MO3' => $f('Money', ['Amount' => 99.5]),
    'MO4' => $f('Money', ['Amount' => 1234.5, 'Currency' => 'JPY']),
    'MO5' => $f('Money', ['Amount' => 2.675, 'Currency' => 'CZK']),
    'MO0' => $f('Money', ['Currency' => 'EUR']),
    'LC' => $f('Locale', 'nl_NL'),
    'LC2' => $f('Locale', 'de'),
    'LC3' => $f('Locale', 'xx_YY'),
    'B' => $f('Boolean', true),
    'B0' => $f('Boolean', 0),
    'BL' => true,
    'C' => $f('Currency', 1234.565),
    'CN' => $f('Currency', -1234.5),
    'CS' => $f('Currency', '$1,234.50'),
    'DC' => $f('Decimal', '1234.565'),
    'D3' => $f('Decimal(9,3)', 2.6745),
    'FL' => $f('Float', 1.005),
    'FL2' => $f('Double', -1234.56789),
    'FB' => $f('Float', 1e20),
    'P' => $f('Percentage', 0.12345),
    'P2' => $f('Percentage(2)', 0.5),
    'EN' => $f("Enum('Draft,Published','Draft')", 'Published'),
    'TM' => $f('Time', '14:07:09'),
    'HV' => $f('HTMLVarchar', "<b>Bold</b> &amp; x <i>y</i>\nz"),
    'AL' => $f('HTMLText', '<p><a href="/about-us/">A</a> <a href="contact">C</a> <a href="https://e.com/x/">E</a> <a href=\'//cdn.test/y/\'>D</a> <img src="/assets/a.jpg" alt="i"> <a href="#top">T</a> <a href="mailto:a@b.c">M</a> <link href=/x/y/ > <div style="background-image: url(\'/i/b.png\')">s</div> <a href="?q=1&amp;b=2">Q</a> <a href="">E</a> <A HREF="/Up/Case/">U</A> <a href="/file.pdf/">F</a></p>'),
]);
$engine = new SSTemplateEngine();
$out = [];
foreach (file(__DIR__ . '/dbfield_cases.txt', FILE_IGNORE_NEW_LINES) as $line) {
    if (str_starts_with($line, '#locale ')) {
        i18n::set_locale(substr($line, 8));
        continue;
    }
    if ($line === '' || $line[0] === '#') {
        continue;
    }
    // fresh data for every case – ModelData caches method results
    $out[] = $engine->renderString($line, new ViewLayerData($mk()), [], false);
}
file_put_contents(__DIR__ . '/dbfield_expected.txt', implode("\n@@@\n", $out));
