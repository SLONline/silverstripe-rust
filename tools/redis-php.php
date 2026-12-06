<?php
// The PHP side of tools/redis-compare.sh: runs the method calls of a case file through phpredis'
// \Redis against tools/fake-servers/redis.py and prints one line per call with the return value
// (crates/php/redis/src/bin/redis-cases.rs prints the same for the Rust port).
// Usage: php -d extension=redis.so redis-php.php PORT CASEFILE
// Case lines: `method [json args]` calls $redis->method(...args) (JSON objects are PHP arrays, a by-ref
// argument such as scan()'s iterator is printed after the call); `@reply RESP` queues a raw reply on
// the server (C escapes: \r \n \xHH \\), `@bulk TEXT` queues TEXT as a bulk reply; `@new` makes a new
// \Redis without connecting; `@reconnect` makes a new connected \Redis; `@fresh` makes every
// later call use a new connected \Redis (so that a reply the method does not expect cannot affect the
// next one); `$PORT` in arguments is the fake server's port; `#` comments.
// Connection tests: `@ini NAME VALUE` sets a redis.* ini setting; `@fake CMD ARG…` sends a control
// command to the fake server (FAKE.KILL, FAKE.LISTEN …); `$PORT2` and `$PORT3` (the port + 100, + 200) are more ports
// the fake server can listen on; `@use NAME` makes the calls go to the \Redis named NAME (a new one,
// not connected, the first time; the first one is "default"); `@free` destroys the current \Redis
// (its destructor runs: a pconnect() connection goes back to the pool) and puts a new one in its
// place; `@new CLASS [json args]` makes `new CLASS(...args)` (RedisSentinel, RedisArray …);
// `@sleep MS` waits; `@timing` adds the time of each call in tenths of a second (" t=N").
[, $port, $file] = $argv;

function esc(string $s): string
{
    $out = '';
    for ($i = 0, $n = strlen($s); $i < $n; $i++) {
        $c = $s[$i];
        $o = ord($c);
        $out .= $c === '"' || $c === '\\' ? '\\' . $c : ($o < 0x20 || $o > 0x7e ? sprintf('\\x%02x', $o) : $c);
    }
    return $out;
}

function d($v): string
{
    if ($v === null) {
        return 'null';
    }
    if (is_bool($v)) {
        return $v ? 'true' : 'false';
    }
    if (is_int($v)) {
        return (string)$v;
    }
    if (is_float($v)) {
        return 'float(' . var_export($v, true) . ')';
    }
    if (is_string($v)) {
        return '"' . esc($v) . '"';
    }
    if (is_array($v)) {
        $parts = [];
        foreach ($v as $k => $x) {
            $parts[] = (is_int($k) ? $k : '"' . esc($k) . '"') . '=>' . d($x);
        }
        return '[' . implode(', ', $parts) . ']';
    }
    return 'object(' . get_class($v) . ')';
}

function unescape(string $s): string
{
    return preg_replace_callback('/\\\\(x[0-9a-fA-F]{2}|.)/', fn($m) => match ($m[1][0]) {
        'r' => "\r", 'n' => "\n", 't' => "\t", 'x' => chr(hexdec(substr($m[1], 1))), default => $m[1],
    }, $s);
}

$control = fsockopen('127.0.0.1', (int)$port);
function control($control, string ...$args): void
{
    $cmd = '*' . count($args) . "\r\n";
    foreach ($args as $a) {
        $cmd .= '$' . strlen($a) . "\r\n" . $a . "\r\n";
    }
    fwrite($control, $cmd);
    fgets($control);
}

// warnings and notices of a call are printed with its return value
$warnings = [];
set_error_handler(function (int $no, string $msg) use (&$warnings) {
    if ($no !== E_DEPRECATED && $no !== E_USER_DEPRECATED) {
        $warnings[] = $msg;
    }
    return true;
});
control($control, 'FAKE.RESET');
$redis = new Redis();
$redis->connect('127.0.0.1', (int)$port, 0, null, 0, 0.3);
$lastError = null;
$fresh = false;
$timing = false;
$instances = [];
$current = 'default';
$port2 = (string)((int)$port + 100);
$port3 = (string)((int)$port + 200);
$byRef = ['scan' => 0, 'hscan' => 1, 'sscan' => 1, 'zscan' => 1];
foreach (file($file, FILE_IGNORE_NEW_LINES) as $i => $line) {
    $line = trim($line);
    $no = $i + 1;
    if ($line === '' || $line[0] === '#') {
        continue;
    }
    control($control, 'FAKE.CASE', (string)$no);
    if (str_starts_with($line, '@reply ')) {
        control($control, 'FAKE.NEXT', unescape(substr($line, 7)));
        continue;
    }
    if (str_starts_with($line, '@bulk ')) {
        $text = unescape(substr($line, 6));
        control($control, 'FAKE.NEXT', '$' . strlen($text) . "\r\n" . $text . "\r\n");
        continue;
    }
    if (str_starts_with($line, '@ini ')) {
        [, $name, $value] = explode(' ', $line, 3);
        ini_set($name, $value);
        continue;
    }
    if (str_starts_with($line, '@fake ')) {
        control($control, ...explode(' ', str_replace(['$PORT3', '$PORT2', '$PORT'], [$port3, $port2, $port], substr($line, 6))));
        continue;
    }
    if (str_starts_with($line, '@sleep ')) {
        usleep((int)substr($line, 7) * 1000);
        continue;
    }
    if ($line === '@timing') {
        $timing = true;
        continue;
    }
    if (str_starts_with($line, '@use ')) {
        $instances[$current] = $redis;
        $current = substr($line, 5);
        $redis = $instances[$current] ?? new Redis();
        unset($instances[$current]);
        $lastError = null;
        echo "$no @use\n";
        continue;
    }
    if ($line === '@free') {
        unset($instances[$current]);
        $redis = null;
        $redis = new Redis();
        $lastError = null;
        echo "$no @free\n";
        continue;
    }
    if ($line === '@fresh') {
        $fresh = true;
        continue;
    }
    if ($line === '@reconnect') {
        $redis = new Redis();
        $redis->connect('127.0.0.1', (int)$port, 0, null, 0, 0.3);
        $lastError = null;
        continue;
    }
    if (str_starts_with($line, '@new ')) {
        [, $class, $json] = array_pad(explode(' ', str_replace(['$PORT3', '$PORT2', '$PORT'], [$port3, $port2, $port], $line), 3), 3, '[]');
        $warnings = [];
        $out = '';
        try {
            $redis = new $class(...json_decode($json, true));
        } catch (Throwable $e) {
            $redis = new Redis();
            $out = ' EXC(' . get_class($e) . '): ' . $e->getMessage();
        }
        foreach ($warnings as $w) {
            $out .= ' warning=' . d($w);
        }
        $lastError = null;
        echo "$no @new$out\n";
        continue;
    }
    if ($line === '@new') {
        $redis = new Redis();
        $lastError = null;
        echo "$no @new\n";
        continue;
    }
    [$method, $json] = array_pad(explode(' ', str_replace(['$PORT3', '$PORT2', '$PORT'], [$port3, $port2, $port], $line), 2), 2, '[]');
    $args = json_decode($json, true);
    if (!is_array($args)) {
        echo "$no $method BAD ARGS\n";
        continue;
    }
    if ($fresh) {
        $redis = new Redis();
        $redis->connect('127.0.0.1', (int)$port, 0, null, 0, 0.3);
        $lastError = null;
    }
    $warnings = [];
    $t0 = microtime(true);
    try {
        $out = d($redis->$method(...$args));
    } catch (Throwable $e) {
        $out = 'EXC(' . get_class($e) . '): ' . $e->getMessage();
    }
    if ($timing) {
        $out .= ' t=' . (int)floor((microtime(true) - $t0) * 10);
    }
    if (isset($byRef[strtolower($method)]) && array_key_exists($byRef[strtolower($method)], $args)) {
        $out .= ' ref=' . d($args[$byRef[strtolower($method)]]);
    }
    try {
        $err = $redis->getLastError();
    } catch (Throwable $e) {
        $err = null;
    }
    if ($err !== $lastError) {
        $out .= ' err=' . d($err);
        $lastError = $err;
    }
    foreach ($warnings as $w) {
        $out .= ' warning=' . d($w);
    }
    control($control, 'FAKE.CLEAR');
    echo "$no $method => $out\n";
}
