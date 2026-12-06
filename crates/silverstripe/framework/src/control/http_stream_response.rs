//! `SilverStripe\Control\HTTPStreamResponse` – a response whose body is read from a stream (a
//! file) when it is needed.

use std::io::{Read, Seek, SeekFrom};

use super::http_response::HTTPResponse;

/// A PHP stream resource: readable, seekable when `seekable()` says so
pub trait StreamResource: Read + Seek {
    /// stream_get_meta_data($stream)['seekable']
    fn seekable(&self) -> bool {
        true
    }
}

impl StreamResource for std::fs::File {}
impl StreamResource for std::io::Cursor<Vec<u8>> {}

/// `SilverStripe\Control\HTTPStreamResponse`: a response whose body is read lazily from a stream.
pub struct HTTPStreamResponse {
    response: HTTPResponse,
    stream: Option<Box<dyn StreamResource>>,
    consumed: bool,
}

impl HTTPStreamResponse {
    /// __construct($stream, $contentLength, $statusCode = null, $statusDescription = null)
    pub fn new(stream: Option<Box<dyn StreamResource>>, content_length: Option<u64>, status_code: Option<u16>, status_description: Option<&str>) -> Result<HTTPStreamResponse, String> {
        let response = HTTPResponse::new(None, status_code, status_description, None)?;
        let mut r = HTTPStreamResponse { response, stream: None, consumed: false };
        r.set_stream(stream);
        if let Some(len) = content_length.filter(|l| *l != 0) {
            r.response.add_header("Content-Length", &len.to_string());
        }
        Ok(r)
    }

    /// isSeekable()
    fn is_seekable(&self) -> bool {
        self.stream.as_ref().is_some_and(|s| s.seekable())
    }

    /// getStream()
    pub fn get_stream(&mut self) -> Option<&mut Box<dyn StreamResource>> {
        self.stream.as_mut()
    }

    /// setStream($stream): the saved body is dropped
    pub fn set_stream(&mut self, stream: Option<Box<dyn StreamResource>>) -> &mut Self {
        self.response.set_body(None);
        self.stream = stream;
        self
    }

    /// getSavedBody()
    pub fn get_saved_body(&self) -> Option<&str> {
        self.response.get_body()
    }

    /// getBody(): the saved body, or the stream's contents (saved when the stream can't be
    /// rewound). PHP strings are bytes: invalid UTF-8 is replaced.
    pub fn get_body(&mut self) -> Result<Option<String>, String> {
        if let Some(body) = self.get_saved_body() {
            return Ok(Some(body.to_string()));
        }
        let seekable = self.is_seekable();
        let body = self.consume_stream(|stream| {
            let mut bytes = vec![];
            let _ = stream.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })?;
        if let Some(b) = &body {
            if !seekable {
                self.response.set_body(Some(b));
            }
        }
        Ok(body)
    }

    /// consumeStream($callback): BadMethodCallException for a consumed unseekable stream
    fn consume_stream<R>(&mut self, callback: impl FnOnce(&mut dyn StreamResource) -> R) -> Result<Option<R>, String> {
        let seekable = self.is_seekable();
        let consumed = self.consumed;
        let Some(stream) = self.stream.as_mut() else { return Ok(None) };
        if consumed {
            if !seekable {
                return Err("Unseekable stream has already been consumed".into());
            }
            let _ = stream.seek(SeekFrom::Start(0));
        }
        self.consumed = true;
        Ok(Some(callback(stream.as_mut())))
    }

    /// The response with its body read (outputBody())
    pub fn into_response(mut self) -> Result<HTTPResponse, String> {
        let body = self.get_body()?;
        self.response.set_body(body.as_deref());
        Ok(self.response)
    }

    /// The HTTPResponse part (headers, status)
    pub fn response(&mut self) -> &mut HTTPResponse {
        &mut self.response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_rewinds() {
        let mut r = HTTPStreamResponse::new(Some(Box::new(std::io::Cursor::new(b"abc".to_vec()))), Some(3), None, None).unwrap();
        assert_eq!(r.get_body().unwrap().as_deref(), Some("abc"));
        assert_eq!(r.get_saved_body(), None);
        assert_eq!(r.get_body().unwrap().as_deref(), Some("abc"));
        assert_eq!(r.response().get_header("content-length"), Some("3"));
    }
}
