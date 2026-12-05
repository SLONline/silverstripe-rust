<?php
// egulias/email-validator – MessageIDValidation, MultipleValidationWithAnd (RFC + MessageID, both modes),
// SpoofCheckValidation and DNSCheckValidation over faked DNS records; input line by line (JSON string),
// output one JSON line per input. For tools/egulias-extra-compare.sh (Rust: test compare_extra_with_php).
$in = file($argv[1], FILE_IGNORE_NEW_LINES);
$dnsTable = json_decode(file_get_contents($argv[2]), true);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use Egulias\EmailValidator\EmailValidator;
use Egulias\EmailValidator\Validation\DNSCheckValidation;
use Egulias\EmailValidator\Validation\DNSGetRecordWrapper;
use Egulias\EmailValidator\Validation\DNSRecords;
use Egulias\EmailValidator\Validation\Extra\SpoofCheckValidation;
use Egulias\EmailValidator\Validation\MessageIDValidation;
use Egulias\EmailValidator\Validation\MultipleValidationWithAnd;
use Egulias\EmailValidator\Validation\NoRFCWarningsValidation;
use Egulias\EmailValidator\Validation\RFCValidation;

class FakeDns extends DNSGetRecordWrapper
{
    public function __construct(private array $table) {}
    public function getRecords(string $host, int $type): DNSRecords
    {
        $e = $this->table[$host . '|' . $type] ?? ['records' => [], 'error' => false];
        return new DNSRecords($e['records'], $e['error']);
    }
}

function row(EmailValidator $v, bool $ok): array
{
    $e = $v->getError();
    return [$ok, $e?->code(), $e?->description(), $e ? get_class($e) : null, $e?->reason()->code(),
        array_map(fn ($w) => $w::CODE . ':' . $w->message(), array_values($v->getWarnings()))];
}

try {
    new MultipleValidationWithAnd([]);
} catch (\Throwable $e) {
    echo json_encode(['empty', get_class($e), $e->getMessage()], JSON_UNESCAPED_UNICODE), "\n";
}
foreach ($in as $line) {
    $email = json_decode($line);
    $out = [];
    foreach ([
        'norfc' => fn () => new NoRFCWarningsValidation(),
        'msgid' => fn () => new MessageIDValidation(),
        'all' => fn () => new MultipleValidationWithAnd([new RFCValidation(), new MessageIDValidation()]),
        'stop' => fn () => new MultipleValidationWithAnd([new RFCValidation(), new MessageIDValidation()], MultipleValidationWithAnd::STOP_ON_ERROR),
        'spoof' => fn () => new SpoofCheckValidation(),
        'dns' => fn () => new DNSCheckValidation(new FakeDns($GLOBALS['dnsTable'])),
    ] as $name => $make) {
        $v = new EmailValidator();
        $out[$name] = row($v, $v->isValid($email, $make()));
    }
    echo json_encode($out, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE), "\n";
}
