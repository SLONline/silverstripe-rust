//! `finfo(FILEINFO_MIME_TYPE)->file()` of PHP's bundled libmagic, for the formats File.allowed_extensions permits.
//!
//! libmagic's magic database has thousands of rules; this port keeps the checks of file_buffer() in their order
//! (very short files, tar, JSON, CSV, CDF, the binary magic rules, then the text tests of ascmagic) with the rules
//! (from the magic sources: images, animation, audio, riff, archive, msooxml, sgml, commands, c-lang, …) of the
//! uploadable formats. A format without a rule here is `application/octet-stream` (binary) or `text/plain`
//! (text), like libmagic for data it does not recognise. Verified against PHP on tools/mime-compare.sh's corpus.

/// The MIME type of a buffer as `finfo::buffer()` / `finfo::file()` report it
pub fn mime_type(b: &[u8]) -> String {
    // file_buffer(): empty and one-byte files
    if b.is_empty() {
        return "application/x-empty".into();
    }
    if b.len() == 1 {
        return "application/octet-stream".into();
    }
    // is_tar()
    if is_tar(b) {
        return "application/x-tar".into();
    }
    // file_encoding() looks at the buffer without its trailing NUL bytes
    let mut n = b.len();
    while n > 1 && b[n - 1] == 0 {
        n -= 1;
    }
    let text = text_encoding(&b[..n]).is_some();
    // is_json() (5.35+), is_csv() (5.38+)
    if text && is_json(b) {
        return "application/json".into();
    }
    if text && is_csv(b) {
        return "text/csv".into();
    }
    // file_trycdf()
    if b.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        return cdf_mime(b).into();
    }
    // file_softmagic() BINTEST
    if let Some(m) = binary_magic(b) {
        return m;
    }
    // file_ascmagic(): the text tests on text data
    if text {
        return text_magic(&b[..n]).into();
    }
    "application/octet-stream".into()
}

fn at(b: &[u8], off: usize, s: &[u8]) -> bool {
    b.len() >= off + s.len() && &b[off..off + s.len()] == s
}

fn byte(b: &[u8], off: usize) -> Option<u8> {
    b.get(off).copied()
}

fn le16(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn le32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn be32(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn find(b: &[u8], from: usize, range: usize, needle: &[u8]) -> Option<usize> {
    if from >= b.len() {
        return None;
    }
    let end = (from + range + needle.len()).min(b.len());
    b[from..end].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

/// is_tar(): a POSIX / GNU tar header (ustar magic and a valid checksum)
fn is_tar(b: &[u8]) -> bool {
    if b.len() < 512 {
        return false;
    }
    let field = &b[148..156];
    let digits: String = field.iter().take_while(|c| **c != 0 && **c != b' ').map(|c| *c as char).collect();
    let digits = digits.trim_start();
    let Ok(sum) = u32::from_str_radix(digits, 8) else { return false };
    let mut calc: u32 = 0;
    for (i, c) in b[..512].iter().enumerate() {
        calc += if (148..156).contains(&i) { b' ' as u32 } else { *c as u32 };
    }
    sum == calc && (at(b, 257, b"ustar\0") || at(b, 257, b"ustar  \0"))
}

/// file_encoding(): ASCII, UTF-8 or ISO-8859 text (looks_ascii / looks_utf8 / looks_latin1)
fn text_encoding(b: &[u8]) -> Option<&'static str> {
    // text_chars: T for printable ASCII and \a\b\t\n\v\f\r\e, I (ISO-8859) for 0xA0..0xFF
    let t = |c: u8| matches!(c, 7..=13 | 27 | 0x20..=0x7e);
    if b.iter().all(|c| t(*c)) {
        return Some("us-ascii");
    }
    if std::str::from_utf8(b).is_ok() && b.iter().all(|c| *c >= 0x80 || t(*c)) {
        return Some("utf-8");
    }
    if b.iter().all(|c| t(*c) || *c >= 0xa0) {
        return Some("iso-8859-1");
    }
    None
}

/// is_json(): one JSON object or array (with surrounding whitespace)
fn is_json(b: &[u8]) -> bool {
    let s = String::from_utf8_lossy(b);
    let t = s.trim();
    (t.starts_with('{') || t.starts_with('[')) && serde_json::from_str::<serde_json::Value>(t).is_ok()
}

/// is_csv(): at least two lines with the same number (>1) of comma separated fields (quotes respected)
fn is_csv(b: &[u8]) -> bool {
    let mut lines = 0;
    let mut fields = 0usize;
    let mut nf = 1usize;
    let mut quote = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' => quote = !quote,
            b',' if !quote => nf += 1,
            b'\n' if !quote => {
                if lines == 0 {
                    fields = nf;
                } else if nf != fields {
                    return false;
                }
                if fields < 2 {
                    return false;
                }
                lines += 1;
                nf = 1;
            }
            _ => {}
        }
        i += 1;
    }
    lines >= 2 && !quote
}

/// file_trycdf(): the MIME type of a Compound Document File by the names of the root storage's entries
/// (cdf_file_dir_info name2mime), else `application/x-ole-storage`
fn cdf_mime(b: &[u8]) -> &'static str {
    let names = cdf_dir_names(b);
    const NAME2MIME: &[(&str, &str)] = &[
        ("Book", "application/vnd.ms-excel"),
        ("Workbook", "application/vnd.ms-excel"),
        ("WordDocument", "application/msword"),
        ("PowerPoint", "application/vnd.ms-powerpoint"),
        ("DigitalSignature", "application/vnd.ms-msi"),
    ];
    for (prefix, mime) in NAME2MIME {
        if names.iter().any(|n| n.starts_with(prefix)) {
            return mime;
        }
    }
    "application/x-ole-storage"
}

/// The directory entry names of a CFB file (the first directory sector chain)
fn cdf_dir_names(b: &[u8]) -> Vec<String> {
    let Some(shift) = le16(b, 30) else { return vec![] };
    if !(7..=16).contains(&shift) {
        return vec![];
    }
    let sec = 1usize << shift;
    let Some(first_dir) = le32(b, 48) else { return vec![] };
    // the FAT sector list in the header (109 entries)
    let fat_sectors: Vec<u32> = (0..109).filter_map(|i| le32(b, 76 + i * 4)).filter(|s| *s < 0xfffffffa).collect();
    let next = |s: u32| -> Option<u32> {
        let per = sec / 4;
        let fs = *fat_sectors.get(s as usize / per)?;
        le32(b, (fs as usize + 1) * sec + (s as usize % per) * 4)
    };
    let off = |s: u32| (s as usize + 1) * sec;
    let mut names = vec![];
    let mut s = first_dir;
    let mut seen = 0;
    while s < 0xfffffffa && seen < 64 {
        seen += 1;
        let base = off(s);
        for e in 0..sec / 128 {
            let p = base + e * 128;
            let Some(len) = le16(b, p + 64) else { break };
            let len = (len as usize).min(64);
            if len < 2 {
                continue;
            }
            let units: Vec<u16> = (0..len / 2 - 1).filter_map(|i| le16(b, p + i * 2)).collect();
            names.push(String::from_utf16_lossy(&units));
        }
        s = match next(s) {
            Some(n) => n,
            None => break,
        };
    }
    names
}

/// The ftyp brands of ISO media (animation: `4 string ftyp`)
fn ftyp_mime(brand: &[u8]) -> Option<&'static str> {
    Some(match brand {
        b"qt  " => "video/quicktime",
        b"M4A " => "audio/x-m4a",
        b"M4B " => "audio/mp4",
        b"M4P " => "video/mp4",
        b"M4V " | b"M4VH" | b"M4VP" => "video/x-m4v",
        b"3gp4" | b"3gp5" | b"3gp6" | b"3gp7" | b"3ge6" | b"3ge7" | b"3gg6" => "video/3gpp",
        b"3g2a" | b"3g2b" | b"3g2c" => "video/3gpp2",
        b"avif" | b"avis" => "image/avif",
        b"heic" | b"heix" => "image/heic",
        b"mif1" | b"msf1" => "image/heif",
        b"jp2 " => "image/jp2",
        b"crx " => "image/x-canon-cr3",
        b"isom" | b"iso2" | b"iso3" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"mmp4" | b"avc1" | b"dash" | b"MSNV" | b"NDAS"
        | b"F4V " | b"f4v " => "video/mp4",
        _ => return None,
    })
}

/// file_softmagic() BINTEST: the binary rules of the uploadable formats
fn binary_magic(b: &[u8]) -> Option<String> {
    let m = |s: &str| Some(s.to_string());
    // images
    if at(b, 0, b"\x89PNG\r\n\x1a\n") {
        return m("image/png");
    }
    if at(b, 0, b"\xff\xd8\xff") {
        return m("image/jpeg");
    }
    if at(b, 0, b"GIF87a") || at(b, 0, b"GIF89a") {
        return m("image/gif");
    }
    if at(b, 0, b"BM") && matches!(le32(b, 14), Some(12 | 40 | 52 | 56 | 64 | 108 | 124)) {
        return m("image/bmp");
    }
    if at(b, 0, b"II*\0") || at(b, 0, b"MM\0*") {
        return m("image/tiff");
    }
    if at(b, 0, b"RIFF") {
        if at(b, 8, b"WEBP") {
            return m("image/webp");
        }
        if at(b, 8, b"WAVE") {
            return m("audio/x-wav");
        }
        if at(b, 8, b"AVI ") {
            return m("video/x-msvideo");
        }
        return None;
    }
    // ICO: 0 belong 0x00000100, the image count and the first entry's reserved/planes fields
    if be32(b, 0) == Some(0x0000_0100) && le16(b, 4).is_some_and(|n| n > 0) && byte(b, 9) == Some(0) && le16(b, 10).is_some_and(|p| p <= 1) {
        return m("image/vnd.microsoft.icon");
    }
    if at(b, 0, b"icns") {
        return m("image/x-icns");
    }
    if at(b, 0, b"FORM") && (at(b, 8, b"AIFF") || at(b, 8, b"AIFC")) {
        return m("audio/x-aiff");
    }
    if at(b, 0, b"8BPS") {
        return m("image/vnd.adobe.photoshop");
    }
    if at(b, 0, b"%PDF-") {
        return m("application/pdf");
    }
    // archives
    if at(b, 0, b"PK\x03\x04") {
        return m(&zip_mime(b));
    }
    if at(b, 0, b"\x1f\x8b") {
        return m("application/gzip");
    }
    if at(b, 0, b"BZh") {
        return m("application/x-bzip2");
    }
    if at(b, 0, b"7z\xbc\xaf\x27\x1c") {
        return m("application/x-7z-compressed");
    }
    if at(b, 0, b"Rar!\x1a\x07") {
        return m("application/x-rar");
    }
    if at(b, 0, b"StuffIt!") || at(b, 0, b"SIT!") {
        return m("application/x-stuffit");
    }
    if at(b, 7, b"**ACE**") {
        return m("application/x-ace-compressed");
    }
    // ARC: 0 lelong&0x8080ffff 0x0000081a (dynamic LZW) / 0x0000091a (squashed) …
    if le32(b, 0).is_some_and(|v| matches!(v & 0x8080_ffff, 0x0000_081a | 0x0000_091a | 0x0000_021a | 0x0000_031a | 0x0000_041a | 0x0000_061a)) {
        return m("application/x-arc");
    }
    // audio / video
    if at(b, 0, b"ID3") {
        return m("audio/mpeg");
    }
    if at(b, 0, b"OggS") {
        if find(b, 28, 0, b"\x01vorbis").is_some() {
            return m("audio/ogg");
        }
        if find(b, 28, 0, b"\x80theora").is_some() {
            return m("video/ogg");
        }
        if find(b, 28, 0, b"OpusHead").is_some() {
            return m("audio/ogg");
        }
        return m("application/ogg");
    }
    if at(b, 0, b"FLV\x01") {
        return m("video/x-flv");
    }
    if at(b, 0, b"MThd") {
        return m("audio/midi");
    }
    if at(b, 0, b"\x1a\x45\xdf\xa3") {
        if find(b, 4, 4096, b"\x42\x82").is_some_and(|p| at(b, p + 3, b"webm")) {
            return m("video/webm");
        }
        if find(b, 4, 4096, b"\x42\x82").is_some_and(|p| at(b, p + 3, b"matroska")) {
            return m("video/x-matroska");
        }
        return None;
    }
    if at(b, 4, b"ftyp") {
        if let Some(mime) = b.get(8..12).and_then(ftyp_mime) {
            return m(mime);
        }
    }
    if at(b, 4, b"moov") || at(b, 4, b"mdat") || at(b, 4, b"wide") {
        return m("video/quicktime");
    }
    if at(b, 0, b"\x00\x00\x01\xba") || at(b, 0, b"\x00\x00\x01\xb3") {
        return m("video/mpeg");
    }
    if at(b, 0, b"\x30\x26\xb2\x75\x8e\x66\xcf\x11\xa6\xd9\x00\xaa\x00\x62\xce\x6c") {
        return m("video/x-ms-asf");
    }
    if at(b, 0, b".snd") {
        return m("audio/basic");
    }
    if at(b, 0, b".ra\xfd") {
        return m("audio/x-pn-realaudio");
    }
    if at(b, 0, b".RMF") {
        return m("application/vnd.rn-realmedia");
    }
    if at(b, 0, b"fLaC") {
        return m("audio/flac");
    }
    // MPEG audio frame sync without ID3 (layer III)
    if b.len() >= 4 && b[0] == 0xff && (b[1] & 0xe6) == 0xe2 && (b[2] & 0xf0) != 0xf0 {
        return m("audio/mpeg");
    }
    // Targa (images: strength -40, after the other rules)
    if b.len() > 17 {
        let head = u64::from_be_bytes(b[0..8].try_into().unwrap());
        if head & 0x00fe_c400_0000_00c0 == 0
            && b[17] & 0xc0 != 0xc0
            && b[2] > 0
            && b[2] < 34
            && b[17] & 0x0f != 11
            && matches!(b[16], 1 | 8 | 15 | 16 | 24 | 32)
        {
            return m("image/x-tga");
        }
    }
    None
}

/// The local file header names of a zip (the first three, each searched within 6000 bytes of the previous)
fn zip_entry_name(b: &[u8], header: usize) -> Option<&[u8]> {
    let len = le16(b, header + 26)? as usize;
    b.get(header + 30..header + 30 + len)
}

/// `0 string PK\003\004`: OOXML (msooxml), the `mimetype` member formats, else zip
fn zip_mime(b: &[u8]) -> String {
    let msooxml = |name: &[u8]| -> Option<&'static str> {
        Some(if name.starts_with(b"word/") {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        } else if name.starts_with(b"ppt/") {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        } else if name.starts_with(b"xl/") {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        } else if name.starts_with(b"visio/") {
            "application/vnd.ms-visio.drawing.main+xml"
        } else if name.starts_with(b"AppManifest.xaml") {
            "application/x-silverlight-app"
        } else {
            return None;
        })
    };
    let Some(first) = zip_entry_name(b, 0) else { return "application/zip".into() };
    if let Some(mime) = msooxml(first) {
        return mime.into();
    }
    let s = String::from_utf8_lossy(first);
    if s.contains("[Content_Types].xml") || s.contains("_rels/.rels") || s.contains("docProps") {
        // (18.l+49) search/6000 PK\003\004 – the next two members
        let mut from = le32(b, 18).unwrap_or(0) as usize + 49;
        for _ in 0..2 {
            let Some(p) = find(b, from, 6000, b"PK\x03\x04") else { break };
            if let Some(mime) = zip_entry_name(b, p).and_then(msooxml) {
                return mime.into();
            }
            from = p + 26;
        }
        return "application/octet-stream".into();
    }
    // a stored 'mimetype' member first (OpenDocument, EPUB …): its content
    if at(b, 26, b"\x08\0\0\0mimetype") {
        let content = &b[38..b.len().min(38 + 80)];
        let end = content.iter().position(|c| !(c.is_ascii_alphanumeric() || b"/.+-".contains(c))).unwrap_or(content.len());
        let mime = String::from_utf8_lossy(&content[..end]).into_owned();
        if mime.starts_with("application/") {
            return mime;
        }
    }
    "application/zip".into()
}

/// file_ascmagic(): the text rules (TEXTTEST) of the uploadable formats, else text/plain
fn text_magic(b: &[u8]) -> &'static str {
    let s = String::from_utf8_lossy(&b[..b.len().min(8192)]);
    let trimmed = s.trim_start();
    if s.starts_with("<?php") || s.starts_with("<?PHP") {
        return "text/x-php";
    }
    if let Some(line) = s.strip_prefix("#!") {
        let first = line.lines().next().unwrap_or("").trim();
        let cmd = first.split_whitespace().next().unwrap_or("");
        let prog = if cmd.ends_with("/env") { first.split_whitespace().nth(1).unwrap_or("") } else { cmd.rsplit('/').next().unwrap_or("") };
        return match prog {
            "sh" | "bash" | "zsh" | "ksh" | "dash" | "ash" | "csh" | "tcsh" => "text/x-shellscript",
            p if p.starts_with("python") => "text/x-script.python",
            "perl" => "text/x-perl",
            "php" => "text/x-php",
            "ruby" => "text/x-ruby",
            "node" => "application/javascript",
            _ => "text/plain",
        };
    }
    if s.starts_with("{\\rtf") {
        return "text/rtf";
    }
    if s.starts_with("(This file must be converted with BinHex") {
        return "application/mac-binhex40";
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<?xml") {
        if lower.contains("<svg") {
            return "image/svg+xml";
        }
        if lower.contains("<!doctype html") || lower.contains("<html") {
            return "text/html";
        }
        return "text/xml";
    }
    if lower.starts_with("<svg") {
        return "image/svg+xml";
    }
    for tag in ["<!doctype html", "<html", "<head", "<body", "<title", "<script", "<style", "<table", "<a href", "<h1", "<br", "<p>", "<div", "<iframe"] {
        if lower.starts_with(tag) {
            return "text/html";
        }
    }
    if s.lines().any(|l| l.starts_with("#include <") || l.starts_with("#include \"")) {
        return "text/x-c";
    }
    "text/plain"
}
