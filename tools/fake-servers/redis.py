#!/usr/bin/env python3
"""A fake Redis server (RESP2) for the interop tests of the Rust Redis client: no Redis is installed.
Usage: redis.py PORT[,PORT…] [--password PW] [--log FILE] [--log-full FILE] [--tls CERT KEY]
[--sentinel NAME HOST:PORT] [--cluster]. Databases 0-15; keys expire.

Data commands with Redis semantics (enough for client tests, not a database): strings (GET, SET with
EX/PX/EXAT/PXAT/NX/XX/KEEPTTL/GET, SETEX, PSETEX, SETNX, GETSET, GETDEL, GETEX, MGET, MSET, MSETNX, APPEND,
STRLEN, INCR*, DECR*, GETRANGE, SETRANGE, GETBIT, SETBIT, BITCOUNT, BITPOS, BITOP, LCS), keys (DEL,
UNLINK, EXISTS, TYPE, TTL, PTTL, EXPIRE*, PEXPIRE*, EXPIRETIME, PEXPIRETIME, PERSIST, TOUCH, RENAME,
RENAMENX, COPY, MOVE, RANDOMKEY, KEYS, SCAN, DBSIZE, SWAPDB, DUMP, RESTORE, SORT, OBJECT), hashes (H*),
lists (L*, R*, B*), sets (S*), sorted sets (Z*, BZ*), HyperLogLog as exact sets (PF*), MULTI/EXEC/
DISCARD/WATCH/UNWATCH, SCRIPT LOAD/EXISTS/FLUSH and EVAL/EVALSHA (no Lua: the reply is the list of KEYS
followed by ARGV), PUBLISH, PUBSUB, server commands with fixed replies (INFO, TIME, LASTSAVE, CONFIG,
CLIENT, COMMAND, SLOWLOG, ROLE, WAIT ...). "DEBUG DUMP" returns the items of the current database as JSON.

Test control (not logged): "FAKE.NEXT <resp>" queues a raw RESP reply that the next data command returns
instead of its own (in the order queued, for any connection); "FAKE.CASE <n>" writes a marker {"case": n}
to the logs; "FAKE.CLEAR" empties the queue; "FAKE.RESET" flushes all databases and the queue.
Connection tests: "FAKE.CONNLOG 1|0" logs every connection ({"connect": port, "conn": n}, before its first
command, so that the log does not depend on when the server accepts it) while on; "FAKE.KILL" closes every client connection but the control connections (the ones that sent FAKE.*);
"FAKE.LISTEN PORT [DELAY_MS]" starts listening on another port with its own databases (after DELAY_MS,
connections are refused until then), "FAKE.UNLISTEN PORT" stops listening there and closes its connections.
--log: one JSON line per command (port, db, the first three arguments); --log-full: every argument and
the connection number.
--tls: the connections are TLS with the certificate CERT and its key KEY.
--sentinel: a Sentinel that names HOST:PORT the master NAME (SENTINEL get-master-addr-by-name, an empty
list for SENTINEL slaves/replicas/sentinels), and no data commands.
--cluster: a Redis Cluster of one master per port, the 16384 slots split between them in order: CLUSTER
SLOTS, MOVED for a key of another node's slot, CROSSSLOT, ASKING; "CLUSTER SETSLOT <slot> NODE <port>"
moves a slot (the keys stay), "CLUSTER SETSLOT <slot> MIGRATING <port>" makes the owner answer ASK for a
key of the slot it doesn't have."""
import fnmatch, hashlib, json, math, random, socketserver, ssl, sys, threading, time

args = sys.argv[1:]
opts = {}
for name, n in (('--password', 1), ('--log', 1), ('--log-full', 1), ('--tls', 2), ('--sentinel', 2), ('--cluster', 0)):
    if name in args:
        i = args.index(name); opts[name] = args[i + 1:i + 1 + n]; del args[i:i + 1 + n]
        if n == 1:
            opts[name] = opts[name][0]
ports = [int(p) for p in args[0].split(',')]
lock = threading.RLock()
cluster = '--cluster' in opts
# the slot owners (ports) and the slots being migrated: slot -> target port
owner = [ports[min(len(ports) - 1, s * len(ports) // 16384)] for s in range(16384)]
migrating = {}
# queued raw replies (FAKE.NEXT), loaded scripts, key versions for WATCH, connection numbers
next_replies = []
scripts = {}
versions = {}
conn_seq = [0]
# FAKE.CONNLOG, the open client connections (socket, Conn) and the servers started by FAKE.LISTEN
connlog = [False]
open_conns = {}
extra_servers = {}


def crc16(data):
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
            crc &= 0xffff
    return crc


def key_slot(k):
    s = k.find(b'{')
    if s >= 0:
        e = k.find(b'}', s + 1)
        if e > s + 1:
            k = k[s + 1:e]
    return crc16(k) & 16383


def log(entry, full=None):
    with lock:
        if '--log' in opts and entry is not None:
            with open(opts['--log'], 'a') as f:
                f.write(json.dumps(entry) + '\n')
        if '--log-full' in opts and full is not None:
            with open(opts['--log-full'], 'a') as f:
                f.write(json.dumps(full) + '\n')


class Err(Exception):
    pass


WRONGTYPE = 'WRONGTYPE Operation against a key holding the wrong kind of value'
NOTINT = 'ERR value is not an integer or out of range'
NOTFLOAT = 'ERR value is not a valid float'
SYNTAX = 'ERR syntax error'


class Status(str):
    pass


def enc(v):
    """a Python value as RESP: None nil bulk, bytes bulk, str-Status status, int, float (bulk), list"""
    if v is None:
        return b'$-1\r\n'
    if isinstance(v, Status):
        return b'+' + v.encode() + b'\r\n'
    if isinstance(v, bool):
        return b':%d\r\n' % int(v)
    if isinstance(v, int):
        return b':%d\r\n' % v
    if isinstance(v, float):
        return enc(fmt_float(v))
    if isinstance(v, str):
        return enc(v.encode())
    if isinstance(v, bytes):
        return b'$%d\r\n%s\r\n' % (len(v), v)
    if isinstance(v, NilArray):
        return b'*-1\r\n'
    if isinstance(v, (list, tuple)):
        return b'*%d\r\n' % len(v) + b''.join(enc(x) for x in v)
    raise TypeError(v)


class NilArray:
    pass


NIL_ARRAY = NilArray()
OK = Status('OK')


def bulk(v):
    return enc(v)


def arr(items):
    return b'*%d\r\n' % len(items) + b''.join(items)


def fmt_float(f):
    if f == math.inf:
        return b'inf'
    if f == -math.inf:
        return b'-inf'
    if f == int(f) and abs(f) < 1e17:
        return b'%d' % int(f)
    return repr(f).encode()


def to_int(b):
    try:
        if b.strip() != b or (len(b) > 1 and b.lstrip(b'-')[:1] == b'0'):
            raise ValueError
        return int(b)
    except ValueError:
        raise Err(NOTINT)


def to_float(b):
    try:
        s = b.decode().lower()
        if s in ('inf', '+inf'):
            return math.inf
        if s == '-inf':
            return -math.inf
        return float(s)
    except ValueError:
        raise Err(NOTFLOAT)


def score_bound(b):
    """a ZRANGEBYSCORE bound: (value, exclusive)"""
    if b[:1] == b'(':
        return to_float(b[1:]), True
    try:
        return to_float(b), False
    except Err:
        raise Err('ERR min or max is not a float')


def lex_bound(b):
    if b == b'-':
        return None, -1
    if b == b'+':
        return None, 1
    if b[:1] == b'(':
        return b[1:], True
    if b[:1] == b'[':
        return b[1:], False
    raise Err('ERR min or max not valid string range item')


def live(db, k):
    item = db.get(k)
    if item and item[1] and item[1] <= time.time():
        del db[k]
        return None
    return item


def kind(v):
    return {bytes: 'string', dict: 'hash', list: 'list', set: 'set', ZSet: 'zset', Stream: 'stream'}[type(v)]


class ZSet(dict):
    def ordered(self):
        return sorted(self.items(), key=lambda kv: (kv[1], kv[0]))


class Stream(list):
    pass


def touch(db_index, k):
    versions[(db_index, k)] = versions.get((db_index, k), 0) + 1


def norm_range(start, stop, n):
    if start < 0:
        start = max(n + start, 0)
    if stop < 0:
        stop = n + stop
    stop = min(stop, n - 1)
    return start, stop


def parse_flags(rest, names):
    up = [x.upper() for x in rest]
    return {n: (n.encode() in up) for n in names}


class Conn:
    def __init__(self, port):
        with lock:
            conn_seq[0] += 1
            self.id = conn_seq[0]
        self.db_index = 0
        self.authed = '--password' not in opts
        self.asking = False
        self.multi = None
        self.watched = {}
        self.dirty = False
        self.port = port
        self.name = None
        self.control = False


class Handler(socketserver.StreamRequestHandler):
    def read_command(self):
        line = self.rfile.readline()
        if not line:
            raise EOFError
        if not line.startswith(b'*'):
            return line.strip().split(b' ')
        n = int(line[1:])
        parts = []
        for _ in range(n):
            ln = int(self.rfile.readline()[1:])
            parts.append(self.rfile.read(ln + 2)[:-2])
        return parts

    def handle(self):
        port = self.server.server_address[1]
        c = Conn(port)
        with lock:
            open_conns[c.id] = (self.request, c)
        logged = False
        try:
            while True:
                cmd = self.read_command()
                if not cmd or not cmd[0]:
                    continue
                name = cmd[0].upper().decode('latin1')
                if name.startswith('FAKE.'):
                    c.control = True
                    self.wfile.write(self.fake(name, cmd))
                    continue
                if connlog[0] and not logged:
                    log({'connect': port}, {'connect': port, 'conn': c.id})
                logged = True
                log({'port': port, 'db': c.db_index, 'cmd': [x.decode('latin1') for x in cmd[:3]]},
                    {'conn': c.id, 'cmd': [x.decode('latin1') for x in cmd]})
                out = self.dispatch(c, name, cmd)
                if out is None:
                    return
                self.wfile.write(out)
        except (EOFError, ConnectionError, ValueError, OSError):
            pass
        finally:
            with lock:
                open_conns.pop(c.id, None)

    def fake(self, name, cmd):
        with lock:
            if name == 'FAKE.NEXT':
                next_replies.append(cmd[1])
            elif name == 'FAKE.CASE':
                log({'case': cmd[1].decode()}, {'case': cmd[1].decode()})
            elif name == 'FAKE.CLEAR':
                next_replies.clear()
            elif name == 'FAKE.RESET':
                for d in self.server.dbs:
                    d.clear()
                next_replies.clear(); scripts.clear(); versions.clear()
            elif name == 'FAKE.CONNLOG':
                connlog[0] = cmd[1] == b'1'
                log(None, {'connlog': connlog[0]})
            elif name == 'FAKE.KILL':
                kill(lambda c: not c.control)
            elif name == 'FAKE.LISTEN':
                p, delay = int(cmd[1]), (int(cmd[2]) if len(cmd) > 2 else 0) / 1000
                def start():
                    srv = Server(('127.0.0.1', p))
                    extra_servers[p] = srv
                    threading.Thread(target=srv.serve_forever, daemon=True).start()
                if delay:
                    threading.Timer(delay, start).start()
                else:
                    start()
            elif name == 'FAKE.UNLISTEN':
                p = int(cmd[1])
                srv = extra_servers.pop(p, None)
                if srv:
                    srv.shutdown(); srv.server_close()
                kill(lambda c: c.port == p)
        return b'+OK\r\n'

    def dispatch(self, c, name, cmd):
        with lock:
            if next_replies:
                return next_replies.pop(0)
        dbs = self.server.dbs
        port = c.port
        keys = {'GET': cmd[1:2], 'MGET': cmd[1:], 'SET': cmd[1:2], 'SETEX': cmd[1:2], 'EXISTS': cmd[1:], 'DEL': cmd[1:], 'UNLINK': cmd[1:], 'TTL': cmd[1:2]}.get(name)
        if cluster and keys and c.authed:
            slots = {key_slot(k) for k in keys}
            slot = slots.pop()
            with lock:
                own, target = owner[slot], migrating.get(slot)
                missing = any(not live(dbs[c.db_index], k) for k in keys)
            redirect = None
            if slots:
                redirect = b'-CROSSSLOT Keys in request don\'t hash to the same slot\r\n'
            elif own != port and not (c.asking and target == port):
                redirect = b'-MOVED %d 127.0.0.1:%d\r\n' % (slot, own)
            elif own == port and target and missing:
                redirect = b'-ASK %d 127.0.0.1:%d\r\n' % (slot, target)
            if redirect:
                c.asking = False
                return redirect
        if name != 'ASKING':
            c.asking = False
        if name == 'ASKING':
            c.asking = True
            return b'+OK\r\n'
        if name == 'SENTINEL' and '--sentinel' in opts:
            sub = cmd[1].lower().decode() if len(cmd) > 1 else ''
            master, addr = opts['--sentinel']
            h, p = addr.rsplit(':', 1)
            known = len(cmd) > 2 and cmd[2].decode('latin1') == master
            info = lambda name, ip, port, flags: arr([bulk(x) for x in (b'name', name, b'ip', ip, b'port', port, b'flags', flags, b'num-other-sentinels', b'0')])
            if sub == 'get-master-addr-by-name':
                return arr([bulk(h.encode()), bulk(p.encode())]) if known else b'*-1\r\n'
            if sub == 'master':
                return info(master.encode(), h.encode(), p.encode(), b'master') if known else b'-ERR No such master with that name\r\n'
            if sub == 'masters':
                return arr([info(master.encode(), h.encode(), p.encode(), b'master')])
            if sub in ('slaves', 'replicas', 'sentinels'):
                if not known:
                    return b'-ERR No such master with that name\r\n'
                return arr([info(b'127.0.0.1:26380', b'127.0.0.1', b'26380', b'sentinel')]) if sub == 'sentinels' else b'*0\r\n'
            if sub == 'ckquorum':
                return b'+OK 1 usable Sentinels. Quorum and failover authorization can be reached\r\n' if known else b'-ERR No such master with that name\r\n'
            if sub == 'failover':
                return b'-NOGOODSLAVE No suitable replica to promote\r\n' if known else b'-ERR No such master with that name\r\n'
            if sub == 'flushconfig':
                return b'+OK\r\n'
            if sub == 'myid':
                return bulk(b'0123456789abcdef0123456789abcdef01234567')
            if sub == 'reset':
                return b':%d\r\n' % (1 if fnmatch.fnmatchcase(master, cmd[2].decode('latin1')) else 0)
            return b"-ERR Unknown sentinel subcommand '%s'\r\n" % cmd[1]
        if '--sentinel' in opts and name not in ('AUTH', 'PING', 'INFO', 'CLIENT', 'HELLO', 'QUIT', 'ROLE'):
            return b"-ERR unknown command '%s'\r\n" % cmd[0]
        if name == 'CLUSTER' and cluster:
            return self.cluster(cmd)
        if name == 'AUTH':
            ok = cmd[-1].decode() == opts.get('--password')
            if '--password' not in opts:
                return b'-ERR AUTH <password> called without any password configured for the default user. Are you sure your configuration is correct?\r\n'
            c.authed = ok
            return b'+OK\r\n' if ok else b'-WRONGPASS invalid username-password pair or user is disabled.\r\n'
        if name == 'QUIT':
            self.wfile.write(b'+OK\r\n')
            return None
        if not c.authed and name not in ('HELLO',):
            return b'-NOAUTH Authentication required.\r\n'
        # transactions
        if c.multi is not None and name not in ('EXEC', 'DISCARD', 'MULTI', 'WATCH'):
            c.multi.append((name, cmd))
            return b'+QUEUED\r\n'
        if name == 'MULTI':
            if c.multi is not None:
                return b'-ERR MULTI calls can not be nested\r\n'
            c.multi = []
            return b'+OK\r\n'
        if name == 'DISCARD':
            if c.multi is None:
                return b'-ERR DISCARD without MULTI\r\n'
            c.multi = None; c.watched = {}
            return b'+OK\r\n'
        if name == 'EXEC':
            if c.multi is None:
                return b'-ERR EXEC without MULTI\r\n'
            queued, c.multi = c.multi, None
            with lock:
                dirty = any(versions.get(k, 0) != v for k, v in c.watched.items())
                c.watched = {}
                if dirty:
                    return b'*-1\r\n'
                return arr([self.run(c, n, q) for n, q in queued])
        if name == 'WATCH':
            if c.multi is not None:
                return b'-ERR WATCH inside MULTI is not allowed\r\n'
            with lock:
                for k in cmd[1:]:
                    c.watched[(c.db_index, k)] = versions.get((c.db_index, k), 0)
            return b'+OK\r\n'
        if name == 'UNWATCH':
            c.watched = {}
            return b'+OK\r\n'
        with lock:
            return self.run(c, name, cmd)

    def cluster(self, cmd):
        sub = cmd[1].upper()
        if sub == b'SLOTS':
            with lock:
                ranges, start = [], 0
                for s_ in range(1, 16385):
                    if s_ == 16384 or owner[s_] != owner[start]:
                        ranges.append(arr([b':%d\r\n' % start, b':%d\r\n' % (s_ - 1), arr([bulk(b'127.0.0.1'), b':%d\r\n' % owner[start], bulk(b'%040d' % owner[start])])]))
                        start = s_
            return arr(ranges)
        if sub == b'SETSLOT':
            slot, how, p = int(cmd[2]), cmd[3].upper(), int(cmd[4])
            with lock:
                if how == b'NODE':
                    owner[slot] = p; migrating.pop(slot, None)
                else:
                    migrating[slot] = p
            return b'+OK\r\n'
        if sub == b'KEYSLOT':
            return b':%d\r\n' % key_slot(cmd[2])
        return b'-ERR unknown subcommand\r\n'

    def run(self, c, name, cmd):
        try:
            fn = getattr(self, 'c_' + name.lower().replace('.', '_'), None)
            if fn is None:
                return b"-ERR unknown command '%s', with args beginning with: \r\n" % cmd[0]
            r = fn(c, cmd[1:])
            return enc(r)
        except Err as e:
            return b'-' + str(e).encode() + b'\r\n'
        except IndexError:
            return b"-ERR wrong number of arguments for '%s' command\r\n" % name.lower().encode()

    # helpers
    def db(self, c):
        return self.server.dbs[c.db_index]

    def get(self, c, k, typ=None):
        it = live(self.db(c), k)
        if not it:
            return None
        if typ is not None and not isinstance(it[0], typ):
            raise Err(WRONGTYPE)
        return it[0]

    def put(self, c, k, v, exp=None):
        db = self.db(c)
        old = live(db, k)
        if exp is None:
            exp = old[1] if old else 0
        db[k] = (v, exp)
        touch(c.db_index, k)

    def remove(self, c, k):
        db = self.db(c)
        if live(db, k):
            del db[k]
            touch(c.db_index, k)
            return True
        return False

    def container(self, c, k, typ):
        v = self.get(c, k, typ)
        if v is None:
            v = typ()
            self.put(c, k, v, 0)
        else:
            touch(c.db_index, k)
        return v

    def cleanup(self, c, k):
        v = self.get(c, k)
        if v is not None and not isinstance(v, bytes) and len(v) == 0:
            self.remove(c, k)

    # connection and server
    def c_unwatch(self, c, a):
        # UNWATCH queued inside MULTI (outside it, dispatch() answers it)
        c.watched = {}
        return Status('OK')

    def c_ping(self, c, a):
        return Status('PONG') if not a else a[0]

    def c_echo(self, c, a):
        return a[0]

    def c_select(self, c, a):
        i = to_int(a[0])
        if cluster and i != 0:
            raise Err('ERR SELECT is not allowed in cluster mode')
        if not 0 <= i < 16:
            raise Err('ERR DB index is out of range')
        c.db_index = i
        return OK

    def c_swapdb(self, c, a):
        i, j = to_int(a[0]), to_int(a[1])
        dbs = self.server.dbs
        dbs[i], dbs[j] = dbs[j], dbs[i]
        return OK

    def c_client(self, c, a):
        sub = a[0].upper()
        if sub == b'SETNAME':
            c.name = a[1]; return OK
        if sub == b'GETNAME':
            return c.name
        if sub == b'ID':
            return c.id
        if sub == b'LIST':
            return b'id=%d addr=127.0.0.1:50000 laddr=127.0.0.1:6379 fd=8 name=%s age=0 idle=0 flags=N db=%d cmd=client|list\n' % (c.id, c.name or b'', c.db_index)
        if sub == b'INFO':
            return b'id=%d addr=127.0.0.1:50000 name=%s db=%d\n' % (c.id, c.name or b'', c.db_index)
        if sub == b'KILL':
            return OK if len(a) == 2 else 0
        return OK

    def c_hello(self, c, a):
        raise Err("ERR unknown command 'HELLO'")

    def c_reset(self, c, a):
        c.db_index, c.multi, c.watched, c.name = 0, None, {}, None
        return Status('RESET')

    def c_info(self, c, a):
        mode = b'cluster' if cluster else b'sentinel' if '--sentinel' in opts else b'standalone'
        info = b'# Server\r\nredis_version:7.2.0\r\nredis_mode:%s\r\ntcp_port:%d\r\n' % (mode, c.port)
        if a and a[0].lower() in (b'memory', b'all', b'everything', b'default'):
            info += b'# Memory\r\nused_memory:1000000\r\nmaxmemory:0\r\nmaxmemory_policy:noeviction\r\nmem_fragmentation_ratio:1.50\r\n'
        if not a or a[0].lower() in (b'keyspace', b'all', b'everything', b'default'):
            info += b'# Keyspace\r\n'
            for i, d in enumerate(self.server.dbs):
                if d:
                    info += b'db%d:keys=%d,expires=%d,avg_ttl=0\r\n' % (i, len(d), sum(1 for v in d.values() if v[1]))
        return info

    def c_dbsize(self, c, a):
        db = self.db(c)
        return sum(1 for k in list(db) if live(db, k))

    def c_time(self, c, a):
        return [b'1700000000', b'123456']

    def c_lastsave(self, c, a):
        return 1700000000

    def c_save(self, c, a):
        return OK

    def c_bgsave(self, c, a):
        return Status('Background saving started')

    def c_bgrewriteaof(self, c, a):
        return Status('Background append only file rewriting started')

    def c_flushdb(self, c, a):
        for k in list(self.db(c)):
            self.remove(c, k)
        return OK

    def c_flushall(self, c, a):
        for d in self.server.dbs:
            d.clear()
        return OK

    def c_role(self, c, a):
        return [b'master', 0, []]

    def c_debug(self, c, a):
        db = self.db(c)
        return json.dumps({k.decode('latin1'): [v[0].hex() if isinstance(v[0], bytes) else repr(v[0]), v[1]] for k, v in db.items()}).encode()

    def c_config(self, c, a):
        sub = a[0].upper()
        if sub == b'GET':
            known = {b'maxmemory-policy': b'noeviction', b'maxmemory': b'0', b'timeout': b'0', b'databases': b'16'}
            out = []
            for k, v in known.items():
                if fnmatch.fnmatchcase(k.decode(), a[1].decode()):
                    out += [k, v]
            return out
        if sub in (b'SET', b'RESETSTAT', b'REWRITE'):
            return OK
        raise Err('ERR unknown subcommand')

    def c_command(self, c, a):
        if a and a[0].upper() == b'COUNT':
            return 240
        if a and a[0].upper() == b'GETKEYS':
            return a[2:3]
        if a and a[0].upper() == b'INFO':
            return [[x.lower(), -2, [Status('write')], 1, 1, 1] for x in a[1:]]
        return [[b'get', 2, [Status('readonly')], 1, 1, 1]]

    def c_slowlog(self, c, a):
        sub = a[0].upper()
        if sub == b'GET':
            return [[1, 1700000000, 15, [b'GET', b'k'], b'127.0.0.1:50000', b'']]
        if sub == b'LEN':
            return 1
        return OK

    def c_wait(self, c, a):
        return 0

    def c_waitaof(self, c, a):
        return [1, 0]

    def c_replicaof(self, c, a):
        return OK

    c_slaveof = c_replicaof

    def c_failover(self, c, a):
        raise Err('ERR FAILOVER requires connected replicas.')

    def c_publish(self, c, a):
        return 0

    def c_pubsub(self, c, a):
        sub = a[0].upper()
        if sub == b'CHANNELS':
            return []
        if sub == b'NUMSUB':
            return sum([[ch, 0] for ch in a[1:]], [])
        return 0

    def c_acl(self, c, a):
        sub = a[0].upper()
        if sub == b'WHOAMI':
            return b'default'
        if sub == b'USERS':
            return [b'default']
        if sub == b'CAT':
            return [b'keyspace', b'read', b'write']
        if sub == b'SETUSER' or sub == b'DELUSER':
            return OK if sub == b'SETUSER' else len(a) - 1
        if sub == b'GETUSER':
            return [b'flags', [b'on', b'nopass'], b'passwords', [], b'commands', b'+@all']
        if sub == b'LOG':
            return [] if len(a) == 1 or a[1].upper() != b'RESET' else OK
        if sub == b'GENPASS':
            return b'0' * 64
        raise Err('ERR unknown subcommand')

    # scripting
    def c_script(self, c, a):
        sub = a[0].upper()
        if sub == b'LOAD':
            sha = hashlib.sha1(a[1]).hexdigest().encode()
            scripts[sha] = a[1]
            return sha
        if sub == b'EXISTS':
            return [1 if s.lower() in scripts else 0 for s in a[1:]]
        if sub == b'FLUSH':
            scripts.clear(); return OK
        if sub == b'KILL':
            raise Err('NOTBUSY No scripts in execution right now.')
        raise Err('ERR unknown subcommand')

    def c_eval(self, c, a):
        n = to_int(a[1])
        return list(a[2:2 + n]) + list(a[2 + n:])

    c_eval_ro = c_eval

    def c_evalsha(self, c, a):
        if a[0].lower() not in scripts:
            raise Err('NOSCRIPT No matching script. Please use EVAL.')
        return self.c_eval(c, a)

    c_evalsha_ro = c_evalsha

    def c_function(self, c, a):
        sub = a[0].upper()
        if sub == b'LOAD':
            return b'mylib'
        if sub == b'LIST':
            return []
        return OK

    def c_fcall(self, c, a):
        return self.c_eval(c, a)

    c_fcall_ro = c_fcall

    # keys
    def c_del(self, c, a):
        return sum(1 for k in a if self.remove(c, k))

    c_unlink = c_del

    def c_exists(self, c, a):
        return sum(1 for k in a if live(self.db(c), k))

    def c_touch(self, c, a):
        return self.c_exists(c, a)

    def c_type(self, c, a):
        v = self.get(c, a[0])
        return Status('none' if v is None else kind(v))

    def c_keys(self, c, a):
        db = self.db(c)
        return [k for k in list(db) if live(db, k) and fnmatch.fnmatchcase(k.decode('latin1'), a[0].decode('latin1'))]

    def c_randomkey(self, c, a):
        db = self.db(c)
        ks = sorted(k for k in list(db) if live(db, k))
        return ks[0] if ks else None

    def ttl_ms(self, c, k):
        it = live(self.db(c), k)
        if not it:
            return -2
        if not it[1]:
            return -1
        return int(round((it[1] - time.time()) * 1000))

    def c_ttl(self, c, a):
        t = self.ttl_ms(c, a[0])
        return t if t < 0 else (t + 500) // 1000

    def c_pttl(self, c, a):
        return self.ttl_ms(c, a[0])

    def c_expiretime(self, c, a):
        it = live(self.db(c), a[0])
        return -2 if not it else -1 if not it[1] else int(it[1])

    def c_pexpiretime(self, c, a):
        it = live(self.db(c), a[0])
        return -2 if not it else -1 if not it[1] else int(it[1] * 1000)

    def set_expiry(self, c, k, at, flags):
        db = self.db(c)
        it = live(db, k)
        if not it:
            return 0
        f = [x.upper() for x in flags]
        cur = it[1]
        if b'NX' in f and cur or b'XX' in f and not cur:
            return 0
        if b'GT' in f and (not cur or at <= cur) or b'LT' in f and cur and at >= cur:
            return 0
        if at <= time.time():
            self.remove(c, k)
        else:
            db[k] = (it[0], at)
            touch(c.db_index, k)
        return 1

    def c_expire(self, c, a):
        return self.set_expiry(c, a[0], time.time() + to_int(a[1]), a[2:])

    def c_pexpire(self, c, a):
        return self.set_expiry(c, a[0], time.time() + to_int(a[1]) / 1000, a[2:])

    def c_expireat(self, c, a):
        return self.set_expiry(c, a[0], to_int(a[1]), a[2:])

    def c_pexpireat(self, c, a):
        return self.set_expiry(c, a[0], to_int(a[1]) / 1000, a[2:])

    def c_persist(self, c, a):
        db = self.db(c)
        it = live(db, a[0])
        if not it or not it[1]:
            return 0
        db[a[0]] = (it[0], 0)
        return 1

    def c_rename(self, c, a):
        db = self.db(c)
        it = live(db, a[0])
        if not it:
            raise Err('ERR no such key')
        del db[a[0]]
        db[a[1]] = it
        touch(c.db_index, a[0]); touch(c.db_index, a[1])
        return OK

    def c_renamenx(self, c, a):
        if not live(self.db(c), a[0]):
            raise Err('ERR no such key')
        if live(self.db(c), a[1]):
            return 0
        self.c_rename(c, a)
        return 1

    def c_copy(self, c, a):
        import copy
        src = live(self.db(c), a[0])
        f = [x.upper() for x in a[2:]]
        dst_db = self.server.dbs[to_int(a[f.index(b'DB') + 3])] if b'DB' in f else self.db(c)
        if not src or (live(dst_db, a[1]) and b'REPLACE' not in f):
            return 0
        dst_db[a[1]] = (copy.deepcopy(src[0]), src[1])
        return 1

    def c_move(self, c, a):
        src = live(self.db(c), a[0])
        dst = self.server.dbs[to_int(a[1])]
        if not src or live(dst, a[0]):
            return 0
        dst[a[0]] = src
        self.remove(c, a[0])
        return 1

    def c_dump(self, c, a):
        it = live(self.db(c), a[0])
        if not it:
            return None
        return b'\x00FAKEDUMP' + json.dumps([kind(it[0]), self.plain(it[0])]).encode()

    def plain(self, v):
        if isinstance(v, bytes):
            return v.decode('latin1')
        if isinstance(v, dict):
            return [[k.decode('latin1'), (x.decode('latin1') if isinstance(x, bytes) else x)] for k, x in v.items()]
        return [x.decode('latin1') for x in (sorted(v) if isinstance(v, set) else v)]

    def c_restore(self, c, a):
        k, ttl, data = a[0], to_int(a[1]), a[2]
        if not data.startswith(b'\x00FAKEDUMP'):
            raise Err('ERR DUMP payload version or checksum are wrong')
        if live(self.db(c), k) and b'REPLACE' not in [x.upper() for x in a[3:]]:
            raise Err('BUSYKEY Target key name already exists.')
        t, v = json.loads(data[9:])
        b = lambda s: s.encode('latin1')
        val = {'string': lambda: b(v), 'hash': lambda: {b(x): b(y) for x, y in v}, 'list': lambda: [b(x) for x in v],
               'set': lambda: {b(x) for x in v}, 'zset': lambda: ZSet({b(x): y for x, y in v})}[t]()
        self.put(c, k, val, time.time() + ttl / 1000 if ttl else 0)
        return OK

    def c_migrate(self, c, a):
        return Status('NOKEY')

    def c_object(self, c, a):
        sub = a[0].upper()
        v = self.get(c, a[1]) if len(a) > 1 else None
        if v is None:
            return None
        if sub == b'ENCODING':
            if isinstance(v, bytes):
                return b'int' if v.lstrip(b'-').isdigit() and len(v) < 20 else b'embstr' if len(v) <= 44 else b'raw'
            return {dict: b'listpack', list: b'listpack', set: b'listpack', ZSet: b'listpack'}.get(type(v), b'stream')
        if sub == b'REFCOUNT':
            return 1
        if sub == b'IDLETIME':
            return 0
        if sub == b'FREQ':
            raise Err('ERR An LFU maxmemory policy is not selected, access frequency not tracked.')
        raise Err('ERR unknown subcommand')

    def c_scan(self, c, a):
        db = self.db(c)
        return self.scan_reply(a, [k for k in list(db) if live(db, k)], c, typed=True)

    def scan_reply(self, a, items, c=None, typed=False, pairs=None):
        cursor = to_int(a[0])
        up = [x.upper() for x in a]
        pattern, count, typ, noval = '*', 10, None, b'NOVALUES' in up
        if b'MATCH' in up:
            pattern = a[up.index(b'MATCH') + 1].decode('latin1')
        if b'COUNT' in up:
            count = to_int(a[up.index(b'COUNT') + 1])
        if typed and b'TYPE' in up:
            typ = a[up.index(b'TYPE') + 1].decode()
        items = sorted(items)
        page = items[cursor:cursor + count]
        nxt = cursor + count if cursor + count < len(items) else 0
        out = []
        for k in page:
            if not fnmatch.fnmatchcase(k.decode('latin1'), pattern):
                continue
            if typ and kind(self.get(c, k)) != typ:
                continue
            out.append(k)
            if pairs is not None and not noval:
                out.append(pairs[k])
        return [str(nxt).encode(), out]

    def c_sort(self, c, a):
        k = a[0]
        v = self.get(c, k)
        items = [] if v is None else (list(v) if not isinstance(v, ZSet) else [m for m, _ in v.ordered()])
        if isinstance(v, (bytes, dict)):
            raise Err(WRONGTYPE)
        up = [x.upper() for x in a]
        alpha, desc = b'ALPHA' in up, b'DESC' in up
        if b'BY' not in up or b'*' in a[up.index(b'BY') + 1]:
            if alpha:
                items.sort(reverse=desc)
            else:
                try:
                    items.sort(key=lambda x: float(x), reverse=desc)
                except ValueError:
                    raise Err("ERR One or more scores can't be converted into double")
        if b'LIMIT' in up:
            i = up.index(b'LIMIT')
            off, cnt = to_int(a[i + 1]), to_int(a[i + 2])
            items = items[off:off + cnt if cnt >= 0 else None]
        gets = [a[i + 1] for i, x in enumerate(up) if x == b'GET']
        if gets:
            out = []
            for m in items:
                for g in gets:
                    if g == b'#':
                        out.append(m)
                    else:
                        gv = self.get(c, g.replace(b'*', m, 1))
                        out.append(gv if isinstance(gv, bytes) else None)
            items = out
        if b'STORE' in up:
            dst = a[up.index(b'STORE') + 1]
            self.remove(c, dst)
            if items:
                self.put(c, dst, list(items), 0)
            return len(items)
        return items

    c_sort_ro = c_sort

    # strings
    def string(self, c, k):
        return self.get(c, k, bytes)

    def c_get(self, c, a):
        return self.string(c, a[0])

    def c_set(self, c, a):
        k, v = a[0], a[1]
        rest = list(a[2:])
        up = [x.upper() for x in rest]
        old_item = live(self.db(c), k)
        old = old_item[0] if old_item else None
        if b'GET' in up and old is not None and not isinstance(old, bytes):
            raise Err(WRONGTYPE)
        exp = 0
        i = 0
        while i < len(up):
            o = up[i]
            if o in (b'EX', b'PX', b'EXAT', b'PXAT'):
                n = to_int(rest[i + 1])
                if n <= 0:
                    raise Err("ERR invalid expire time in 'set' command")
                exp = {b'EX': time.time() + n, b'PX': time.time() + n / 1000, b'EXAT': n, b'PXAT': n / 1000}[o]
                i += 2
            elif o in (b'NX', b'XX', b'GET', b'KEEPTTL'):
                i += 1
            else:
                raise Err(SYNTAX)
        if b'NX' in up and old_item or b'XX' in up and not old_item:
            return old if b'GET' in up else None
        if b'KEEPTTL' in up and old_item:
            exp = old_item[1]
        self.put(c, k, v, exp)
        return old if b'GET' in up else OK

    def c_setex(self, c, a):
        n = to_int(a[1])
        if n <= 0:
            raise Err("ERR invalid expire time in 'setex' command")
        self.put(c, a[0], a[2], time.time() + n)
        return OK

    def c_psetex(self, c, a):
        n = to_int(a[1])
        if n <= 0:
            raise Err("ERR invalid expire time in 'psetex' command")
        self.put(c, a[0], a[2], time.time() + n / 1000)
        return OK

    def c_setnx(self, c, a):
        if live(self.db(c), a[0]):
            return 0
        self.put(c, a[0], a[1], 0)
        return 1

    def c_getset(self, c, a):
        old = self.string(c, a[0])
        self.put(c, a[0], a[1], 0)
        return old

    def c_getdel(self, c, a):
        old = self.string(c, a[0])
        if old is not None:
            self.remove(c, a[0])
        return old

    def c_getex(self, c, a):
        v = self.string(c, a[0])
        if v is None:
            return None
        up = [x.upper() for x in a[1:]]
        db = self.db(c)
        if up:
            o = up[0]
            if o == b'PERSIST':
                db[a[0]] = (v, 0)
            else:
                n = to_int(a[2])
                db[a[0]] = (v, {b'EX': time.time() + n, b'PX': time.time() + n / 1000, b'EXAT': n, b'PXAT': n / 1000}[o])
        return v

    def c_mget(self, c, a):
        out = []
        for k in a:
            it = live(self.db(c), k)
            out.append(it[0] if it and isinstance(it[0], bytes) else None)
        return out

    def c_mset(self, c, a):
        if len(a) % 2 or not a:
            raise Err("ERR wrong number of arguments for 'mset' command")
        for i in range(0, len(a), 2):
            self.put(c, a[i], a[i + 1], 0)
        return OK

    def c_msetnx(self, c, a):
        if any(live(self.db(c), a[i]) for i in range(0, len(a), 2)):
            return 0
        self.c_mset(c, a)
        return 1

    def c_append(self, c, a):
        v = (self.string(c, a[0]) or b'') + a[1]
        self.put(c, a[0], v)
        return len(v)

    def c_strlen(self, c, a):
        return len(self.string(c, a[0]) or b'')

    def incr(self, c, k, by):
        v = self.string(c, k)
        n = to_int(v) if v is not None else 0
        n += by
        self.put(c, k, b'%d' % n)
        return n

    def c_incr(self, c, a):
        return self.incr(c, a[0], 1)

    def c_decr(self, c, a):
        return self.incr(c, a[0], -1)

    def c_incrby(self, c, a):
        return self.incr(c, a[0], to_int(a[1]))

    def c_decrby(self, c, a):
        return self.incr(c, a[0], -to_int(a[1]))

    def c_incrbyfloat(self, c, a):
        v = self.string(c, a[0])
        n = to_float(v) if v is not None else 0.0
        n += to_float(a[1])
        out = fmt_float(n)
        self.put(c, a[0], out)
        return out

    def c_getrange(self, c, a):
        v = self.string(c, a[0]) or b''
        s, e = norm_range(to_int(a[1]), to_int(a[2]), len(v))
        return v[s:e + 1] if s <= e else b''

    def c_setrange(self, c, a):
        v = bytearray(self.string(c, a[0]) or b'')
        off = to_int(a[1])
        if len(v) < off:
            v += b'\0' * (off - len(v))
        v[off:off + len(a[2])] = a[2]
        self.put(c, a[0], bytes(v))
        return len(v)

    def c_getbit(self, c, a):
        v = self.string(c, a[0]) or b''
        off = to_int(a[1])
        byte = off // 8
        return (v[byte] >> (7 - off % 8)) & 1 if byte < len(v) else 0

    def c_setbit(self, c, a):
        v = bytearray(self.string(c, a[0]) or b'')
        off, bit = to_int(a[1]), to_int(a[2])
        byte = off // 8
        if len(v) <= byte:
            v += b'\0' * (byte + 1 - len(v))
        old = (v[byte] >> (7 - off % 8)) & 1
        if bit:
            v[byte] |= 1 << (7 - off % 8)
        else:
            v[byte] &= ~(1 << (7 - off % 8)) & 0xff
        self.put(c, a[0], bytes(v))
        return old

    def c_bitcount(self, c, a):
        v = self.string(c, a[0]) or b''
        if len(a) >= 3:
            s, e = norm_range(to_int(a[1]), to_int(a[2]), len(v))
            v = v[s:e + 1] if s <= e else b''
        return sum(bin(x).count('1') for x in v)

    def c_bitpos(self, c, a):
        v = self.string(c, a[0]) or b''
        bit = to_int(a[1])
        start = to_int(a[2]) if len(a) > 2 else 0
        end_given = len(a) > 3
        s, e = norm_range(start, to_int(a[3]) if end_given else -1, len(v))
        for i in range(s, e + 1):
            for j in range(8):
                if (v[i] >> (7 - j)) & 1 == bit:
                    return i * 8 + j
        if bit == 0 and not end_given:
            return (e + 1) * 8 if v else 0
        return -1

    def c_bitop(self, c, a):
        op = a[0].upper()
        srcs = [self.string(c, k) or b'' for k in a[2:]]
        n = max((len(s) for s in srcs), default=0)
        srcs = [s + b'\0' * (n - len(s)) for s in srcs]
        if op == b'NOT':
            out = bytes(~x & 0xff for x in srcs[0])
        else:
            import functools, operator
            f = {b'AND': operator.and_, b'OR': operator.or_, b'XOR': operator.xor}[op]
            out = bytes(functools.reduce(f, col) for col in zip(*srcs)) if srcs else b''
        self.remove(c, a[1])
        if out:
            self.put(c, a[1], out, 0)
        return len(out)

    def c_lcs(self, c, a):
        x, y = self.string(c, a[0]) or b'', self.string(c, a[1]) or b''
        # the longest common subsequence by dynamic programming
        m = [[0] * (len(y) + 1) for _ in range(len(x) + 1)]
        for i in range(len(x) - 1, -1, -1):
            for j in range(len(y) - 1, -1, -1):
                m[i][j] = m[i + 1][j + 1] + 1 if x[i] == y[j] else max(m[i + 1][j], m[i][j + 1])
        out, i, j = bytearray(), 0, 0
        while i < len(x) and j < len(y):
            if x[i] == y[j]:
                out.append(x[i]); i += 1; j += 1
            elif m[i + 1][j] >= m[i][j + 1]:
                i += 1
            else:
                j += 1
        up = [o.upper() for o in a[2:]]
        if b'LEN' in up:
            return len(out)
        if b'IDX' in up:
            return [b'matches', [], b'len', len(out)]
        return bytes(out)

    # hashes
    def hash(self, c, k):
        return self.get(c, k, dict)

    def c_hset(self, c, a):
        if len(a) < 3 or len(a) % 2 == 0:
            raise Err("ERR wrong number of arguments for 'hset' command")
        h = self.container(c, a[0], dict)
        n = 0
        for i in range(1, len(a), 2):
            n += a[i] not in h
            h[a[i]] = a[i + 1]
        return n

    def c_hmset(self, c, a):
        self.c_hset(c, a)
        return OK

    def c_hsetnx(self, c, a):
        h = self.container(c, a[0], dict)
        if a[1] in h:
            return 0
        h[a[1]] = a[2]
        return 1

    def c_hget(self, c, a):
        return (self.hash(c, a[0]) or {}).get(a[1])

    def c_hmget(self, c, a):
        h = self.hash(c, a[0]) or {}
        return [h.get(f) for f in a[1:]]

    def c_hgetall(self, c, a):
        return sum(([k, v] for k, v in (self.hash(c, a[0]) or {}).items()), [])

    def c_hdel(self, c, a):
        h = self.hash(c, a[0]) or {}
        n = sum(1 for f in a[1:] if h.pop(f, None) is not None)
        self.cleanup(c, a[0])
        return n

    def c_hexists(self, c, a):
        return int(a[1] in (self.hash(c, a[0]) or {}))

    def c_hlen(self, c, a):
        return len(self.hash(c, a[0]) or {})

    def c_hkeys(self, c, a):
        return list((self.hash(c, a[0]) or {}).keys())

    def c_hvals(self, c, a):
        return list((self.hash(c, a[0]) or {}).values())

    def c_hstrlen(self, c, a):
        return len((self.hash(c, a[0]) or {}).get(a[1], b''))

    def c_hincrby(self, c, a):
        h = self.container(c, a[0], dict)
        try:
            n = to_int(h.get(a[1], b'0'))
        except Err:
            raise Err('ERR hash value is not an integer')
        n += to_int(a[2])
        h[a[1]] = b'%d' % n
        return n

    def c_hincrbyfloat(self, c, a):
        h = self.container(c, a[0], dict)
        n = to_float(h.get(a[1], b'0')) + to_float(a[2])
        h[a[1]] = fmt_float(n)
        return h[a[1]]

    def c_hrandfield(self, c, a):
        h = self.hash(c, a[0]) or {}
        ks = sorted(h)
        if len(a) == 1:
            return ks[0] if ks else None
        n = to_int(a[1])
        pick = ks[:n] if n >= 0 else (ks * -n)[:-n] if ks else []
        if len(a) > 2:
            return sum(([k, h[k]] for k in pick), [])
        return pick

    def c_hscan(self, c, a):
        h = self.hash(c, a[0]) or {}
        return self.scan_reply(a[1:], list(h), pairs=h)

    # lists
    def lst(self, c, k):
        return self.get(c, k, list)

    def push(self, c, a, left, exists):
        if exists and self.lst(c, a[0]) is None:
            return 0
        l = self.container(c, a[0], list)
        for v in a[1:]:
            if left:
                l.insert(0, v)
            else:
                l.append(v)
        return len(l)

    def c_lpush(self, c, a):
        return self.push(c, a, True, False)

    def c_rpush(self, c, a):
        return self.push(c, a, False, False)

    def c_lpushx(self, c, a):
        return self.push(c, a, True, True)

    def c_rpushx(self, c, a):
        return self.push(c, a, False, True)

    def pop(self, c, a, left):
        l = self.lst(c, a[0])
        if len(a) > 1:
            n = to_int(a[1])
            if l is None:
                return NIL_ARRAY
            out = []
            for _ in range(min(n, len(l))):
                out.append(l.pop(0) if left else l.pop())
            self.cleanup(c, a[0])
            return out
        if not l:
            return None
        v = l.pop(0) if left else l.pop()
        self.cleanup(c, a[0])
        return v

    def c_lpop(self, c, a):
        return self.pop(c, a, True)

    def c_rpop(self, c, a):
        return self.pop(c, a, False)

    def c_llen(self, c, a):
        return len(self.lst(c, a[0]) or [])

    def c_lindex(self, c, a):
        l = self.lst(c, a[0]) or []
        i = to_int(a[1])
        return l[i] if -len(l) <= i < len(l) else None

    def c_lrange(self, c, a):
        l = self.lst(c, a[0]) or []
        s, e = norm_range(to_int(a[1]), to_int(a[2]), len(l))
        return l[s:e + 1]

    def c_lrem(self, c, a):
        l = self.lst(c, a[0])
        if l is None:
            return 0
        n, v = to_int(a[1]), a[2]
        idx = [i for i, x in enumerate(l) if x == v]
        if n < 0:
            idx = idx[::-1][:-n]
        elif n > 0:
            idx = idx[:n]
        for i in sorted(idx, reverse=True):
            del l[i]
        self.cleanup(c, a[0])
        return len(idx)

    def c_lset(self, c, a):
        l = self.lst(c, a[0])
        if l is None:
            raise Err('ERR no such key')
        i = to_int(a[1])
        if not -len(l) <= i < len(l):
            raise Err('ERR index out of range')
        l[i] = a[2]
        return OK

    def c_ltrim(self, c, a):
        l = self.lst(c, a[0])
        if l is not None:
            s, e = norm_range(to_int(a[1]), to_int(a[2]), len(l))
            l[:] = l[s:e + 1]
            self.cleanup(c, a[0])
        return OK

    def c_linsert(self, c, a):
        l = self.lst(c, a[0])
        if l is None:
            return 0
        where = a[1].upper()
        if where not in (b'BEFORE', b'AFTER'):
            raise Err(SYNTAX)
        if a[2] not in l:
            return -1
        i = l.index(a[2])
        l.insert(i if where == b'BEFORE' else i + 1, a[3])
        return len(l)

    def c_lpos(self, c, a):
        l = self.lst(c, a[0]) or []
        up = [x.upper() for x in a]
        rank = to_int(a[up.index(b'RANK') + 1]) if b'RANK' in up else 1
        count = to_int(a[up.index(b'COUNT') + 1]) if b'COUNT' in up else None
        maxlen = to_int(a[up.index(b'MAXLEN') + 1]) if b'MAXLEN' in up else 0
        idx = list(range(len(l)))
        if rank < 0:
            idx = idx[::-1]
        if maxlen:
            idx = idx[:maxlen]
        hits = [i for i in idx if l[i] == a[1]][abs(rank) - 1:]
        if count is None:
            return hits[0] if hits else None
        return hits[:count] if count else hits

    def move(self, c, src, dst, wherefrom, whereto):
        l = self.lst(c, src)
        if self.get(c, dst) is not None:
            self.lst(c, dst)
        if not l:
            return None
        v = l.pop(0) if wherefrom == b'LEFT' else l.pop()
        self.cleanup(c, src)
        d = self.container(c, dst, list)
        if whereto == b'LEFT':
            d.insert(0, v)
        else:
            d.append(v)
        return v

    def c_lmove(self, c, a):
        return self.move(c, a[0], a[1], a[2].upper(), a[3].upper())

    def c_blmove(self, c, a):
        return self.move(c, a[0], a[1], a[2].upper(), a[3].upper())

    def c_rpoplpush(self, c, a):
        return self.move(c, a[0], a[1], b'RIGHT', b'LEFT')

    c_brpoplpush = c_rpoplpush

    def bpop(self, c, keys, left):
        for k in keys:
            l = self.lst(c, k)
            if l:
                v = l.pop(0) if left else l.pop()
                self.cleanup(c, k)
                return [k, v]
        return NIL_ARRAY

    def c_blpop(self, c, a):
        return self.bpop(c, a[:-1], True)

    def c_brpop(self, c, a):
        return self.bpop(c, a[:-1], False)

    def mpop(self, c, a, typ):
        n = to_int(a[0])
        keys, rest = a[1:1 + n], [x.upper() for x in a[1 + n:]]
        where = rest[0]
        count = to_int(a[1 + n + rest.index(b'COUNT') + 1]) if b'COUNT' in rest else 1
        for k in keys:
            v = self.get(c, k, typ)
            if v:
                if typ is list:
                    out = [v.pop(0) if where == b'LEFT' else v.pop() for _ in range(min(count, len(v)))]
                else:
                    items = v.ordered()
                    if where == b'MAX':
                        items = items[::-1]
                    out = []
                    for m, s in items[:count]:
                        del v[m]
                        out.append([m, fmt_float(s)])
                self.cleanup(c, k)
                return [k, out]
        return NIL_ARRAY

    def c_lmpop(self, c, a):
        return self.mpop(c, a, list)

    def c_blmpop(self, c, a):
        return self.mpop(c, a[1:], list)

    # sets
    def sset(self, c, k):
        return self.get(c, k, set)

    def c_sadd(self, c, a):
        s = self.container(c, a[0], set)
        n = len(s)
        s.update(a[1:])
        return len(s) - n

    def c_srem(self, c, a):
        s = self.sset(c, a[0]) or set()
        n = sum(1 for m in a[1:] if m in s)
        s.difference_update(a[1:])
        self.cleanup(c, a[0])
        return n

    def c_smembers(self, c, a):
        return sorted(self.sset(c, a[0]) or [])

    def c_sismember(self, c, a):
        return int(a[1] in (self.sset(c, a[0]) or set()))

    def c_smismember(self, c, a):
        s = self.sset(c, a[0]) or set()
        return [int(m in s) for m in a[1:]]

    def c_scard(self, c, a):
        return len(self.sset(c, a[0]) or [])

    def c_spop(self, c, a):
        s = self.sset(c, a[0])
        if len(a) > 1:
            if s is None:
                return []
            out = sorted(s)[:to_int(a[1])]
            s.difference_update(out)
            self.cleanup(c, a[0])
            return out
        if not s:
            return None
        m = sorted(s)[0]
        s.discard(m)
        self.cleanup(c, a[0])
        return m

    def c_srandmember(self, c, a):
        s = sorted(self.sset(c, a[0]) or [])
        if len(a) == 1:
            return s[0] if s else None
        n = to_int(a[1])
        return s[:n] if n >= 0 else (s * -n)[:-n] if s else []

    def c_smove(self, c, a):
        s = self.sset(c, a[0])
        self.sset(c, a[1])
        if not s or a[2] not in s:
            return 0
        s.discard(a[2])
        self.cleanup(c, a[0])
        self.container(c, a[1], set).add(a[2])
        return 1

    def setop(self, c, keys, op):
        sets = [self.sset(c, k) or set() for k in keys]
        r = set(sets[0])
        for s in sets[1:]:
            r = getattr(r, op)(s)
        return r

    def store(self, c, dst, r, typ=set):
        self.remove(c, dst)
        if r:
            self.put(c, dst, typ(r), 0)
        return len(r)

    def c_sinter(self, c, a):
        return sorted(self.setop(c, a, 'intersection'))

    def c_sunion(self, c, a):
        return sorted(self.setop(c, a, 'union'))

    def c_sdiff(self, c, a):
        return sorted(self.setop(c, a, 'difference'))

    def c_sinterstore(self, c, a):
        return self.store(c, a[0], self.setop(c, a[1:], 'intersection'))

    def c_sunionstore(self, c, a):
        return self.store(c, a[0], self.setop(c, a[1:], 'union'))

    def c_sdiffstore(self, c, a):
        return self.store(c, a[0], self.setop(c, a[1:], 'difference'))

    def c_sintercard(self, c, a):
        n = to_int(a[0])
        r = len(self.setop(c, a[1:1 + n], 'intersection'))
        up = [x.upper() for x in a[1 + n:]]
        if b'LIMIT' in up:
            lim = to_int(a[1 + n + up.index(b'LIMIT') + 1])
            if lim:
                r = min(r, lim)
        return r

    def c_sscan(self, c, a):
        return self.scan_reply(a[1:], list(self.sset(c, a[0]) or []))

    # HyperLogLog (exact)
    def c_pfadd(self, c, a):
        v = self.string(c, a[0])
        s = set(json.loads(v[4:])) if v else set()
        n = len(s)
        s.update(x.decode('latin1') for x in a[1:])
        self.put(c, a[0], b'HYLL' + json.dumps(sorted(s)).encode())
        return int(len(s) != n or v is None)

    def c_pfcount(self, c, a):
        s = set()
        for k in a:
            v = self.string(c, k)
            if v:
                s.update(json.loads(v[4:]))
        return len(s)

    def c_pfmerge(self, c, a):
        s = set()
        for k in a:
            v = self.string(c, k)
            if v:
                s.update(json.loads(v[4:]))
        self.put(c, a[0], b'HYLL' + json.dumps(sorted(s)).encode())
        return OK

    # sorted sets
    def zset(self, c, k):
        return self.get(c, k, ZSet)

    def c_zadd(self, c, a):
        i = 1
        flags = set()
        while a[i].upper() in (b'NX', b'XX', b'GT', b'LT', b'CH', b'INCR'):
            flags.add(a[i].upper()); i += 1
        pairs = a[i:]
        if not pairs or len(pairs) % 2:
            raise Err(SYNTAX)
        if b'INCR' in flags and len(pairs) != 2:
            raise Err('ERR INCR option supports a single increment-element pair')
        z = self.container(c, a[0], ZSet)
        added = changed = 0
        result = None
        for j in range(0, len(pairs), 2):
            s, m = to_float(pairs[j]), pairs[j + 1]
            exists = m in z
            if b'NX' in flags and exists or b'XX' in flags and not exists:
                continue
            new = z[m] + s if b'INCR' in flags and exists else s
            if exists and (b'GT' in flags and new <= z[m] or b'LT' in flags and new >= z[m]):
                continue
            if not exists:
                added += 1
            elif z[m] != new:
                changed += 1
            z[m] = new
            result = new
        self.cleanup(c, a[0])
        if b'INCR' in flags:
            return None if result is None else fmt_float(result)
        return added + changed if b'CH' in flags else added

    def c_zcard(self, c, a):
        return len(self.zset(c, a[0]) or {})

    def c_zscore(self, c, a):
        z = self.zset(c, a[0]) or {}
        return fmt_float(z[a[1]]) if a[1] in z else None

    def c_zmscore(self, c, a):
        z = self.zset(c, a[0]) or {}
        return [fmt_float(z[m]) if m in z else None for m in a[1:]]

    def c_zincrby(self, c, a):
        z = self.container(c, a[0], ZSet)
        z[a[2]] = z.get(a[2], 0.0) + to_float(a[1])
        return fmt_float(z[a[2]])

    def in_score(self, s, lo, hi):
        (mn, mnx), (mx, mxx) = lo, hi
        return (s > mn if mnx else s >= mn) and (s < mx if mxx else s <= mx)

    def in_lex(self, m, lo, hi):
        (mn, a), (mx, b) = lo, hi
        ok1 = True if a == -1 else False if a == 1 and mn is None else (m > mn if a else m >= mn)
        ok2 = True if b == 1 and mx is None else False if b == -1 and mx is None else (m < mx if b else m <= mx)
        return ok1 and ok2

    def c_zcount(self, c, a):
        lo, hi = score_bound(a[1]), score_bound(a[2])
        return sum(1 for s in (self.zset(c, a[0]) or {}).values() if self.in_score(s, lo, hi))

    def c_zlexcount(self, c, a):
        lo, hi = lex_bound(a[1]), lex_bound(a[2])
        return sum(1 for m in (self.zset(c, a[0]) or {}) if self.in_lex(m, lo, hi))

    def rank(self, c, a, rev):
        z = self.zset(c, a[0]) or ZSet()
        items = z.ordered()
        if rev:
            items = items[::-1]
        for i, (m, s) in enumerate(items):
            if m == a[1]:
                return [i, fmt_float(s)] if len(a) > 2 else i
        return NIL_ARRAY if len(a) > 2 else None

    def c_zrank(self, c, a):
        return self.rank(c, a, False)

    def c_zrevrank(self, c, a):
        return self.rank(c, a, True)

    def c_zrem(self, c, a):
        z = self.zset(c, a[0]) or {}
        n = sum(1 for m in a[1:] if z.pop(m, None) is not None)
        self.cleanup(c, a[0])
        return n

    def zrange_items(self, z, a, by, rev):
        """the (member, score) of ZRANGE key start stop [BYSCORE|BYLEX] [REV] [LIMIT off cnt]"""
        items = (z or ZSet()).ordered()
        up = [x.upper() for x in a]
        lim = None
        if b'LIMIT' in up:
            i = up.index(b'LIMIT')
            lim = (to_int(a[i + 1]), to_int(a[i + 2]))
        if by == 'rank':
            if rev:
                items = items[::-1]
            s, e = norm_range(to_int(a[0]), to_int(a[1]), len(items))
            items = items[s:e + 1] if s <= e else []
        else:
            lo, hi = (a[0], a[1]) if not rev else (a[1], a[0])
            if by == 'score':
                lo, hi = score_bound(lo), score_bound(hi)
                items = [x for x in items if self.in_score(x[1], lo, hi)]
            else:
                lo, hi = lex_bound(lo), lex_bound(hi)
                items = [x for x in items if self.in_lex(x[0], lo, hi)]
            if rev:
                items = items[::-1]
            if lim:
                items = items[lim[0]:lim[0] + lim[1] if lim[1] >= 0 else None]
        return items

    def zout(self, items, withscores):
        if withscores:
            return sum(([m, fmt_float(s)] for m, s in items), [])
        return [m for m, _ in items]

    def c_zrange(self, c, a):
        up = [x.upper() for x in a[3:]]
        by = 'score' if b'BYSCORE' in up else 'lex' if b'BYLEX' in up else 'rank'
        items = self.zrange_items(self.zset(c, a[0]), a[1:], by, b'REV' in up)
        return self.zout(items, b'WITHSCORES' in up)

    def c_zrangestore(self, c, a):
        up = [x.upper() for x in a[4:]]
        by = 'score' if b'BYSCORE' in up else 'lex' if b'BYLEX' in up else 'rank'
        items = self.zrange_items(self.zset(c, a[1]), a[2:], by, b'REV' in up)
        return self.store(c, a[0], dict(items), ZSet)

    def c_zrevrange(self, c, a):
        items = self.zrange_items(self.zset(c, a[0]), a[1:], 'rank', True)
        return self.zout(items, b'WITHSCORES' in [x.upper() for x in a[3:]])

    def c_zrangebyscore(self, c, a):
        items = self.zrange_items(self.zset(c, a[0]), a[1:], 'score', False)
        return self.zout(items, b'WITHSCORES' in [x.upper() for x in a[3:]])

    def c_zrevrangebyscore(self, c, a):
        items = self.zrange_items(self.zset(c, a[0]), [a[2], a[1]] + list(a[3:]), 'score', True)
        return self.zout(items, b'WITHSCORES' in [x.upper() for x in a[3:]])

    def c_zrangebylex(self, c, a):
        return self.zout(self.zrange_items(self.zset(c, a[0]), a[1:], 'lex', False), False)

    def c_zrevrangebylex(self, c, a):
        return self.zout(self.zrange_items(self.zset(c, a[0]), [a[2], a[1]] + list(a[3:]), 'lex', True), False)

    def zremove(self, c, k, items):
        z = self.zset(c, k) or {}
        for m, _ in items:
            del z[m]
        self.cleanup(c, k)
        return len(items)

    def c_zremrangebyrank(self, c, a):
        return self.zremove(c, a[0], self.zrange_items(self.zset(c, a[0]), a[1:3], 'rank', False))

    def c_zremrangebyscore(self, c, a):
        return self.zremove(c, a[0], self.zrange_items(self.zset(c, a[0]), a[1:3], 'score', False))

    def c_zremrangebylex(self, c, a):
        return self.zremove(c, a[0], self.zrange_items(self.zset(c, a[0]), a[1:3], 'lex', False))

    def zpop(self, c, k, count, mx):
        z = self.zset(c, k)
        if not z:
            return []
        items = z.ordered()
        if mx:
            items = items[::-1]
        items = items[:count]
        self.zremove(c, k, items)
        return items

    def c_zpopmin(self, c, a):
        return self.zout(self.zpop(c, a[0], to_int(a[1]) if len(a) > 1 else 1, False), True)

    def c_zpopmax(self, c, a):
        return self.zout(self.zpop(c, a[0], to_int(a[1]) if len(a) > 1 else 1, True), True)

    def bzpop(self, c, a, mx):
        for k in a[:-1]:
            items = self.zpop(c, k, 1, mx)
            if items:
                return [k, items[0][0], fmt_float(items[0][1])]
        return NIL_ARRAY

    def c_bzpopmin(self, c, a):
        return self.bzpop(c, a, False)

    def c_bzpopmax(self, c, a):
        return self.bzpop(c, a, True)

    def c_zmpop(self, c, a):
        return self.mpop(c, a, ZSet)

    def c_bzmpop(self, c, a):
        return self.mpop(c, a[1:], ZSet)

    def c_zrandmember(self, c, a):
        z = self.zset(c, a[0]) or ZSet()
        items = z.ordered()
        if len(a) == 1:
            return items[0][0] if items else None
        n = to_int(a[1])
        pick = items[:n] if n >= 0 else (items * -n)[:-n] if items else []
        return self.zout(pick, len(a) > 2)

    def zcombine(self, c, a, op):
        n = to_int(a[0])
        keys = a[1:1 + n]
        rest = a[1 + n:]
        up = [x.upper() for x in rest]
        weights = [1.0] * n
        if b'WEIGHTS' in up:
            i = up.index(b'WEIGHTS')
            weights = [to_float(w) for w in rest[i + 1:i + 1 + n]]
        agg = rest[up.index(b'AGGREGATE') + 1].upper() if b'AGGREGATE' in up else b'SUM'
        zs = []
        for k in keys:
            v = self.get(c, k)
            if v is None:
                zs.append({})
            elif isinstance(v, set):
                zs.append({m: 1.0 for m in v})
            elif isinstance(v, ZSet):
                zs.append(dict(v))
            else:
                raise Err(WRONGTYPE)
        f = {b'SUM': lambda x, y: x + y, b'MIN': min, b'MAX': max}[agg]
        if op == 'diff':
            r = {m: s for m, s in zs[0].items() if not any(m in z for z in zs[1:])}
        else:
            members = set(zs[0]) if op == 'inter' else set().union(*zs)
            if op == 'inter':
                for z in zs[1:]:
                    members &= set(z)
            r = {}
            for m in members:
                val = None
                for z, w in zip(zs, weights):
                    if m in z:
                        x = z[m] * w
                        val = x if val is None else f(val, x)
                r[m] = val
        return ZSet(r), b'WITHSCORES' in up, rest, up

    def c_zunion(self, c, a):
        z, ws, _, _ = self.zcombine(c, a, 'union')
        return self.zout(z.ordered(), ws)

    def c_zinter(self, c, a):
        z, ws, _, _ = self.zcombine(c, a, 'inter')
        return self.zout(z.ordered(), ws)

    def c_zdiff(self, c, a):
        z, ws, _, _ = self.zcombine(c, a, 'diff')
        return self.zout(z.ordered(), ws)

    def c_zunionstore(self, c, a):
        return self.store(c, a[0], self.zcombine(c, a[1:], 'union')[0], ZSet)

    def c_zinterstore(self, c, a):
        return self.store(c, a[0], self.zcombine(c, a[1:], 'inter')[0], ZSet)

    def c_zdiffstore(self, c, a):
        return self.store(c, a[0], self.zcombine(c, a[1:], 'diff')[0], ZSet)

    def c_zintercard(self, c, a):
        z, _, rest, up = self.zcombine(c, a, 'inter')
        r = len(z)
        if b'LIMIT' in up:
            lim = to_int(rest[up.index(b'LIMIT') + 1])
            if lim:
                r = min(r, lim)
        return r

    def c_zscan(self, c, a):
        z = self.zset(c, a[0]) or ZSet()
        return self.scan_reply(a[1:], list(z), pairs={m: fmt_float(s) for m, s in z.items()})

    # geo (stored in a sorted set; positions as given, distances by the haversine formula)
    def c_geoadd(self, c, a):
        i = 1
        while a[i].upper() in (b'NX', b'XX', b'CH'):
            i += 1
        z = self.container(c, a[0], ZSet)
        n = 0
        for j in range(i, len(a), 3):
            lon, lat, m = to_float(a[j]), to_float(a[j + 1]), a[j + 2]
            n += m not in z
            z[m] = float(int(lon * 1e6)) * 1e3 + (lat + 90)
            self.geo.setdefault((c.db_index, a[0]), {})[m] = (lon, lat)
        return n

    geo = {}

    def pos(self, c, k, m):
        return self.geo.get((c.db_index, k), {}).get(m) if m in (self.zset(c, k) or {}) else None

    def dist(self, p, q):
        lon1, lat1, lon2, lat2 = map(math.radians, (p[0], p[1], q[0], q[1]))
        u = math.sin((lat2 - lat1) / 2)
        v = math.sin((lon2 - lon1) / 2)
        return 2 * 6372797.560856 * math.asin(math.sqrt(u * u + math.cos(lat1) * math.cos(lat2) * v * v))

    def c_geodist(self, c, a):
        p, q = self.pos(c, a[0], a[1]), self.pos(c, a[0], a[2])
        if not p or not q:
            return None
        unit = {b'm': 1, b'km': 1000, b'mi': 1609.34, b'ft': 0.3048}[a[3].lower() if len(a) > 3 else b'm']
        return b'%.4f' % (self.dist(p, q) / unit)

    def c_geopos(self, c, a):
        out = []
        for m in a[1:]:
            p = self.pos(c, a[0], m)
            out.append(NIL_ARRAY if not p else [repr(p[0]).encode(), repr(p[1]).encode()])
        return out

    def c_geohash(self, c, a):
        return [b'sqc8b49rny0' if self.pos(c, a[0], m) else None for m in a[1:]]


def kill(which):
    """closes the client connections `which` selects (with the lock held)"""
    import socket
    for sock, c in list(open_conns.values()):
        if which(c):
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            open_conns.pop(c.id, None)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, addr, dbs=None):
        super().__init__(addr, Handler)
        self.dbs = dbs if dbs is not None else [dict() for _ in range(16)]
        if '--tls' in opts:
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.load_cert_chain(*opts['--tls'])
            self.socket = ctx.wrap_socket(self.socket, server_side=True, do_handshake_on_connect=False)

    def get_request(self):
        sock, addr = super().get_request()
        if '--tls' in opts:
            try:
                sock.do_handshake()
            except (ssl.SSLError, OSError):
                pass
        return sock, addr


servers = [Server(('127.0.0.1', p)) for p in ports]
for srv in servers[1:]:
    threading.Thread(target=srv.serve_forever, daemon=True).start()
print('ready', flush=True)
servers[0].serve_forever()
