<?php
// fixture: libmemcached's I/O as php-memcached exposes it, on the fake servers (started with
// --log-connect, so that every new connection is in the wire): OPT_BUFFER_WRITES (requests queued
// until the buffer is full, flushBuffers(), a reading command, quit), OPT_NOREPLY (quiet requests, the
// errors of quiet binary requests read later), the order of fetch() over several servers that answer
// late (fake_delay), the binary protocol's desync after a partially fetched getDelayed(), persistent
// instances that share their connections, and OPT_NO_BLOCK.
//   python3 memcached.py 8130 8131 8132 --log <log> --log-connect &
//   MEMC_PORTS=8130,8131,8132 MEMC_LOG=<log> php -c <ini> memcached-io.php out.json
//   MEMC_IO=out.json MEMC_LOG=<log> cargo test -p php-memcached --test compare_php -- --ignored same_io_as_php
[$P1, $P2, $P3] = array_map('intval', explode(',', getenv('MEMC_PORTS') ?: '8130,8131,8132'));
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


// the instances by handle (destroyed in the order of their creation) and the current one
$objs = [];
$cur = null;
$m = null;
// one operation: [name, args...]
function run($op) {
    global $m, $objs, $cur, $P1, $P2, $P3;
    $port = fn($p) => ['p1' => $P1, 'p2' => $P2, 'p3' => $P3][$p];
    switch ($op[0]) {
        // [new, handle, persistent id]: a new instance becomes the current one
        case 'new': $objs[$op[1]] = new Memcached($op[2]); $cur = $op[1]; $m = $objs[$cur]; return null;
        case 'use': $cur = $op[1]; $m = $objs[$cur]; return null;
        // the instance is destroyed (a persistent one stays in the list of persistent instances)
        case 'drop': if ($cur === $op[1]) { $cur = null; $m = null; } unset($objs[$op[1]]); return null;
        // the fake server of the port delays its replies so many ms (not logged)
        case 'delay': return enc(raw($port($op[1]), "fake_delay $op[2]\r\n"));
        case 'add': return enc($m->add($op[1], dec($op[2])));
        case 'replace': return enc($m->replace($op[1], dec($op[2])));
        case 'prepend': return enc($m->prepend($op[1], $op[2]));
    }
    switch ($op[0]) {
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
        case 'stored': return ['a' => stored([$P1, $P2, $P3], $op[1])];
        case 'getmultiseq': $r = $m->getMulti($op[1]); return is_array($r) ? ['a' => array_map(fn($k) => [(string) $k, enc($r[$k])], array_keys($r))] : enc($r);
        case 'fetchseq':
            $got = [];
            while (is_array($r = $m->fetch())) $got[] = item($r);
            return ['items' => $got, 'last' => enc($r)];
        case 'fetchallseq': $r = $m->fetchAll(); return is_array($r) ? ['items' => array_map('item', $r)] : enc($r);
        case 'sleep': sleep($op[1]); return null;
    }
    throw new Exception("op $op[0]");
}

$s = fn($v) => ['s' => bin2hex($v)];
$BW = Memcached::OPT_BUFFER_WRITES;
$NR = Memcached::OPT_NOREPLY;
$keys = array_map(fn($i) => "k$i", range(0, 11));
$scenarios = [];
foreach (['bin' => true, 'text' => false] as $name => $bin) {
    $start = fn($servers) => array_merge([['new', 'h', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['opt', Memcached::OPT_COMPRESSION, false]],
        array_map(fn($p) => ['addserver', $p], $servers));
    // OPT_BUFFER_WRITES: the storage commands and delete are queued (BUFFERED); a reading command, a
    // full buffer (8196 bytes), flushBuffers() or quit sends them
    $scenarios["$name-buffer"] = array_merge($start(['p1']), [['flush'],
        ['opt', $BW, true], ['getopt', $BW], ['set', 'a', $s('one')], ['set', 'b', $s('two')], ['add', 'b', $s('x')], ['get', 'a'],
        ['delete', 'a', 0], ['delete', 'zz', 0], ['flushbuffers'], ['flushbuffers'],
        ['set', 'n', ['i' => 5]], ['incr', 'n', 2, null], ['decr', 'n', 1],
        ['set', 'c', $s('three')], ['touch', 'c', 100], ['append', 'c', 'x'], ['get', 'c'],
        ['setmulti', [['m1', $s('1')], ['m2', $s('2')]]], ['getmulti', ['m1', 'm2', 'a']],
        ['set', 'big1', $s(str_repeat('x', 5000))], ['set', 'big2', $s(str_repeat('y', 5000))], ['set', 'big3', $s(str_repeat('z', 20000))],
        ['set', 'small', $s('s')], ['stored', ['big1', 'big2', 'big3', 'small']], ['getmulti', ['big1', 'big2', 'big3', 'small']],
        ['set', 't', $s('tt')], ['getdelayed', ['t', 'a', 'b'], false], ['fetchseq'],
        ['set', 'u', $s('uu')], ['version'],
        ['set', 'v', $s('vv')], ['stats', null],
        ['set', 'w', $s('ww')], ['deletemulti', ['w', 'zz']],
        ['set', 'q', $s('qq')], ['quit'], ['get', 'q'],
        ['set', 's', $s('ss')], ['opt', $BW, false], ['get', 's'],
        ['opt', $BW, true], ['set', 'r', $s('rr')], ['set', 'r2', $s('rr')], ['drop', 'h'],
        ['new', 'h2', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['getmulti', ['r', 'r2']],
        ['opt', $BW, true], ['set', 'x1', $s('1')], ['flush'], ['get', 'x1'], ['set', 'x2', $s('2')], ['getallkeys'], ['flushbuffers'], ['drop', 'h2']]);
    // buffered requests to several servers
    $scenarios["$name-buffer-three"] = array_merge($start(['p1', 'p2', 'p3']), [['flush'], ['opt', $BW, true],
        ['setmulti', array_map(fn($k) => [$k, $s("v$k")], $keys)], ['get', 'k1'], ['flushbuffers'],
        ['setmulti', array_map(fn($k) => [$k, $s("w$k")], $keys)], ['getmulti', $keys],
        ['set', 'k3', $s('again')], ['set', 'k4', $s('again')], ['set', 'k5', $s('again')], ['getdelayed', ['k3'], false], ['fetchseq'], ['flushbuffers'],
        ['stored', $keys]]);
    // OPT_NOREPLY: no reply is read; the errors of quiet binary requests come with the next reply
    $scenarios["$name-noreply"] = array_merge($start(['p1']), [['flush'],
        ['opt', $NR, true], ['getopt', $NR], ['set', 'a', $s('one')], ['add', 'a', $s('x')], ['replace', 'zz', $s('x')], ['append', 'a', 'x'],
        ['prepend', 'zz', 'x'], ['get', 'a'],
        ['delete', 'a', 0], ['delete', 'zz', 0], ['get', 'a'],
        ['set', 'n', ['i' => 5]], ['incr', 'n', 2, null], ['decr', 'n', 1], ['incr', 'zz', 1, null], ['touch', 'n', 100], ['touch', 'zz', 100], ['get', 'n'],
        ['add', 'n', $s('x')], ['add', 'n', $s('y')], ['getdelayed', ['n', 'zz'], false], ['fetchseq'],
        ['add', 'n', $s('x')], ['version'], ['add', 'n', $s('x')], ['stats', null], ['add', 'n', $s('x')], ['getallkeys'],
        ['setmulti', [['m1', $s('1')], ['m2', $s('2')]]], ['deletemulti', ['m1', 'zz']], ['getmulti', ['m1', 'm2']],
        ['flush'], ['get', 'm2'],
        // with the buffer too
        ['opt', $BW, true], ['set', 'b1', $s('1')], ['add', 'b1', $s('2')], ['set', 'b2', $s('2')], ['flushbuffers'], ['getmulti', ['b1', 'b2']],
        ['set', 'b3', $s('3')], ['drop', 'h'], ['new', 'h2', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['get', 'b3'], ['drop', 'h2']]);
    // fetch() takes the replies in the order the servers send them: a server with buffered data,
    // else the only one left, else the first that poll() reports readable
    $scenarios["$name-order"] = array_merge($start(['p1', 'p2', 'p3']), [['flush'],
        ['setmulti', array_map(fn($k) => [$k, $s("v$k")], $keys)], ['stored', $keys],
        ['getdelayed', $keys, false], ['fetchloop'],
        // (without delays the order would be the race of the servers)
        ['delay', 'p1', 400], ['delay', 'p2', 200],
        ['getdelayed', $keys, false], ['fetchseq'],
        ['getdelayed', $keys, true], ['fetchallseq'],
        ['getmultiseq', $keys],
        ['delay', 'p1', 0], ['delay', 'p3', 300],
        ['getdelayed', $keys, false], ['fetch'], ['fetch'], ['fetchseq'],
        ['getmultiseq', array_reverse($keys)],
        ['delay', 'p2', 0], ['delay', 'p3', 0], ['getmulti', array_reverse($keys)]]);
    // a getDelayed() fetched only in part, then other commands
    $scenarios["$name-partial"] = array_merge($start(['p1']), [['flush'],
        ['set', 'a', $s('A')], ['set', 'b', $s('B')], ['set', 'c', $s('C')], ['set', 'n', ['i' => 1]],
        ['getdelayed', ['a', 'b', 'c'], false], ['fetch'], ['get', 'a'], ['get', 'b'], ['get', 'c'], ['get', 'a'], ['fetch'],
        ['getdelayed', ['a', 'b', 'c'], false], ['fetch'], ['set', 'x', $s('X')], ['get', 'x'], ['get', 'x'],
        ['getdelayed', ['a', 'b', 'c'], true], ['fetch'], ['getmulti', ['a', 'c']], ['getmulti', ['b']], ['fetch'],
        ['getdelayed', ['a', 'b'], false], ['fetch'], ['incr', 'n', 1, null], ['incr', 'n', 1, null], ['fetch'],
        ['getdelayed', ['a', 'b'], false], ['fetch'], ['version'], ['get', 'a'],
        ['getdelayed', ['a', 'b'], false], ['fetch'], ['touch', 'a', 10], ['delete', 'b', 0], ['get', 'b'],
        ['getdelayed', ['a', 'b', 'c'], false], ['fetch'], ['getdelayed', ['c', 'a'], false], ['fetchseq'], ['get', 'c']]);
    // persistent instances share the server list, the options and the connections
    $pid = "io-$name";
    $scenarios["$name-persistent"] = [
        ['new', 'A', $pid], ['ispristine'], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['addserver', 'p2'], ['set', 'k1', $s('1')], ['set', 'k2', $s('2')],
        ['new', 'B', $pid], ['ispristine'], ['ispersistent'], ['serverlist'], ['get', 'k1'], ['get', 'k2'], ['getmulti', ['k1', 'k2']],
        ['new', 'C', null], ['opt', Memcached::OPT_BINARY_PROTOCOL, $bin], ['addserver', 'p1'], ['addserver', 'p2'], ['get', 'k1'],
        ['use', 'A'], ['get', 'k1'], ['delay', 'p2', 150], ['getdelayed', ['k1', 'k2'], false], ['fetch'],
        ['use', 'B'], ['fetch'], ['fetch'], ['delay', 'p2', 0],
        ['use', 'A'], ['opt', $BW, true], ['set', 'k1', $s('one')], ['use', 'B'], ['getopt', $BW], ['get', 'k1'],
        ['use', 'A'], ['set', 'k2', $s('two')], ['drop', 'A'], ['use', 'B'], ['get', 'k2'], ['opt', $BW, false],
        ['quit'], ['get', 'k1'],
        ['new', 'D', $pid], ['get', 'k2'], ['use', 'C'], ['get', 'k2'], ['quit'], ['get', 'k1'],
        ['drop', 'B'], ['drop', 'C'], ['use', 'D'], ['get', 'k1'], ['resetserverlist'], ['get', 'k1'], ['addserver', 'p3'], ['get', 'k1'], ['drop', 'D'],
        ['new', 'E', $pid], ['serverlist'], ['get', 'k1'], ['drop', 'E']];
    // OPT_NO_BLOCK
    $scenarios["$name-noblock"] = array_merge($start(['p1', 'p2']), [['flush'], ['opt', Memcached::OPT_NO_BLOCK, true],
        ['set', 'a', $s('1')], ['set', 'b', $s('2')], ['get', 'a'], ['getdelayed', ['a', 'b'], false], ['fetchloop'], ['stats', null], ['version'],
        ['getopt', Memcached::OPT_NO_BLOCK], ['incr', 'zz', 1, null], ['delete', 'a', 0], ['opt', Memcached::OPT_NO_BLOCK, false], ['get', 'b']]);
}

$out = [];
foreach ($scenarios as $name => $ops) {
    wire();
    $recs = [];
    foreach ($ops as $op) {
        $ret = @run($op);
        $rec = ['op' => $op, 'ret' => $ret, 'code' => null, 'msg' => null, 'lastcode' => null, 'lastmsg' => null, 'errno' => null];
        if ($m) {
            $rec = ['op' => $op, 'ret' => $ret, 'code' => $m->getResultCode(), 'msg' => $m->getResultMessage(),
                'lastcode' => $m->getLastErrorCode(), 'lastmsg' => preg_replace('/^\(0x[0-9a-f]+\)/', '(PTR)', $m->getLastErrorMessage()),
                'errno' => $m->getLastErrorErrno()];
        }
        $rec['wire'] = wire();
        $recs[] = $rec;
    }
    $m = null; $cur = null; $objs = [];
    foreach (['p1', 'p2', 'p3'] as $p) run(['delay', $p, 0]);
    $out[] = ['name' => $name, 'ops' => $recs];
}
wire();
file_put_contents($argv[1], json_encode(['ports' => [$P1, $P2, $P3], 'scenarios' => $out], JSON_PRETTY_PRINT | JSON_PRESERVE_ZERO_FRACTION));
echo count($out), " scenarios\n";
