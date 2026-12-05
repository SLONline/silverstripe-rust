//! `SilverStripe\Assets\Util` – stream helpers.

use std::io::{Seek, SeekFrom};

/// rewindStream(): back to the start, if the stream is not there and can seek
pub fn rewind_stream<S: Seek>(resource: &mut S) -> std::io::Result<()> {
    if resource.stream_position()? != 0 {
        resource.seek(SeekFrom::Start(0))?;
    }
    Ok(())
}

/// isSeekableStream(): whether the stream can seek (a Rust stream that implements Seek always can)
pub fn is_seekable_stream<S: Seek>(resource: &mut S) -> bool {
    resource.stream_position().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn rewind() {
        let mut c = std::io::Cursor::new(b"abc".to_vec());
        let mut b = [0u8; 2];
        c.read_exact(&mut b).unwrap();
        assert!(is_seekable_stream(&mut c));
        rewind_stream(&mut c).unwrap();
        assert_eq!(c.position(), 0);
    }
}
