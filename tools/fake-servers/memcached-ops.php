<?php
// fixture: \Memcached operations (set of every value type with every serializer and compression,
// get/GET_EXTENDED, increment/decrement, cas, touch, getStats, options) on the fake servers
// (tools/fake-servers/memcached.py 21211 21212 --log <log>), with what PHP returned and what it
// stored, and with MEMC_LOG=<log> the requests every operation sent (the server's log).
// [MEMC_PORTS=21211,21212] [MEMC_LOG=<log>] php -c <ini with memcached> memcached-ops.php out.json; then
// MEMC_OPS=out.json [MEMC_LOG=<log>] cargo test -p php-memcached --test compare_php -- --ignored
$ports = array_map('intval', explode(',', getenv('MEMC_PORTS') ?: '21211,21212'));
$logPath = getenv('MEMC_LOG') ?: null;
// the requests logged since the last call (sorted by server: the servers interleave)
function wire() {
    global $logPath;
    static $offset = 0;
    if (!$logPath) return null;
    usleep(5000);
    // until the servers stopped logging (a loaded machine logs late)
    clearstatcache();
    for ($size = -1, $i = 0; $i < 50 && $size !== filesize($logPath); $i++) { $size = filesize($logPath); usleep(10000); clearstatcache(); }
    clearstatcache();
    $data = (string) file_get_contents($logPath, false, null, $offset);
    $offset += strlen($data);
    $lines = [];
    foreach (explode("\n", $data) as $l) if ($l !== '') { $j = json_decode($l, true); $lines[] = [$j['port'], $j['op'], $j['key'], $j['args']]; }
    usort($lines, fn($a, $b) => $a[0] <=> $b[0]);
    return $lines;
}
function dump($port) { $f = fsockopen('127.0.0.1', $port); fwrite($f, "stats dump\r\n"); $j = fgets($f); fclose($f); return json_decode($j, true); }
mt_srand(7);
$big = str_repeat('abcdefgh', 700) . 'end';
$rand = '';
for ($i = 0; $i < 3000; $i++) $rand .= chr(mt_rand(0, 255));
$values = [
    'str' => 'hello', 'empty' => '', 'big' => $big, 'rand' => $rand, 'int' => 42, 'neg' => -17, 'max' => PHP_INT_MAX,
    'f1' => 1.5, 'f2' => 0.1, 'f3' => 1e20, 'f4' => 1e-5, 'f5' => -0.0, 'f6' => 123456789012345678.0, 'f7' => INF, 'f8' => -INF,
    'f9' => NAN, 'f10' => 1e22, 'f11' => 0.0001, 'f12' => 100.0, 'f13' => 1234567.0, 'f14' => 2.5e-310, 'f15' => 1e15,
    't' => true, 'f' => false, 'arr' => [1, 2, 'a' => 'b'], 'nested' => ['x' => [1.5, true, null], 'y' => str_repeat('z', 2500)],
    'list' => range(1, 600),
];
// a value to JSON (the scalars typed; arrays only as "ser": the serializers are compared by payload)
function enc($v) {
    if (is_string($v)) return ['s' => bin2hex($v)];
    if (is_int($v)) return ['i' => $v];
    if (is_float($v)) return ['d' => is_nan($v) ? 'NAN' : (is_infinite($v) ? ($v > 0 ? 'INF' : '-INF') : var_export($v, true))];
    if (is_bool($v)) return ['b' => $v];
    if ($v === null) return ['n' => null];
    if (is_array($v) && array_key_exists('value', $v) && array_key_exists('cas', $v)) return ['ext' => [enc($v['value']), $v['flags']]];
    if (is_array($v) || is_object($v)) return ['ser' => 1];
    return ['?' => gettype($v)];
}
// an array with its keys and values (the values as enc(): an array value is "ser")
function encdeep($v) {
    if (!is_array($v)) return enc($v);
    $out = [];
    foreach ($v as $k => $x) $out[] = [(string)$k, enc($x)];
    return ['a' => $out];
}
$configs = [
    'bin-igbinary-fastlz' => [Memcached::OPT_BINARY_PROTOCOL => true, Memcached::OPT_SERIALIZER => Memcached::SERIALIZER_IGBINARY],
    'text-php-zlib' => [Memcached::OPT_BINARY_PROTOCOL => false, Memcached::OPT_SERIALIZER => Memcached::SERIALIZER_PHP, Memcached::OPT_COMPRESSION_TYPE => Memcached::COMPRESSION_ZLIB],
    'bin-json-zlib9-prefix' => [Memcached::OPT_BINARY_PROTOCOL => true, Memcached::OPT_SERIALIZER => Memcached::SERIALIZER_JSON, Memcached::OPT_COMPRESSION_TYPE => Memcached::COMPRESSION_ZLIB, Memcached::OPT_COMPRESSION_LEVEL => 9, Memcached::OPT_PREFIX_KEY => 'pfx_', Memcached::OPT_USER_FLAGS => 7],
    'bin-jsonarray-zlib0-ketama' => [Memcached::OPT_BINARY_PROTOCOL => true, Memcached::OPT_LIBKETAMA_COMPATIBLE => true, Memcached::OPT_SERIALIZER => Memcached::SERIALIZER_JSON_ARRAY, Memcached::OPT_COMPRESSION_TYPE => Memcached::COMPRESSION_ZLIB, Memcached::OPT_COMPRESSION_LEVEL => 0],
    'text-nocompress' => [Memcached::OPT_BINARY_PROTOCOL => false, Memcached::OPT_COMPRESSION => false, Memcached::OPT_STORE_RETRY_COUNT => 2],
];
$out = ['ports' => $ports, 'values' => [], 'configs' => []];
foreach ($values as $k => $v) {
    $out['values'][$k] = ['v' => enc($v), 'php' => is_array($v) ? bin2hex(serialize($v)) : null, 'igbinary' => is_array($v) ? bin2hex(igbinary_serialize($v)) : null, 'json' => is_array($v) ? bin2hex(json_encode($v)) : null];
}
foreach ($configs as $name => $options) {
    $m = new Memcached();
    $m->addServer('127.0.0.1', $ports[0]);
    $m->addServer('127.0.0.1', $ports[1]);
    $m->setOptions($options);
    $m->flush();
    wire();
    $ops = [];
    $op = function ($desc, $f) use (&$ops, $m) {
        $r = @$f();
        $ops[] = ['op' => $desc, 'ret' => enc($r), 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(), 'wire' => wire()];
        return $r;
    };
    foreach ($values as $k => $v) $op(['set', $k, $k, 0], fn() => $m->set($k, $v));
    foreach ($values as $k => $v) $op(['get', $k], fn() => $m->get($k));
    $op(['get', 'missing'], fn() => $m->get('missing'));
    $op(['get', 'bad key'], fn() => $m->get('bad key'));
    $op(['get', ''], fn() => $m->get(''));
    $op(['getext', 'str'], fn() => $m->get('str', null, Memcached::GET_EXTENDED));
    $op(['getext', 'missing'], fn() => $m->get('missing', null, Memcached::GET_EXTENDED));
    $op(['incr', 'int', 5, null, 0], fn() => $m->increment('int', 5));
    $op(['decr', 'int', 100, null, 0], fn() => $m->decrement('int', 100));
    $op(['get', 'int'], fn() => $m->get('int'));
    $op(['setlit', 'c', enc(1000), 0], fn() => $m->set('c', 1000));
    $op(['decr', 'c', 1, null, 0], fn() => $m->decrement('c', 1));
    $op(['get', 'c'], fn() => $m->get('c'));
    $op(['incr', 'c', 1, null, 0], fn() => $m->increment('c', 1));
    $op(['incr', 'max', 1, null, 0], fn() => $m->increment('max', 1));
    $op(['incr', 'nokey', 1, null, 0], fn() => $m->increment('nokey', 1));
    $op(['incr', 'new', 3, 10, 0], fn() => $m->increment('new', 3, 10));
    $op(['incr', 'new', 3, 10, 0], fn() => $m->increment('new', 3, 10));
    $op(['decr', 'new2', 3, 10, 100], fn() => $m->decrement('new2', 3, 10, 100));
    $op(['incr', 'str', 1, null, 0], fn() => $m->increment('str', 1));
    $op(['incr', 'int', -1, null, 0], fn() => $m->increment('int', -1));
    $op(['incr', 'bad key', 1, null, 0], fn() => $m->increment('bad key', 1));
    $op(['touch', 'str', 100], fn() => $m->touch('str', 100));
    $op(['touch', 'nokey', 100], fn() => $m->touch('nokey', 100));
    $e = $op(['getext', 'big'], fn() => $m->get('big', null, Memcached::GET_EXTENDED));
    $cas = is_array($e) ? $e['cas'] : 0;
    $op(['cas', 'last', 'big', enc('replaced'), 0], fn() => $m->cas($cas, 'big', 'replaced'));
    $op(['cas', 'last', 'big', enc('replaced'), 0], fn() => $m->cas($cas, 'big', 'replaced'));
    $op(['cas', 'last', 'nokey', enc('x'), 0], fn() => $m->cas($cas, 'nokey', 'x'));
    $op(['cas', 'zero', 'str', enc('x'), 0], fn() => $m->cas(0, 'str', 'x'));
    $op(['get', 'big'], fn() => $m->get('big'));
    $op(['delete', 'f'], fn() => $m->delete('f'));
    $op(['get', 'f'], fn() => $m->get('f'));
    $op(['delete', 'f'], fn() => $m->delete('f'));
    $op(['getmulti', ['str', 'int', 'missing', 'arr']], fn() => $m->getMulti(['str', 'int', 'missing', 'arr']));
    $op(['option', Memcached::OPT_SERIALIZER, 5], fn() => $m->setOption(Memcached::OPT_SERIALIZER, 5));
    $op(['getoption', Memcached::OPT_SERIALIZER], fn() => $m->getOption(Memcached::OPT_SERIALIZER));
    $op(['set', 'arr2', 'arr', 0], fn() => $m->set('arr2', $values['arr']));
    $op(['option', Memcached::OPT_ITEM_SIZE_LIMIT, 100], fn() => $m->setOption(Memcached::OPT_ITEM_SIZE_LIMIT, 100));
    $op(['set', 'big2', 'big', 0], fn() => $m->set('big2', $big));
    $op(['set', 'rand2', 'rand', 0], fn() => $m->set('rand2', $rand));
    $op(['option', Memcached::OPT_ITEM_SIZE_LIMIT, 0], fn() => $m->setOption(Memcached::OPT_ITEM_SIZE_LIMIT, 0));
    $deep = function ($desc, $f) use (&$ops, $m) {
        $r = @$f();
        $ops[] = ['op' => $desc, 'ret' => is_array($r) && !array_key_exists('cas', $r) ? encdeep($r) : enc($r), 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(), 'wire' => wire()];
    };
    $op(['add', 'str', 'str', 0], fn() => $m->add('str', 'hello'));
    $op(['add', 'newadd', 'int', 0], fn() => $m->add('newadd', 42));
    $op(['replace', 'nokey2', 'str', 0], fn() => $m->replace('nokey2', 'hello'));
    $op(['replace', 'newadd', 'f1', 0], fn() => $m->replace('newadd', 1.5));
    $op(['append', 'str', enc('xyz')], fn() => $m->append('str', 'xyz'));
    $op(['prepend', 'str', enc('abc')], fn() => $m->prepend('str', 'abc'));
    $op(['append', 'nokey3', enc('xyz')], fn() => $m->append('nokey3', 'xyz'));
    $op(['append', 'bad key', enc('xyz')], fn() => $m->append('bad key', 'xyz'));
    $op(['get', 'str'], fn() => $m->get('str'));
    $op(['setbykey', 'grp', 'k1', 'str', 0], fn() => $m->setByKey('grp', 'k1', 'hello'));
    $op(['setbykey', 'grp', 'k2', 'arr', 0], fn() => $m->setByKey('grp', 'k2', $values['arr']));
    $op(['setbykey', 'grp2', 'k3', 'int', 0], fn() => $m->setByKey('grp2', 'k3', 42));
    $op(['getbykey', 'grp', 'k1'], fn() => $m->getByKey('grp', 'k1'));
    $op(['getbykey', 'grp2', 'k3'], fn() => $m->getByKey('grp2', 'k3'));
    $op(['getbykey', 'grp', 'k3'], fn() => $m->getByKey('grp', 'k3'));
    $op(['getbykey', 'grp2', 'k1'], fn() => $m->getByKey('grp2', 'k1'));
    $op(['getbykey', 'grp', 'bad key'], fn() => $m->getByKey('grp', 'bad key'));
    $op(['addbykey', 'grp', 'k1', 'str', 0], fn() => $m->addByKey('grp', 'k1', 'hello'));
    $op(['addbykey', 'grp', 'k4', 'str', 0], fn() => $m->addByKey('grp', 'k4', 'hello'));
    $op(['replacebykey', 'grp', 'k4', 'neg', 0], fn() => $m->replaceByKey('grp', 'k4', -17));
    $op(['appendbykey', 'grp', 'k1', enc('-a')], fn() => $m->appendByKey('grp', 'k1', '-a'));
    $op(['prependbykey', 'grp', 'k1', enc('p-')], fn() => $m->prependByKey('grp', 'k1', 'p-'));
    $op(['touchbykey', 'grp', 'k1', 50], fn() => $m->touchByKey('grp', 'k1', 50));
    $op(['touchbykey', 'grp', 'nokey', 50], fn() => $m->touchByKey('grp', 'nokey', 50));
    $op(['setbykey', 'grp', 'cnt', 'int', 0], fn() => $m->setByKey('grp', 'cnt', 42));
    $op(['incrbykey', 'grp', 'cnt', 3, null, 0], fn() => $m->incrementByKey('grp', 'cnt', 3));
    $op(['decrbykey', 'grp', 'cnt', 1, null, 0], fn() => $m->decrementByKey('grp', 'cnt', 1));
    $op(['incrbykey', 'grp', 'cnt2', 3, 7, 0], fn() => $m->incrementByKey('grp', 'cnt2', 3, 7));
    $e = $m->getByKey('grp', 'k4', null, Memcached::GET_EXTENDED);
    $cas = is_array($e) ? $e['cas'] : 0;
    $op(['casbykey', 'last', 'grp', 'k4', enc('casd'), 0], fn() => $m->casByKey($cas, 'grp', 'k4', 'casd'));
    $op(['casbykey', 'last', 'grp', 'k4', enc('casd'), 0], fn() => $m->casByKey($cas, 'grp', 'k4', 'casd'));
    $deep(['getmultibykey', 'grp', ['k1', 'k2', 'k3', 'k4', 'cnt']], fn() => $m->getMultiByKey('grp', ['k1', 'k2', 'k3', 'k4', 'cnt']));
    $op(['setmultibykey', 'grp3', [['m1', enc('a')], ['m2', enc(2)]], 0], fn() => $m->setMultiByKey('grp3', ['m1' => 'a', 'm2' => 2]));
    $deep(['getmultibykey', 'grp3', ['m1', 'm2']], fn() => $m->getMultiByKey('grp3', ['m1', 'm2']));
    $op(['setmulti', [['s1', enc('a')], ['', enc('x')], ['s3', enc(3.5)]], 0], fn() => $m->setMulti(['s1' => 'a', '' => 'x', 's3' => 3.5]));
    $op(['setmulti', [['s4', enc('a')], ['', enc('x')]], 0], fn() => $m->setMulti(['s4' => 'a', '' => 'x']));
    $deep(['getmulti', ['s1', 's3', 's4', 'missing']], fn() => $m->getMulti(['s1', 's3', 's4', 'missing']));
    $deep(['getmulti', []], fn() => $m->getMulti([]));
    $deep(['getmulti', ['']], fn() => $m->getMulti(['']));
    $deep(['getmulti', ['missing', 'missing2']], fn() => $m->getMulti(['missing', 'missing2']));
    $deep(['deletemultibykey', 'grp', ['k1', 'nokey', '', 'k1'], 0], fn() => $m->deleteMultiByKey('grp', ['k1', 'nokey', '', 'k1']));
    $deep(['deletemulti', ['s1', 'missing', 's3'], 0], fn() => $m->deleteMulti(['s1', 'missing', 's3']));
    $deep(['deletemulti', ['s4'], 10], fn() => $m->deleteMulti(['s4'], 10));
    $op(['deletebykey', 'grp', 'k4', 0], fn() => $m->deleteByKey('grp', 'k4'));
    $op(['deletebykey', 'grp', 'k4', 0], fn() => $m->deleteByKey('grp', 'k4'));
    $op(['deletetime', 'newadd', 10], fn() => $m->delete('newadd', 10));
    $deep(['getserverbykey', 'abc'], fn() => $m->getServerByKey('abc'));
    $deep(['getserverbykey', 'xyz'], fn() => $m->getServerByKey('xyz'));
    $deep(['getserverbykey', ''], fn() => $m->getServerByKey(''));
    $deep(['getversion'], fn() => $m->getVersion());
    $op(['checkkey', 'ok'], fn() => $m->checkKey('ok'));
    $op(['checkkey', 'bad key'], fn() => $m->checkKey('bad key'));
    $op(['checkkey', "a\nb"], fn() => $m->checkKey("a\nb"));
    $op(['checkkey', "a\tb"], fn() => $m->checkKey("a\tb"));
    $op(['checkkey', str_repeat('k', 251)], fn() => $m->checkKey(str_repeat('k', 251)));
    $op(['option', Memcached::OPT_COMPRESSION, 1], fn() => $m->setOption(Memcached::OPT_COMPRESSION, true));
    $op(['append', 'str', enc('xyz')], fn() => $m->append('str', 'xyz'));
    $op(['quit'], fn() => $m->quit());
    $op(['get', 'str'], fn() => $m->get('str'));
    $stats = $m->getStats();
    $ops[] = ['op' => ['stats', null], 'ret' => is_array($stats) ? array_map(fn($s) => array_map(fn($v) => [gettype($v), $v], $s), $stats) : $stats, 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(), 'wire' => wire()];
    $stats = $m->getStats('settings');
    $ops[] = ['op' => ['stats', 'settings'], 'ret' => is_array($stats) ? array_map(fn($s) => array_map(fn($v) => [gettype($v), $v], $s), $stats) : $stats, 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(), 'wire' => wire()];
    $stats = @$m->getStats('bogus');
    $ops[] = ['op' => ['stats', 'bogus'], 'ret' => is_array($stats) ? array_map(fn($s) => array_map(fn($v) => [gettype($v), $v], $s), $stats) : $stats, 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(), 'wire' => wire()];
    $stored = [];
    foreach ($ports as $p) foreach (dump($p) as $k => $it) $stored[$k] = [$p, $it[0], $it[1], $it[2] > 0];
    // the instance quits (the closures hold it too)
    unset($op, $deep, $m);
    wire();
    ksort($stored);
    $optionsOut = [];
    foreach ($options as $o => $v) $optionsOut[] = [$o, $v];
    $out['configs'][] = ['name' => $name, 'options' => $optionsOut, 'ops' => $ops, 'stored' => $stored];
}
file_put_contents($argv[1], json_encode($out, JSON_PRETTY_PRINT | JSON_PRESERVE_ZERO_FRACTION));
echo count($out['configs']), " configs\n";
