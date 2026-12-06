#!/usr/bin/env python3
"""A fake memcached server (binary and text protocol) for the interop tests of the Rust memcached client:
no memcached is installed. Usage: memcached.py PORT [PORT ...] [--log FILE]
Items are shared between the ports only when --shared is given; every request is logged as JSON lines
{"port", "op", "key", "args"} to --log (args: the rest of a text command line, the extras of a binary
request in hex). A request "stats dump" (text) prints the items as JSON; "stats cachedump <slab> <limit>"
lists the keys of a slab class as memcached 1.6 does (the class from the item size, 64 classes).
Items carry CAS tokens; incr/decr, touch, cas/gets and stats answer as memcached 1.6 does.
With --log-connect every new connection is logged too (op "connect"). A text request
"fake_delay <ms>" (not logged, answered "OK") makes the server of that port wait so long before it
answers (0: no more; a binary batch of requests waits once, after its first request is logged, a text
command after it is logged), so that the order in which several servers answer is known. Quiet
requests and "noreply" are answered only on errors, as memcached does."""
import json, os, select, socketserver, struct, sys, threading, time

args = sys.argv[1:]
log_path = None
shared = '--shared' in args
log_connect = '--log-connect' in args
if '--log' in args:
    i = args.index('--log'); log_path = args[i + 1]; del args[i:i + 2]
ports = [int(a) for a in args if a.isdigit()]
stores = {}
lock = threading.Lock()
cas_counter = [0]
started = time.time()
# fake_delay: the delay of the replies by port, in seconds
delays = {}
# the version the server reports (MEMC_FAKE_VERSION)
version = os.environ.get('MEMC_FAKE_VERSION', '1.6.21').encode()


def next_cas():
    cas_counter[0] += 1
    return cas_counter[0]


def stats(s, args):
    """the general stats (None: an unknown group)"""
    if args not in (b'', b'settings'):
        return None
    if args == b'settings':
        return [(b'maxbytes', b'67108864'), (b'maxconns', b'1024'), (b'tcpport', b'0'), (b'evictions', b'on'), (b'growth_factor', b'1.25'), (b'item_size_max', b'1048576')]
    with lock:
        items = [v for v in s.values() if alive(v)]
    return [(b'pid', b'4242'), (b'uptime', b'%d' % int(time.time() - started)), (b'version', b'1.6.0-fake'),
            (b'libevent', b'2.1.12-stable'), (b'pointer_size', b'64'), (b'rusage_user', b'0.123456'),
            (b'rusage_system', b'0.654321'), (b'max_connections', b'1024'), (b'curr_items', b'%d' % len(items)),
            (b'bytes', b'%d' % sum(len(v[1]) for v in items)), (b'threads', b'4'), (b'hash_power_level', b'16'),
            (b'slab_reassign_rescues', b'0'), (b'limit_maxbytes', b'67108864')]


def delta(s, key, incr, amount, create=None):
    """incr/decr: (status, value): status 'ok', 'missing' or 'badval' (create: (initial, exptime))"""
    with lock:
        item = s.get(key)
        if not item or not alive(item):
            if create is None:
                return 'missing', None
            s[key] = (0, b'%d' % create[0], exptime(create[1]), next_cas())
            return 'ok', create[0]
        v = item[1]
        if not v.strip(b' ').isdigit() or len(v.strip(b' ')) > 20 or int(v.strip(b' ')) >= 1 << 64:
            return 'badval', None
        n = int(v.strip(b' '))
        n = (n + amount) & ((1 << 64) - 1) if incr else max(n - amount, 0)
        res = b'%d' % n
        # a shorter value is replaced in place, padded with spaces (do_add_delta)
        if not incr and len(res) < len(v):
            res = res + b' ' * (len(v) - len(res))
        s[key] = (item[0], res, item[2], next_cas())
        return 'ok', n


def store(port):
    return stores.setdefault(0 if shared else port, {})


def log(port, op, key=b'', args=b''):
    if log_path:
        with lock, open(log_path, 'a') as f:
            f.write(json.dumps({'port': port, 'op': op, 'key': key.decode('latin1'), 'args': args.decode('latin1')}) + '\n')


def slab_class(key, value):
    """the slab class of an item (memcached 1.6 defaults: 48 byte header with CAS, chunks from 96
    bytes growing by 1.25, aligned to 8; at most 63 classes)"""
    size = 48 + len(key) + 1 + len(value) + 2
    chunk, cls = 96, 1
    while size > chunk and cls < 63:
        chunk = int(chunk * 1.25)
        chunk += (8 - chunk % 8) % 8
        cls += 1
    return cls


def alive(item):
    if item is None:
        return False
    exp = item[2]
    return exp == 0 or exp > time.time()


def exptime(e):
    if e == 0:
        return 0
    return e if e > 30 * 86400 else time.time() + e


class Handler(socketserver.BaseRequestHandler):
    def recv(self, n):
        b = b''
        while len(b) < n:
            c = self.request.recv(n - len(b))
            if not c:
                raise EOFError
            b += c
        return b

    def send(self, port, data):
        # a client that closed with replies unread resets the connection: the requests already
        # received are still processed (without replies), so that what is stored doesn't depend on
        # when the reset arrives
        if getattr(self, 'reset', False):
            return
        try:
            self.request.sendall(data)
        except ConnectionError:
            self.reset = True

    def delay(self, port):
        """fake_delay: the wait before the server answers"""
        if delays.get(port):
            time.sleep(delays[port])

    def handle(self):
        port = self.server.server_address[1]
        if log_connect:
            log(port, 'connect')
        try:
            first = self.recv(1)
            if first == b'\x80':
                # the replies are corked until no request is waiting, as memcached does
                self.pending = b''
                batch = True
                while True:
                    self.binary(port, first, batch)
                    batch = False
                    if not select.select([self.request], [], [], 0)[0]:
                        self.send(port, self.pending)
                        self.pending = b''
                        batch = True
                    first = self.recv(1)
            else:
                buf = first
                while True:
                    while b'\r\n' not in buf:
                        if getattr(self, 'reset', False):
                            return
                        c = self.request.recv(65536)
                        if not c:
                            return
                        buf += c
                    line, buf = buf.split(b'\r\n', 1)
                    buf = self.text(port, line, buf)
        except (EOFError, ConnectionError):
            pass

    def reply(self, op, status=0, key=b'', extras=b'', value=b'', opaque=0, cas=0):
        body = extras + key + value
        self.pending += struct.pack('>BBHBBHIIQ', 0x81, op, len(key), len(extras), 0, status, len(body), opaque, cas) + body

    def binary(self, port, magic, batch=False):
        h = magic + self.recv(23)
        _, op, klen, elen, _, _, blen, opaque, cas = struct.unpack('>BBHBBHIIQ', h)
        body = self.recv(blen)
        extras, key, value = body[:elen], body[elen:elen + klen], body[elen + klen:]
        s = store(port)
        # a SASL request is logged with its data
        log(port, 'b%02x' % op, key, (extras + value if op in (0x21, 0x22) else extras).hex().encode())
        if batch:
            self.delay(port)
        if op in (0x00, 0x09, 0x0c, 0x0d):  # get, getq, getk, getkq
            with lock:
                item = s.get(key)
            if item and alive(item):
                self.reply(op, 0, key if op in (0x0c, 0x0d) else b'', struct.pack('>I', item[0]), item[1], opaque, item[3])
            elif op in (0x00, 0x0c):
                self.reply(op, 1, b'', b'', b'Not found', opaque)
        elif op in (0x01, 0x11, 0x03, 0x13):  # set, setq, replace, replaceq (a CAS token: only over that version)
            flags, exp = struct.unpack('>II', extras)
            with lock:
                item = s.get(key)
                if (cas or op in (0x03, 0x13)) and not alive(item):
                    status, new = 1, 0
                elif cas and item[3] != cas:
                    status, new = 2, 0
                else:
                    status, new = 0, next_cas()
                    s[key] = (flags, value, exptime(exp), new)
            if op in (0x01, 0x03) or status:
                self.reply(op, status, value=[b'', b'Not found', b'Data exists for key.'][status], opaque=opaque, cas=new)
        elif op in (0x02, 0x12):  # add, addq
            flags, exp = struct.unpack('>II', extras)
            with lock:
                item = s.get(key)
                if alive(item):
                    status, new = 2, 0
                else:
                    status, new = 0, next_cas()
                    s[key] = (flags, value, exptime(exp), new)
            if op == 0x02 or status:
                self.reply(op, status, value=[b'', b'', b'Data exists for key.'][status], opaque=opaque, cas=new)
        elif op in (0x0e, 0x0f, 0x19, 0x1a):  # append, prepend, appendq, prependq (no extras)
            with lock:
                item = s.get(key)
                if alive(item):
                    new = next_cas()
                    s[key] = (item[0], item[1] + value if op in (0x0e, 0x19) else value + item[1], item[2], new)
                    status = 0
                else:
                    status, new = 5, 0
            if op in (0x0e, 0x0f) or status:
                self.reply(op, status, value=b'Not stored.' if status else b'', opaque=opaque, cas=new)
        elif op in (0x05, 0x06, 0x15, 0x16):  # increment, decrement, incrementq, decrementq
            amount, initial, exp = struct.unpack('>QQI', extras)
            st, n = delta(s, key, op in (0x05, 0x15), amount, None if exp == 0xffffffff else (initial, exp))
            if st == 'ok' and op in (0x15, 0x16):
                pass
            elif st == 'ok':
                self.reply(op, 0, value=struct.pack('>Q', n), opaque=opaque, cas=s[key][3])
            elif st == 'missing':
                self.reply(op, 1, value=b'Not found', opaque=opaque)
            else:
                self.reply(op, 6, value=b'Non-numeric server-side value for incr or decr', opaque=opaque)
        elif op == 0x1c:  # touch
            exp, = struct.unpack('>I', extras)
            with lock:
                item = s.get(key)
                if alive(item):
                    s[key] = (item[0], item[1], exptime(exp), item[3])
            if alive(item):
                self.reply(op, 0, opaque=opaque, cas=item[3])
            else:
                self.reply(op, 1, value=b'Not found', opaque=opaque)
        elif op == 0x10:  # stat
            st = stats(s, key)
            if st is None:
                self.reply(op, 1, value=b'Not found', opaque=opaque)
            else:
                for k, v in st:
                    self.reply(op, 0, k, value=v, opaque=opaque)
                self.reply(op, opaque=opaque)
        elif op in (0x04, 0x14):  # delete, deleteq
            with lock:
                found = s.pop(key, None)
            if op == 0x04 or not found:
                self.reply(op, 0 if found else 1, value=b'' if found else b'Not found', opaque=opaque)
        elif op in (0x08, 0x18):  # flush
            with lock:
                s.clear()
            if op == 0x08:
                self.reply(op, opaque=opaque)
        elif op == 0x0a:  # noop
            self.reply(op, opaque=opaque)
        elif op in (0x07, 0x17):  # quit, quitq: the connection is closed (after the reply of quit)
            if op == 0x07:
                self.reply(op, opaque=opaque)
            self.request.sendall(self.pending)
            raise EOFError
        elif op == 0x20:  # sasl list mechs
            self.reply(op, value=b'PLAIN', opaque=opaque)
        elif op == 0x21:  # sasl auth
            # PLAIN: authzid NUL authcid NUL password (cyrus-sasl sends the user as authzid too)
            parts = value.split(b'\0')
            ok = len(parts) == 3 and parts[0] in (b'', b'user') and parts[1:] == [b'user', b'pass']
            self.reply(op, 0 if ok else 0x20, value=b'Authenticated' if ok else b'Auth failure', opaque=opaque)
        elif op == 0x0b:  # version
            self.reply(op, value=version, opaque=opaque)
        else:
            self.reply(op, 0x81, value=b'Unknown command', opaque=opaque)

    def text(self, port, line, buf):
        parts = line.split(b' ')
        cmd, s = parts[0], store(port)
        if cmd == b'fake_delay':
            delays[port] = int(parts[1]) / 1000
            self.request.sendall(b'OK\r\n')
            return buf
        log(port, 't' + cmd.decode(), parts[1] if len(parts) > 1 else b'', b' '.join(parts[1:]))
        self.delay(port)
        out = b''
        if cmd in (b'get', b'gets'):
            for k in parts[1:]:
                with lock:
                    item = s.get(k)
                if item and alive(item):
                    out += b'VALUE %s %d %d%s\r\n%s\r\n' % (k, item[0], len(item[1]), b' %d' % item[3] if cmd == b'gets' else b'', item[1])
            out += b'END\r\n'
        elif cmd in (b'set', b'cas'):
            k, flags, exp, n = parts[1], int(parts[2]), int(parts[3]), int(parts[4])
            while len(buf) < n + 2:
                c = self.request.recv(65536)
                if not c:
                    raise EOFError
                buf += c
            with lock:
                item = s.get(k)
                if cmd == b'cas' and (len(parts) < 6 or not parts[5].isdigit()):
                    out = b'ERROR\r\n'
                elif cmd == b'cas' and not alive(item):
                    out = b'NOT_FOUND\r\n'
                elif cmd == b'cas' and item[3] != int(parts[5]):
                    out = b'EXISTS\r\n'
                else:
                    s[k] = (flags, buf[:n], exptime(exp), next_cas())
                    out = b'STORED\r\n'
            buf = buf[n + 2:]
            if parts[-1] == b'noreply':
                out = b''
        elif cmd in (b'add', b'replace', b'append', b'prepend'):
            k, flags, exp, n = parts[1], int(parts[2]), int(parts[3]), int(parts[4])
            while len(buf) < n + 2:
                c = self.request.recv(65536)
                if not c:
                    raise EOFError
                buf += c
            with lock:
                item = s.get(k)
                if (cmd == b'add') == alive(item):
                    out = b'NOT_STORED\r\n'
                elif cmd == b'append':
                    s[k] = (item[0], item[1] + buf[:n], item[2], next_cas())
                    out = b'STORED\r\n'
                elif cmd == b'prepend':
                    s[k] = (item[0], buf[:n] + item[1], item[2], next_cas())
                    out = b'STORED\r\n'
                else:
                    s[k] = (flags, buf[:n], exptime(exp), next_cas())
                    out = b'STORED\r\n'
            buf = buf[n + 2:]
            if parts[-1] == b'noreply':
                out = b''
        elif cmd in (b'incr', b'decr'):
            if len(parts) < 3 or not parts[2].isdigit():
                out = b'CLIENT_ERROR invalid numeric delta argument\r\n'
            else:
                st, n = delta(s, parts[1], cmd == b'incr', int(parts[2]))
                out = {'ok': b'%d\r\n' % (n or 0), 'missing': b'NOT_FOUND\r\n', 'badval': b'CLIENT_ERROR cannot increment or decrement non-numeric value\r\n'}[st]
                if parts[-1] == b'noreply':
                    out = b''
        elif cmd == b'touch':
            with lock:
                item = s.get(parts[1])
                if alive(item):
                    s[parts[1]] = (item[0], item[1], exptime(int(parts[2])), item[3])
            out = b'' if parts[-1] == b'noreply' else (b'TOUCHED\r\n' if alive(item) else b'NOT_FOUND\r\n')
        elif cmd == b'delete':
            with lock:
                found = s.pop(parts[1], None)
            out = b'' if parts[-1] == b'noreply' else (b'DELETED\r\n' if found else b'NOT_FOUND\r\n')
        elif cmd == b'flush_all':
            with lock:
                s.clear()
            out = b'' if parts[-1] == b'noreply' else b'OK\r\n'
        elif cmd == b'quit':
            raise EOFError
        elif cmd == b'version':
            out = b'VERSION %s\r\n' % version
        elif cmd == b'stats' and parts[1:] == [b'dump']:
            with lock:
                d = {k.decode('latin1'): [v[0], v[1].hex(), v[2]] for k, v in s.items()}
            out = json.dumps(d).encode() + b'\r\nEND\r\n'
        elif cmd == b'stats' and parts[1:2] == [b'cachedump']:
            # memcached 1.6: MAX_NUMBER_OF_SLAB_CLASSES is 64; the most recent item first
            if len(parts) < 4 or not parts[2].isdigit() or not parts[3].isdigit():
                out = b'CLIENT_ERROR bad command line format\r\n'
            elif int(parts[2]) >= 64:
                out = b'CLIENT_ERROR Illegal slab id\r\n'
            else:
                cls, limit = int(parts[2]), int(parts[3])
                with lock:
                    items = sorted(((v[3], k, v) for k, v in s.items() if alive(v) and slab_class(k, v[1]) == cls), reverse=True)
                if limit:
                    items = items[:limit]
                out = b''.join(b'ITEM %s [%d b; %d s]\r\n' % (k, len(v[1]), int(v[2]) if v[2] else int(started)) for _, k, v in items) + b'END\r\n'
        elif cmd == b'stats':
            st = stats(s, b' '.join(parts[1:]).strip())
            out = b'ERROR\r\n' if st is None else b''.join(b'STAT %s %s\r\n' % kv for kv in st) + b'END\r\n'
        else:
            out = b'ERROR\r\n'
        if out:
            self.send(port, out)
        return buf


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


servers = [Server(('127.0.0.1', p), Handler) for p in ports]
for srv in servers[1:]:
    threading.Thread(target=srv.serve_forever, daemon=True).start()
print('ready', flush=True)
servers[0].serve_forever()
