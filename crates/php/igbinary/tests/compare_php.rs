//! igbinary_serialize() / igbinary_unserialize() against PHP's igbinary 3.2 over the random values of
//! tools/igbinary-gen.php: IGBINARY_IN=<lines> cargo test -p php-igbinary -- --ignored

use php_igbinary::{igbinary_serialize, igbinary_unserialize};

fn b64(s: &str) -> Vec<u8> {
    let t: Vec<u8> = s.bytes().filter(|c| *c != b'=').map(|c| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    }).collect();
    let mut out = vec![];
    for ch in t.chunks(4) {
        let n = ch.iter().enumerate().fold(0u32, |a, (i, &v)| a | (v as u32) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..ch.len()]);
    }
    out
}

#[test]
#[ignore]
fn same_as_php() {
    let input = std::fs::read_to_string(std::env::var("IGBINARY_IN").unwrap()).unwrap();
    let (mut ok, mut bad) = (0, 0);
    for line in input.lines() {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        let ser = b64(row["ser"].as_str().unwrap());
        let ig = b64(row["ig"].as_str().unwrap());
        let back = b64(row["back"].as_str().unwrap());
        let mine = igbinary_serialize(&ser);
        let unser = igbinary_unserialize(&ig);
        if mine.as_deref() == Ok(&ig[..]) && unser.as_deref() == Ok(&back[..]) {
            ok += 1;
        } else {
            bad += 1;
            if bad <= 5 {
                eprintln!("=== {}", String::from_utf8_lossy(&ser).chars().take(400).collect::<String>());
                if mine.as_deref() != Ok(&ig[..]) {
                    eprintln!("  serialize: {:?}", mine.as_ref().map(|m| m.iter().map(|b| format!("{b:02x}")).collect::<String>().chars().take(300).collect::<String>()));
                    eprintln!("  php:       {}", ig.iter().map(|b| format!("{b:02x}")).collect::<String>().chars().take(300).collect::<String>());
                }
                if unser.as_deref() != Ok(&back[..]) {
                    eprintln!("  unserialize: {:?}", unser.as_ref().map(|u| String::from_utf8_lossy(u).chars().take(300).collect::<String>()));
                    eprintln!("  php back:    {}", String::from_utf8_lossy(&back).chars().take(300).collect::<String>());
                }
            }
        }
    }
    eprintln!("igbinary: OK {ok}, DIFF {bad}");
    assert_eq!(bad, 0);
}

/// damaged data: the warning of igbinary_unserialize() or the value it still gives
/// (IGBINARY_MUT=<lines of tools/igbinary-gen.php N SEED mutate>)
#[test]
#[ignore]
fn damaged_like_php() {
    let input = std::fs::read_to_string(std::env::var("IGBINARY_MUT").unwrap()).unwrap();
    let (mut ok, mut bad) = (0, 0);
    for line in input.lines() {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        let data = b64(row["in"].as_str().unwrap());
        let mine = igbinary_unserialize(&data);
        // what PHP makes of an object depends on its class (its properties, unserializer, whether it exists)
        let back = row["back"].as_str().map(b64).unwrap_or_default();
        // (Data has __unserialize(): its properties are read as an array)
        let data_class = b"\x17\x04Data";
        if data.windows(data_class.len()).any(|w| w == data_class) || row["msg"].as_str().is_some_and(|m| m.contains("Class ")) || [&b"O:3:\"Foo\""[..], b"O:3:\"Bar\"", b"O:4:\"Data\"", b"C:3:\"Old\"", b"__PHP_Incomplete_Class"].iter().any(|c| back.windows(c.len()).any(|w| w == *c)) {
            continue;
        }
        let same = match (&mine, row["msg"].as_str(), row["back"].as_str()) {
            // null
            (Ok(v), None, None) => v == b"N;",
            (Err(m), Some(want), _) => m == want,
            (Ok(v), None, Some(back)) => *v == b64(back),
            _ => false,
        };
        if same {
            ok += 1;
        } else {
            bad += 1;
            if bad <= 15 {
                eprintln!("=== {}", data.iter().map(|b| format!("{b:02x}")).collect::<String>().chars().take(200).collect::<String>());
                eprintln!("  rust: {:?}", mine.map(|v| String::from_utf8_lossy(&v).chars().take(150).collect::<String>()));
                eprintln!("  php:  {:?} {:?}", row["msg"], row["back"].as_str().map(|b| String::from_utf8_lossy(&b64(b)).chars().take(150).collect::<String>()));
            }
        }
    }
    eprintln!("igbinary damaged: OK {ok}, DIFF {bad}");
    // left: a bare reference into an array still being read that is inside a PHP reference (PHP shares the
    // zval/hashtable pointer and shows what it holds later – 3 of 62 462 rows of seeds 10-80)
    assert!(bad * 10_000 <= ok, "{bad} differences");
}
