#!/usr/bin/env python3
"""A fake Redis server (RESP2) for the interop tests of the Rust Redis client: no Redis is installed.
Usage: redis.py PORT[,PORT…] [--password PW] [--log FILE] [--tls CERT KEY] [--sentinel NAME HOST:PORT]
[--cluster]. Databases 0-15; keys expire; the commands Symfony's RedisAdapter, phpredis and Predis send
(AUTH, SELECT, GET, MGET, SET [EX|PX], SETEX, EXISTS, DEL, UNLINK, SCAN, KEYS, FLUSHDB, FLUSHALL, INFO,
PING, ECHO, CLIENT, HELLO, TTL, ROLE, QUIT). "DEBUG DUMP" returns the items of the current database as JSON.
--tls: the connections are TLS with the certificate CERT and its key KEY.
--sentinel: a Sentinel that names HOST:PORT the master NAME (SENTINEL get-master-addr-by-name, an empty
list for SENTINEL slaves/replicas/sentinels), and no data commands.
--cluster: a Redis Cluster of one master per port, the 16384 slots split between them in order: CLUSTER
SLOTS, MOVED for a key of another node's slot, CROSSSLOT, ASKING; "CLUSTER SETSLOT <slot> NODE <port>"
moves a slot (the keys stay), "CLUSTER SETSLOT <slot> MIGRATING <port>" makes the owner answer ASK for a
key of the slot it doesn't have."""
import fnmatch, json, socketserver, ssl, sys, threading, time

args = sys.argv[1:]
opts = {}
for name, n in (('--password', 1), ('--log', 1), ('--tls', 2), ('--sentinel', 2), ('--cluster', 0)):
    if name in args:
        i = args.index(name); opts[name] = args[i + 1:i + 1 + n]; del args[i:i + 1 + n]
        if n == 1:
            opts[name] = opts[name][0]
ports = [int(p) for p in args[0].split(',')]
lock = threading.Lock()
cluster = '--cluster' in opts
# the slot owners (ports) and the slots being migrated: slot -> target port
owner = [ports[min(len(ports) - 1, s * len(ports) // 16384)] for s in range(16384)]
migrating = {}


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


def log(entry):
    if '--log' in opts:
        with lock, open(opts['--log'], 'a') as f:
            f.write(json.dumps(entry) + '\n')


def bulk(v):
    return b'$-1\r\n' if v is None else b'$%d\r\n%s\r\n' % (len(v), v)


def arr(items):
    return b'*%d\r\n' % len(items) + b''.join(items)


def live(db, k):
    item = db.get(k)
    if item and item[1] and item[1] <= time.time():
        del db[k]
        return None
    return item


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
        db_index, authed, asking = 0, '--password' not in opts, False
        port = self.server.server_address[1]
        dbs = self.server.dbs
        try:
            while True:
                cmd = self.read_command()
                name = cmd[0].upper().decode()
                log({'port': port, 'db': db_index, 'cmd': [c.decode('latin1') for c in cmd[:3]]})
                db = dbs[db_index]
                keys = {'GET': cmd[1:2], 'MGET': cmd[1:], 'SET': cmd[1:2], 'SETEX': cmd[1:2], 'EXISTS': cmd[1:], 'DEL': cmd[1:], 'UNLINK': cmd[1:], 'TTL': cmd[1:2]}.get(name)
                redirect = None
                if cluster and keys and authed:
                    slots = {key_slot(k) for k in keys}
                    slot = slots.pop()
                    with lock:
                        own, target = owner[slot], migrating.get(slot)
                        missing = any(not live(db, k) for k in keys)
                    if slots:
                        redirect = b'-CROSSSLOT Keys in request don\'t hash to the same slot\r\n'
                    elif own != port and not (asking and target == port):
                        redirect = b'-MOVED %d 127.0.0.1:%d\r\n' % (slot, own)
                    elif own == port and target and missing:
                        redirect = b'-ASK %d 127.0.0.1:%d\r\n' % (slot, target)
                if name != 'ASKING':
                    asking = False
                if redirect:
                    out = redirect
                elif name == 'ASKING':
                    asking = True; out = b'+OK\r\n'
                elif name == 'SENTINEL' and '--sentinel' in opts:
                    sub = cmd[1].lower().decode()
                    if sub == 'get-master-addr-by-name':
                        master, addr = opts['--sentinel']
                        h, p = addr.rsplit(':', 1)
                        out = arr([bulk(h.encode()), bulk(p.encode())]) if cmd[2].decode() == master else b'*-1\r\n'
                    else:
                        out = b'*0\r\n'
                elif '--sentinel' in opts and name not in ('AUTH', 'PING', 'INFO', 'CLIENT', 'HELLO', 'QUIT', 'ROLE'):
                    out = b"-ERR unknown command '%s'\r\n" % cmd[0]
                elif name == 'ROLE':
                    out = arr([bulk(b'master'), b':0\r\n', b'*0\r\n'])
                elif name == 'CLUSTER' and cluster:
                    sub = cmd[1].upper()
                    if sub == b'SLOTS':
                        with lock:
                            ranges, start = [], 0
                            for s_ in range(1, 16385):
                                if s_ == 16384 or owner[s_] != owner[start]:
                                    ranges.append(arr([b':%d\r\n' % start, b':%d\r\n' % (s_ - 1), arr([bulk(b'127.0.0.1'), b':%d\r\n' % owner[start], bulk(b'%040d' % owner[start])])]))
                                    start = s_
                        out = arr(ranges)
                    elif sub == b'SETSLOT':
                        slot, how, p = int(cmd[2]), cmd[3].upper(), int(cmd[4])
                        with lock:
                            if how == b'NODE':
                                owner[slot] = p; migrating.pop(slot, None)
                            else:
                                migrating[slot] = p
                        out = b'+OK\r\n'
                    elif sub == b'KEYSLOT':
                        out = b':%d\r\n' % key_slot(cmd[2])
                    else:
                        out = b'-ERR unknown subcommand\r\n'
                elif name == 'AUTH':
                    ok = cmd[-1].decode() == opts.get('--password')
                    authed = ok
                    out = b'+OK\r\n' if ok else b'-WRONGPASS invalid username-password pair or user is disabled.\r\n'
                elif name == 'QUIT':
                    self.wfile.write(b'+OK\r\n'); return
                elif not authed and name not in ('HELLO',):
                    out = b'-NOAUTH Authentication required.\r\n'
                elif name == 'PING':
                    out = b'+PONG\r\n' if len(cmd) == 1 else bulk(cmd[1])
                elif name == 'ECHO':
                    out = bulk(cmd[1])
                elif name == 'SELECT':
                    i = int(cmd[1])
                    if cluster and i != 0:
                        out = b'-ERR SELECT is not allowed in cluster mode\r\n'
                    elif 0 <= i < 16:
                        db_index = i; out = b'+OK\r\n'
                    else:
                        out = b'-ERR DB index is out of range\r\n'
                elif name == 'CLIENT':
                    out = b'+OK\r\n'
                elif name == 'HELLO':
                    out = b'-ERR unknown command \'HELLO\'\r\n'
                elif name == 'GET':
                    with lock:
                        it = live(db, cmd[1])
                    out = bulk(it[0] if it else None)
                elif name == 'MGET':
                    with lock:
                        out = arr([bulk((live(db, k) or [None])[0]) for k in cmd[1:]])
                elif name in ('SET', 'SETEX'):
                    if name == 'SETEX':
                        k, ttl, v = cmd[1], int(cmd[2]), cmd[3]
                        exp = time.time() + ttl
                    else:
                        k, v, exp = cmd[1], cmd[2], 0
                        rest = [c.upper() for c in cmd[3:]]
                        if b'EX' in rest:
                            exp = time.time() + int(cmd[3 + rest.index(b'EX') + 1])
                        if b'PX' in rest:
                            exp = time.time() + int(cmd[3 + rest.index(b'PX') + 1]) / 1000
                    with lock:
                        db[k] = (v, exp)
                    out = b'+OK\r\n'
                elif name == 'EXISTS':
                    with lock:
                        out = b':%d\r\n' % sum(1 for k in cmd[1:] if live(db, k))
                elif name in ('DEL', 'UNLINK'):
                    with lock:
                        n = 0
                        for k in cmd[1:]:
                            if live(db, k):
                                del db[k]; n += 1
                    out = b':%d\r\n' % n
                elif name == 'TTL':
                    with lock:
                        it = live(db, cmd[1])
                    out = b':%d\r\n' % (-2 if not it else (-1 if not it[1] else int(it[1] - time.time())))
                elif name in ('SCAN', 'KEYS'):
                    pattern = '*'
                    if name == 'KEYS':
                        pattern = cmd[1].decode('latin1')
                    else:
                        up = [c.upper() for c in cmd]
                        if b'MATCH' in up:
                            pattern = cmd[up.index(b'MATCH') + 1].decode('latin1')
                    with lock:
                        keys = [k for k in list(db) if live(db, k) and fnmatch.fnmatchcase(k.decode('latin1'), pattern)]
                    out = arr([bulk(k) for k in keys]) if name == 'KEYS' else arr([bulk(b'0'), arr([bulk(k) for k in keys])])
                elif name == 'FLUSHDB':
                    with lock:
                        db.clear()
                    out = b'+OK\r\n'
                elif name == 'FLUSHALL':
                    with lock:
                        for d in dbs:
                            d.clear()
                    out = b'+OK\r\n'
                elif name == 'INFO':
                    out = bulk(b'# Server\r\nredis_version:7.2.0\r\nredis_mode:%s\r\n' % (b'cluster' if cluster else b'sentinel' if '--sentinel' in opts else b'standalone'))
                elif name == 'DEBUG':
                    with lock:
                        out = bulk(json.dumps({k.decode('latin1'): [v[0].hex(), v[1]] for k, v in db.items()}).encode())
                else:
                    out = b"-ERR unknown command '%s'\r\n" % cmd[0]
                self.wfile.write(out)
        except (EOFError, ConnectionError, ValueError):
            pass


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, addr):
        super().__init__(addr, Handler)
        self.dbs = [dict() for _ in range(16)]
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
