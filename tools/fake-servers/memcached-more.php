<?php
// fixture: the \Memcached methods beyond memcached-ops.php (getDelayed/getDelayedByKey with fetch,
// fetchAll and the value callback, getAllKeys, getLastError*, setEncodingKey, setBucket, isPersistent,
// isPristine, getLastDisconnectedServer, flushBuffers, setSaslAuthData) over both protocols, with a
// dead server and with none, on the fake servers: what PHP returned, the result code and message,
// libmemcached's last error and the requests every operation sent.
//   python3 memcached.py 8120 8121 --log <log> &
//   MEMC_FAKE_VERSION=1.4.10 python3 memcached.py 8122 --log <log> &
//   MEMC_PORTS=8120,8121,8122 MEMC_DEAD_PORT=8129 MEMC_LOG=<log> php -c <ini> memcached-more.php out.json
//   MEMC_MORE=out.json MEMC_LOG=<log> cargo test -p php-memcached --test compare_php -- --ignored
// (the third port is a server reporting version 1.4.10; nothing may listen on the dead port)
[$P1, $P2, $OLD] = array_map('intval', explode(',', getenv('MEMC_PORTS') ?: '8120,8121,8122'));
$DEAD = (int) (getenv('MEMC_DEAD_PORT') ?: 8129);
$logPath = getenv('MEMC_LOG') ?: null;

// the requests logged since the last call, sorted by server (the servers interleave)
function wire() {
    global $logPath;
    static $offset = 0;
    if (!$logPath) return null;
    usleep(20000);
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
function enc($v) {
    if (is_string($v)) return ['s' => bin2hex($v)];
    if (is_int($v)) return ['i' => $v];
    if (is_float($v)) return ['d' => var_export($v, true)];
    if (is_bool($v)) return ['b' => $v];
    if ($v === null) return ['n' => null];
    return ['?' => gettype($v)];
}
function dec($e) {
    if (isset($e['s'])) return hex2bin($e['s']);
    if (array_key_exists('i', $e)) return $e['i'];
    if (isset($e['d'])) return (float) $e['d'];
    if (array_key_exists('b', $e)) return $e['b'];
    return null;
}
// a result array of fetch()/fetchAll()/the callback: key, value, whether a CAS token came, flags
function item($it) {
    return [$it['key'], enc($it['value']), array_key_exists('cas', $it), $it['flags'] ?? null];
}
function items($list) {
    $out = array_map('item', $list);
    usort($out, fn($a, $b) => strcmp($a[0], $b[0]));
    return $out;
}
function pairs($a) {
    $out = [];
    foreach ($a as $k => $v) $out[] = [(string) $k, is_array($v) ? pairs($v) : enc($v)];
    usort($out, fn($a, $b) => strcmp($a[0], $b[0]));
    return $out;
}
function raw($port, $cmd) {
    $f = fsockopen('127.0.0.1', $port);
    fwrite($f, $cmd);
    $r = fgets($f);
    fclose($f);
    return trim($r);
}
function stored($ports, $keys) {
    $out = [];
    foreach ($ports as $p) {
        $f = fsockopen('127.0.0.1', $p); fwrite($f, "stats dump\r\n"); $d = json_decode(fgets($f), true); fclose($f);
        foreach ($keys as $k) if (isset($d[$k])) $out[] = [$k, $p, $d[$k][0], $d[$k][1]];
    }
    return $out;
}

$m = null;
// one operation: [name, args...]
function run($op) {
    global $m, $P1, $P2, $OLD, $DEAD;
    $port = fn($p) => ['p1' => $P1, 'p2' => $P2, 'old' => $OLD, 'dead' => $DEAD][$p];
    switch ($op[0]) {
        case 'new': $m = new Memcached($op[1]); return null;
        case 'addserver': return enc($m->addServer('127.0.0.1', $port($op[1])));
        case 'opt': return enc($m->setOption($op[1], $op[2]));
        case 'getopt': return enc($m->getOption($op[1]));
        case 'flush': return enc($m->flush());
        case 'set': return enc($m->set($op[1], dec($op[2])));
        case 'get': return enc($m->get($op[1]));
        case 'getext': $r = $m->get($op[1], null, Memcached::GET_EXTENDED); return is_array($r) ? ['ext' => [enc($r['value']), $r['flags']]] : enc($r);
        case 'getmulti': $r = $m->getMulti($op[1]); return is_array($r) ? ['a' => pairs($r)] : enc($r);
        case 'getdelayed': return enc($m->getDelayed($op[1], $op[2]));
        case 'getdelayedbykey': return enc($m->getDelayedByKey($op[1], $op[2], $op[3]));
        case 'getdelayedcb':
            $cb = [];
            $r = $m->getDelayed($op[1], $op[2], function ($memc, $item) use (&$cb) { $cb[] = $item; });
            return ['cb' => items($cb), 'ret' => enc($r)];
        case 'getdelayedbykeycb':
            $cb = [];
            $r = $m->getDelayedByKey($op[1], $op[2], $op[3], function ($memc, $item) use (&$cb) { $cb[] = $item; });
            return ['cb' => items($cb), 'ret' => enc($r)];
        case 'fetch': $r = $m->fetch(); return is_array($r) ? ['item' => item($r)] : enc($r);
        case 'fetchloop':
            $got = [];
            while (is_array($r = $m->fetch())) $got[] = $r;
            return ['items' => items($got), 'last' => enc($r)];
        case 'fetchall': $r = $m->fetchAll(); return is_array($r) ? ['items' => items($r)] : enc($r);
        case 'getallkeys': $r = $m->getAllKeys(); if (is_array($r)) sort($r); return is_array($r) ? ['keys' => $r] : enc($r);
        case 'append': return enc($m->append($op[1], $op[2]));
        case 'incr': return enc($op[3] === null ? $m->increment($op[1], $op[2]) : $m->increment($op[1], $op[2], $op[3]));
        case 'decr': return enc($m->decrement($op[1], $op[2]));
        case 'touch': return enc($m->touch($op[1], $op[2]));
        case 'delete': return enc($m->delete($op[1], $op[2]));
        case 'deletemulti': return ['a' => pairs($m->deleteMulti($op[1]))];
        case 'setmulti': $items = []; foreach ($op[1] as [$k, $v]) $items[$k] = dec($v); return enc($m->setMulti($items));
        case 'cas': return enc($m->cas($op[1], $op[2], dec($op[3])));
        case 'stats': $r = $m->getStats($op[1]); return is_array($r) ? ['servers' => array_keys($r)] : enc($r);
        case 'version': $r = $m->getVersion(); return is_array($r) ? ['a' => pairs($r)] : enc($r);
        case 'serverbykey': $r = $m->getServerByKey($op[1]); return is_array($r) ? ['a' => pairs($r)] : enc($r);
        case 'setencodingkey': return enc($m->setEncodingKey($op[1]));
        case 'setbucket': return enc($m->setBucket($op[1], $op[2], $op[3]));
        case 'setsasl': return enc($m->setSaslAuthData($op[1], $op[2]));
        case 'ispersistent': return enc($m->isPersistent());
        case 'ispristine': return enc($m->isPristine());
        case 'serverlist': return ['a' => array_map(fn($s) => [$s['host'], $s['port'], $s['weight']], $m->getServerList())];
        case 'lastdisconnected': $r = $m->getLastDisconnectedServer(); return is_array($r) ? ['a' => pairs($r)] : enc($r);
        case 'flushbuffers': return enc($m->flushBuffers());
        case 'quit': return enc($m->quit());
        case 'resetserverlist': return enc($m->resetServerList());
        case 'raw': return enc(raw($port($op[1]), hex2bin($op[2])));
        case 'stored': return ['a' => stored([$P1, $P2], $op[1])];
        case 'sleep': sleep($op[1]); return null;
    }
    throw new Exception("op $op[0]");
}

$s = fn($v) => ['s' => bin2hex($v)];
$big = str_repeat('abcdefgh', 400);
$common = [
    ['flush'],
    ['set', 'a', $s('alpha')], ['set', 'b', ['i' => 42]], ['set', 'c', ['d' => '1.5']], ['set', 'd', ['b' => true]],
    ['set', 'e', $s($big)], ['set', 'f', ['b' => false]], ['set', 'g', $s('')],
    ['getdelayed', ['a', 'b', 'zz', 'c', 'd', 'e', 'f', 'g'], false], ['fetchloop'], ['fetch'], ['fetchall'],
    ['getdelayed', ['a', 'b'], true], ['fetchall'], ['fetchall'],
    ['getdelayedbykey', 'grp', ['a', 'b', 'c', 'zz'], false], ['fetchall'],
    ['getdelayedbykey', 'grp', ['a', 'b'], true], ['fetchloop'],
    ['getdelayedcb', ['a', 'b', 'nokey', 'e'], false], ['fetch'],
    ['getdelayedcb', ['a', 'c'], true],
    ['getdelayedcb', ['nokey'], false],
    ['getdelayedbykeycb', 'grp', ['a', 'b'], false],
    ['getdelayed', [], false], ['getdelayed', [''], false], ['getdelayed', ['bad key'], false], ['fetchall'],
    ['getdelayed', ['nokey1', 'nokey2'], false], ['fetch'],
    ['getdelayed', ['a', 'b', 'c'], false], ['get', 'b'], ['fetchall'],
    ['getdelayed', ['a', 'b', 'c'], false], ['getmulti', ['d', 'e']], ['fetchall'],
    ['set', 'a', $s('again')],
    ['opt', Memcached::OPT_USER_FLAGS, 9], ['set', 'uf', $s('flagged')], ['opt', Memcached::OPT_USER_FLAGS, -1],
    // (a binary getDelayed() is fetched to its end before anything else: libmemcached would read
    // the rest of its reply as the reply of the next command)
    ['getdelayed', ['uf'], true], ['fetch'], ['fetch'], ['getdelayed', ['uf'], false], ['fetch'], ['fetch'],
    ['opt', Memcached::OPT_PREFIX_KEY, 'p_'], ['set', 'pa', $s('prefixed')], ['getdelayed', ['pa', 'a'], false], ['fetchloop'],
    ['getallkeys'], ['opt', Memcached::OPT_PREFIX_KEY, ''],
    ['getallkeys'], ['getallkeys'],
    ['get', 'nokey'], ['get', 'bad key'], ['getmulti', ['bad key', 'a']],
    ['delete', 'a', 10], ['getdelayed', ['a'], false], ['fetch'], ['fetch'],
    ['set', 'nn', $s('abc')], ['incr', 'nn', 1, null],
    ['serverbykey', str_repeat('k', 300)], ['serverbykey', ''], ['serverbykey', 'ok'],
    ['stats', 'bogus'], ['stats', null], ['version'], ['version'], ['quit'], ['version'], ['stats', null],
    ['ispersistent'], ['ispristine'], ['lastdisconnected'], ['flushbuffers'],
    ['getopt', Memcached::OPT_DISTRIBUTION],
    ['setbucket', [], null, 0], ['setbucket', [0, 1], [1], 0], ['setbucket', [0, 1], null, -1], ['setbucket', [0, -1], null, 0],
    ['setbucket', [1, 0, 0, 1, 1, 1, 0, 1], [0, 0, 0, 0, 0, 0, 0, 0], 3], ['getopt', Memcached::OPT_DISTRIBUTION],
    ['serverbykey', 'a'], ['serverbykey', 'b'], ['serverbykey', 'c'], ['serverbykey', 'd'], ['serverbykey', 'e'], ['serverbykey', 'f'], ['serverbykey', 'g'], ['serverbykey', 'h'],
    ['set', 'k1', $s('1')], ['set', 'k2', $s('2')], ['set', 'k3', $s('3')], ['set', 'k4', $s('4')], ['set', 'k5', $s('5')], ['set', 'k6', $s('6')],
    ['stored', ['k1', 'k2', 'k3', 'k4', 'k5', 'k6']],
    ['setbucket', [1, 0, 1], null, 0], ['serverbykey', 'a'], ['serverbykey', 'b'], ['serverbykey', 'c'],
    ['opt', Memcached::OPT_DISTRIBUTION, Memcached::DISTRIBUTION_MODULA], ['serverbykey', 'a'], ['serverbykey', 'b'],
    ['opt', Memcached::OPT_DISTRIBUTION, 6], ['serverbykey', 'a'], ['serverbykey', 'b'],
    ['opt', Memcached::OPT_DISTRIBUTION, Memcached::DISTRIBUTION_MODULA],
    // the encoding key: values encrypted (the text protocol decrypts them, the binary one doesn't)
    ['flush'], ['setencodingkey', 'secret'],
    ['set', 'ea', $s('hello')], ['set', 'eb', $s(str_repeat('x', 16))], ['set', 'ec', ['i' => 42]], ['set', 'ed', ['d' => '2.5']],
    ['set', 'ee', $s($big)], ['set', 'ef', ['b' => true]],
    ['stored', ['ea', 'eb', 'ec', 'ed', 'ee', 'ef']],
    ['get', 'ea'], ['get', 'eb'], ['get', 'ec'], ['getmulti', ['ea', 'eb', 'ed', 'ef']],
    ['getdelayed', ['ea', 'eb'], false], ['fetchall'],
    ['opt', Memcached::OPT_COMPRESSION, false], ['append', 'ea', 'zz'], ['incr', 'ec', 1, null], ['decr', 'ec', 1],
    ['touch', 'ea', 100], ['cas', 1, 'ea', $s('x')],
    ['setencodingkey', 'other'], ['get', 'eb'], ['setencodingkey', ''], ['set', 'ez', $s('zero key')], ['get', 'ez'], ['stored', ['ez']],
];
$scenarios = [];
foreach (['bin' => true, 'text' => false] as $name => $bin) {
    $scenarios["$name-two"] = array_merge([['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['addserver', 'p2']], $common);
    if (!$bin) {
        // another command on a server with replies pending: they are read away (the text protocol)
        $scenarios["$name-two"] = array_merge($scenarios["$name-two"], [['getdelayed', ['k1', 'k2', 'k3', 'zz'], false], ['set', 'k1', $s('again')], ['fetchloop'],
            ['getdelayed', ['k1', 'k2', 'k3'], false], ['fetch'], ['incr', 'k2', 1, null], ['fetchloop']]);
    }
    // one server: the order of fetch() is the server's
    $scenarios["$name-one"] = [
        ['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['flush'],
        ['set', 'a', $s('1')], ['set', 'b', $s('2')], ['set', 'c', ['i' => 3]],
        ['getdelayed', ['c', 'a', 'zz', 'b'], false], ['fetch'], ['fetch'], ['fetch'], ['fetch'], ['fetch'],
        ['getdelayed', ['a', 'b'], true], ['fetch'], ['fetchall'],
        // values PHP can't read: an unknown type, compressed data that isn't
        ['raw', 'p1', bin2hex("set bad 15 0 3\r\nabc\r\n")], ['raw', 'p1', bin2hex("set badz 17 0 3\r\nabc\r\n")],
        ['get', 'bad'], ['get', 'badz'], ['getmulti', ['bad', 'a']], ['getmulti', ['a', 'bad', 'b']], ['getmulti', ['bad']],
        ['getdelayed', ['bad', 'a'], false], ['fetch'], ['fetch'], ['fetch'],
        ['getdelayed', ['a', 'bad', 'b'], false], ['fetchall'],
        ['getdelayed', ['bad', 'a'], false], ['fetchall'],
        ['getdelayedcb', ['a', 'bad', 'b'], false],
        // values the encoding key can't decrypt (only the text protocol decrypts)
        ['flush'], ['setencodingkey', 'kk'], ['set', 'e1', $s('one')], ['raw', 'p1', bin2hex("set p1 0 0 5\r\nplain\r\n")], ['set', 'e2', $s('two')],
        ['raw', 'p1', bin2hex("set p16 0 0 16\r\nqqqqqqqqqqqqqqqq\r\n")],
        ['get', 'p1'], ['get', 'p16'], ['get', 'e1'],
        ['getmulti', ['e1', 'p1', 'e2']], ['getmulti', ['p1', 'e1']],
        ['getdelayed', ['e1', 'p1', 'e2'], false], ['fetch'], ['fetch'], ['fetch'], ['fetch'],
        ['getdelayed', ['e1', 'p1', 'e2'], false], ['fetchall'], ['fetchall'],
        ['getdelayedcb', ['e1', 'p1', 'e2'], false], ['fetch'],
        ['getdelayedcb', ['p1', 'e2'], false],
        ['incr', 'e1', 1, 5], ['decr', 'e1', 1],
    ];
    // a server that refuses connections
    $dead = [
        ['set', 'k1', $s('1')], ['set', 'k3', $s('3')], ['set', 'k2', $s('2')], ['set', 'k4', $s('4')],
        ['getmulti', ['k1', 'k2', 'k3', 'k4']], ['getdelayed', ['k1', 'k2', 'k3', 'k4'], false], ['fetchloop'],
        ['getmulti', ['k2', 'k1']], ['getdelayed', ['k2', 'k1'], false], ['fetch'],
        ['getmulti', ['k4', 'k3']], ['getdelayed', ['k4', 'k3'], false], ['fetchall'],
        ['get', 'k1'], ['get', 'k3'], ['touch', 'k1', 10], ['touch', 'k3', 10], ['delete', 'k1', 0],
        ['deletemulti', ['k1', 'k2', 'k3']], ['incr', 'k1', 1, null], ['setmulti', [['k1', $s('x')], ['k3', $s('y')]]],
        ['stats', null], ['version'], ['flush'], ['getallkeys'], ['lastdisconnected'],
    ];
    $scenarios["$name-dead"] = array_merge([['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['addserver', 'dead']], $dead);
    // every operation on a fresh instance with only the dead server: the first failure, then the
    // disabled server
    foreach ([['get', 'a'], ['getmulti', ['a', 'b']], ['getdelayed', ['a', 'b'], false], ['set', 'a', $s('v')], ['append', 'a', 'v'],
              ['cas', 5, 'a', $s('v')], ['touch', 'a', 5], ['delete', 'a', 0], ['deletemulti', ['a', 'b']], ['setmulti', [['a', ['i' => 1]], ['b', ['i' => 2]]]],
              ['incr', 'a', 1, null], ['decr', 'a', 1], ['incr', 'a', 1, 5], ['stats', null], ['version'], ['flush'], ['getallkeys']] as $i => $op) {
        $scenarios["$name-dead-only-$i"] = [['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['opt', Memcached::OPT_COMPRESSION, false],
            ['addserver', 'dead'], $op, $op, ['fetch'], ['lastdisconnected']];
    }
    $scenarios["$name-none"] = [['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin],
        ['get', 'a'], ['set', 'a', $s('v')], ['getdelayed', ['a'], false], ['fetch'], ['fetchall'], ['getallkeys'], ['flush'],
        ['stats', null], ['version'], ['serverbykey', 'a'], ['getdelayedcb', ['a'], false], ['lastdisconnected']];
}
$scenarios['text-old-server'] = [['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, false], ['addserver', 'old'], ['flush'],
    ['set', 'x', $s('1')], ['set', 'y', $s($big)], ['getallkeys'], ['version']];
$scenarios['text-two-servers-allkeys'] = [['new', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, false], ['addserver', 'p1'], ['addserver', 'p2'], ['flush'],
    ['set', 'x', $s('1')], ['set', 'y', $s($big)], ['set', 'z', ['i' => 3]], ['getallkeys'], ['addserver', 'old'], ['getallkeys'], ['version']];
$scenarios['sasl'] = [['new', null], ['addserver', 'p1'], ['setsasl', 'user', 'pass'],
    ['opt', Memcached::OPT_BINARY_PROTOCOL, true], ['setsasl', 'user', 'bad'], ['get', 'a'], ['get', 'a'], ['set', 'a', $s('v')],
    ['setsasl', 'user', 'pass'], ['set', 'a', $s('v')], ['get', 'a'], ['setsasl', 'user', 'pass'], ['get', 'a'],
    ['lastdisconnected'], ['opt', Memcached::OPT_BINARY_PROTOCOL, false], ['get', 'a']];
$scenarios['persistent'] = [['new', 'pid-more'], ['ispersistent'], ['ispristine'], ['serverlist'], ['addserver', 'p1'], ['opt', Memcached::OPT_PREFIX_KEY, 'pp_'],
    ['new', 'pid-more'], ['ispersistent'], ['ispristine'], ['serverlist'], ['getopt', Memcached::OPT_PREFIX_KEY], ['set', 'pk', $s('v')], ['stored', ['pp_pk']],
    ['new', null], ['ispersistent'], ['ispristine'], ['serverlist'],
    ['new', 'pid-other'], ['ispristine'], ['serverlist']];

$out = [];
foreach ($scenarios as $name => $ops) {
    wire();
    $recs = [];
    foreach ($ops as $op) {
        $ret = @run($op);
        $recs[] = ['op' => $op, 'ret' => $ret, 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(),
            'lastcode' => $m->getLastErrorCode(), 'lastmsg' => preg_replace('/^\(0x[0-9a-f]+\)/', '(PTR)', $m->getLastErrorMessage()),
            'errno' => $m->getLastErrorErrno(), 'wire' => wire()];
    }
    $m = null;
    $out[] = ['name' => $name, 'ops' => $recs];
}
wire();
file_put_contents($argv[1], json_encode(['ports' => [$P1, $P2, $OLD], 'dead' => $DEAD, 'scenarios' => $out], JSON_PRETTY_PRINT | JSON_PRESERVE_ZERO_FRACTION));
echo count($out), " scenarios\n";
