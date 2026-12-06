//! RedisCluster redirections, RedisSentinel and TLS against tools/fake-servers/redis.py (python3).

use std::process::{Child, Command, Stdio};

use php_redis::redis::Reply;
use php_redis::redis_cluster::{key_slot, ClusterOptions, RedisCluster};
use php_redis::redis_sentinel::{RedisSentinel, SentinelOptions};
use php_redis::Redis;

fn tools() -> String {
    format!("{}/../../../tools/fake-servers", env!("CARGO_MANIFEST_DIR"))
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn server(args: &[&str]) -> Server {
    let mut child = Command::new("python3").arg(format!("{}/redis.py", tools())).args(args).stdout(Stdio::piped()).spawn().unwrap();
    use std::io::BufRead;
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    Server(child)
}

fn admin(port: u16, args: &[&str]) {
    let mut r = Redis::new();
    r.connect("127.0.0.1", port, 1.0, 0.0, None).unwrap();
    r.call(args.iter().map(|a| a.as_bytes().to_vec()).collect()).unwrap();
}

#[test]
fn cluster_redirections() {
    let _s = server(&["21270,21271,21272", "--cluster"]);
    let mut c = RedisCluster::new(&["127.0.0.1:21271".into()], ClusterOptions { timeout: 1.0, ..Default::default() }).unwrap();
    assert_eq!(c.masters(), vec![("127.0.0.1".into(), 21270), ("127.0.0.1".into(), 21271), ("127.0.0.1".into(), 21272)]);
    let keys: Vec<String> = (0..50).map(|i| format!("key{i}")).collect();
    for k in &keys {
        assert_eq!(c.set(k, k.as_bytes()).unwrap(), Reply::Status("OK".into()));
    }
    let values = c.mget(&keys).unwrap().unwrap();
    assert_eq!(values, keys.iter().map(|k| Some(k.as_bytes().to_vec())).collect::<Vec<_>>());
    // every master has some of them
    for m in c.masters() {
        let mut cursor = None;
        assert!(!c.scan(&mut cursor, &m, "key*", 1000).unwrap().unwrap().is_empty());
    }

    // MOVED: the slot of "foo" (12182, on 21272) goes to 21270; the client follows and remembers
    assert_eq!(key_slot(b"foo"), 12182);
    admin(21270, &["CLUSTER", "SETSLOT", "12182", "NODE", "21270"]);
    assert_eq!(c.set("foo", b"moved").unwrap(), Reply::Status("OK".into()));
    let mut direct = Redis::new();
    direct.connect("127.0.0.1", 21270, 1.0, 0.0, None).unwrap();
    assert_eq!(direct.call(vec![b"GET".to_vec(), b"foo".to_vec()]).unwrap(), Reply::Bulk(Some(b"moved".to_vec())));

    // ASK: the slot of "bar" (5061, on 21270) migrating to 21271, where the key is; ASKING first
    assert_eq!(key_slot(b"bar"), 5061);
    admin(21270, &["CLUSTER", "SETSLOT", "5061", "MIGRATING", "21271"]);
    let mut target = Redis::new();
    target.connect("127.0.0.1", 21271, 1.0, 0.0, None).unwrap();
    target.call(vec![b"ASKING".to_vec()]).unwrap();
    assert_eq!(target.call(vec![b"SET".to_vec(), b"bar".to_vec(), b"asked".to_vec()]).unwrap(), Reply::Status("OK".into()));
    assert_eq!(c.mget(&["bar".into()]).unwrap().unwrap(), vec![Some(b"asked".to_vec())]);

    // a key across slots and keys deleted in batches
    assert_eq!(c.del(&keys).unwrap(), Some(50));
    assert!(RedisCluster::new(&["127.0.0.1:1".into()], ClusterOptions { timeout: 1.0, ..Default::default() }).is_err());
}

#[test]
fn sentinel() {
    let _s = server(&["21273", "--sentinel", "mymaster", "10.0.0.7:6380"]);
    let mut s = RedisSentinel::new(SentinelOptions { host: "127.0.0.1".into(), port: 21273, connect_timeout: 1.0, ..Default::default() });
    assert_eq!(s.get_master_addr_by_name("mymaster").unwrap(), Some(("10.0.0.7".into(), "6380".into())));
    assert_eq!(s.get_master_addr_by_name("other").unwrap(), None);
}

#[test]
fn tls() {
    let dir = format!("{}/tls", tools());
    let _s = server(&["21274", "--tls", &format!("{dir}/server.pem"), &format!("{dir}/server.key")]);
    let opts = |o: &[(&str, &str)]| o.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
    let ca = format!("{dir}/ca.pem");
    let mut r = Redis::new();
    r.connect_with("tls://127.0.0.1", 21274, 1.0, 0.0, None, Some(&opts(&[("cafile", &ca)]))).unwrap();
    assert_eq!(r.call(vec![b"PING".to_vec()]).unwrap(), Reply::Status("PONG".into()));
    // the name is checked: localhost is in the certificate, example.com is not
    let mut r = Redis::new();
    assert!(r.connect_with("tls://localhost", 21274, 1.0, 0.0, None, Some(&opts(&[("cafile", &ca)]))).is_ok());
    let mut r = Redis::new();
    assert!(r.connect_with("tls://127.0.0.1", 21274, 1.0, 0.0, None, Some(&opts(&[("cafile", &ca), ("peer_name", "example.com")]))).is_err());
    let mut r = Redis::new();
    assert!(r.connect_with("tls://127.0.0.1", 21274, 1.0, 0.0, None, Some(&opts(&[("cafile", &ca), ("peer_name", "example.com"), ("verify_peer_name", "")]))).is_ok());
    // without the CA the chain is unknown, unless the peer isn't verified
    let mut r = Redis::new();
    assert!(r.connect("tls://127.0.0.1", 21274, 1.0, 0.0, None).is_err());
    let mut r = Redis::new();
    r.connect_with("tls://127.0.0.1", 21274, 1.0, 0.0, None, Some(&opts(&[("verify_peer", "")]))).unwrap();
    assert_eq!(r.call(vec![b"PING".to_vec()]).unwrap(), Reply::Status("PONG".into()));
}

#[test]
fn subscribe_with_callback() {
    use php_redis::zval::Zval;
    let _s = server(&["8165"]);
    let msgs = "*3\r\n$9\r\nsubscribe\r\n$2\r\nch\r\n:1\r\n*3\r\n$7\r\nmessage\r\n$2\r\nch\r\n$5\r\nhello\r\n*3\r\n$7\r\nmessage\r\n$2\r\nch\r\n$3\r\nbye\r\n";
    admin(8165, &["FAKE.NEXT", msgs]);
    let mut r = Redis::new();
    r.connect("127.0.0.1", 8165, 1.0, 1.0, None).unwrap();
    let mut got = vec![];
    let out = r
        .subscribe_with("subscribe", &[b"ch".to_vec()], |_, args| {
            let done = args[1] == Zval::str("bye");
            got.push(args);
            !done
        })
        .unwrap();
    assert_eq!(out, Zval::Bool(true));
    assert_eq!(got, vec![vec![Zval::str("ch"), Zval::str("hello")], vec![Zval::str("ch"), Zval::str("bye")]]);
}
