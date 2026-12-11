//! ICY ("Shoutcast/Icecast") in-band metadata: the "now playing" title.
//!
//! A client that sends `Icy-MetaData: 1` may get back an `icy-metaint: N` header.
//! The server then inserts a metadata block after every N audio bytes:
//!
//! ```text
//! [N audio bytes][len][len × 16 bytes of text][N audio bytes][len][...]...
//! ```
//!
//! `len` is one byte; 0 means "no change". The text looks like
//! `StreamTitle='Artist - Song';StreamUrl='';` padded with zero bytes.

use std::io::{self, Read};

/// Extracts `StreamTitle` from a metadata block. `None` when missing or empty.
fn parse_stream_title(block: &[u8]) -> Option<String> {
    const KEY: &str = "StreamTitle='";
    let text = decode_text(block);
    let start = text.find(KEY)? + KEY.len();
    let rest = &text[start..];
    let end = rest.find("';").unwrap_or_else(|| rest.trim_end_matches(['\0', '\'']).len());
    let title = rest[..end].trim();
    (!title.is_empty()).then(|| title.to_string())
}

/// Most stations send UTF-8, older ones Latin-1. Try UTF-8 first.
fn decode_text(bytes: &[u8]) -> String {
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let bytes = &bytes[..end];
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// Reads only the audio of a stream that carries titles. `on_title` is called with each
/// title as it goes by.
pub struct IcyReader<R, F> {
    inner: R,
    metaint: usize,
    /// Bytes of audio before the next metadata block.
    left: usize,
    on_title: F,
}

impl<R: Read, F: FnMut(String)> IcyReader<R, F> {
    pub fn new(inner: R, metaint: usize, on_title: F) -> Self {
        Self { inner, metaint, left: metaint, on_title }
    }
}

impl<R: Read, F: FnMut(String)> Read for IcyReader<R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            let mut len = [0];
            if self.inner.read(&mut len)? == 0 {
                return Ok(0); // the stream ended
            }
            let mut block = vec![0; usize::from(len[0]) * 16];
            self.inner.read_exact(&mut block)?;
            if let Some(title) = parse_stream_title(&block) {
                (self.on_title)(title);
            }
            self.left = self.metaint;
        }
        let room = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..room])?;
        self.left -= n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds `audio_a + metadata block + audio_b + empty block + audio_c` with metaint 4.
    fn sample_stream(title: &str) -> Vec<u8> {
        let mut meta = format!("StreamTitle='{title}';").into_bytes();
        meta.resize(meta.len().div_ceil(16) * 16, 0);
        let mut stream = b"abcd".to_vec();
        stream.push((meta.len() / 16) as u8);
        stream.extend_from_slice(&meta);
        stream.extend_from_slice(b"efgh");
        stream.push(0);
        stream.extend_from_slice(b"ij");
        stream
    }

    #[test]
    fn parses_titles() {
        assert_eq!(parse_stream_title(b"StreamTitle='A - B';StreamUrl='';\0\0"), Some("A - B".into()));
        assert_eq!(parse_stream_title(b"StreamTitle='Guns N' Roses - X';"), Some("Guns N' Roses - X".into()));
        assert_eq!(parse_stream_title(b"StreamTitle='';"), None);
        assert_eq!(parse_stream_title(b"StreamUrl='x';"), None);
        // Latin-1 "Café"
        assert_eq!(parse_stream_title(b"StreamTitle='Caf\xe9';"), Some("Café".into()));
    }

    /// A connection that gives one byte at a time.
    struct Slow(io::Cursor<Vec<u8>>);

    impl Read for Slow {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let room = buf.len().min(1);
            self.0.read(&mut buf[..room])
        }
    }

    /// What's read from a stream: its audio and titles.
    fn read_all(stream: impl Read) -> (Vec<u8>, Vec<String>) {
        let (mut audio, mut titles) = (Vec::new(), Vec::new());
        IcyReader::new(stream, 4, |title| titles.push(title)).read_to_end(&mut audio).unwrap();
        (audio, titles)
    }

    #[test]
    fn splits_audio_and_titles() {
        let expected = (b"abcdefghij".to_vec(), vec!["Artist - Song".to_string()]);
        let stream = io::Cursor::new(sample_stream("Artist - Song"));
        assert_eq!(read_all(stream.clone()), expected);
        assert_eq!(read_all(Slow(stream)), expected, "a byte at a time");
    }
}
