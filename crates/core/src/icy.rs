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
//!
//! [`IcyParser`] is "sans-IO": it only transforms bytes you give it, so blocking code
//! (the TUI, via [`IcyReader`]) and async code (a server) can both use it.

use std::io::{self, Read};

pub struct IcyParser {
    metaint: usize,
    state: State,
}

enum State {
    /// Passing audio through; `left` bytes until the next metadata block.
    Audio { left: usize },
    /// The next byte is the metadata length.
    MetaLength,
    /// Collecting a metadata block.
    Meta { left: usize, bytes: Vec<u8> },
}

impl IcyParser {
    pub fn new(metaint: usize) -> Self {
        Self { metaint, state: State::Audio { left: metaint } }
    }

    /// Feeds raw stream bytes. Audio bytes are appended to `audio`. Returns the newest
    /// title if a metadata block with a non-empty title finished in this input.
    pub fn push(&mut self, mut input: &[u8], audio: &mut Vec<u8>) -> Option<String> {
        let mut title = None;
        while !input.is_empty() {
            match &mut self.state {
                State::Audio { left } => {
                    let n = (*left).min(input.len());
                    audio.extend_from_slice(&input[..n]);
                    input = &input[n..];
                    *left -= n;
                    if *left == 0 {
                        self.state = State::MetaLength;
                    }
                }
                State::MetaLength => {
                    let len = usize::from(input[0]) * 16;
                    input = &input[1..];
                    self.state = if len == 0 {
                        State::Audio { left: self.metaint }
                    } else {
                        State::Meta { left: len, bytes: Vec::with_capacity(len) }
                    };
                }
                State::Meta { left, bytes } => {
                    let n = (*left).min(input.len());
                    bytes.extend_from_slice(&input[..n]);
                    input = &input[n..];
                    *left -= n;
                    if *left == 0 {
                        if let Some(found) = parse_stream_title(bytes) {
                            title = Some(found);
                        }
                        self.state = State::Audio { left: self.metaint };
                    }
                }
            }
        }
        title
    }
}

/// Extracts `StreamTitle` from a metadata block. `None` when missing or empty.
pub fn parse_stream_title(block: &[u8]) -> Option<String> {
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

/// Wraps a raw ICY stream and reads only its audio bytes. `on_title` is called with
/// each new title as metadata blocks go by.
pub struct IcyReader<R, F> {
    inner: R,
    parser: IcyParser,
    raw: Vec<u8>,
    audio: Vec<u8>,
    pos: usize,
    on_title: F,
}

impl<R: Read, F: FnMut(String)> IcyReader<R, F> {
    pub fn new(inner: R, metaint: usize, on_title: F) -> Self {
        Self {
            inner,
            parser: IcyParser::new(metaint),
            raw: vec![0; 16 * 1024],
            audio: Vec::with_capacity(16 * 1024),
            pos: 0,
            on_title,
        }
    }
}

impl<R: Read, F: FnMut(String)> Read for IcyReader<R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // Refill until we have audio: one raw read may contain only metadata.
        while self.pos == self.audio.len() {
            self.audio.clear();
            self.pos = 0;
            let n = self.inner.read(&mut self.raw)?;
            if n == 0 {
                return Ok(0);
            }
            if let Some(title) = self.parser.push(&self.raw[..n], &mut self.audio) {
                (self.on_title)(title);
            }
        }
        let n = buf.len().min(self.audio.len() - self.pos);
        buf[..n].copy_from_slice(&self.audio[self.pos..self.pos + n]);
        self.pos += n;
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

    #[test]
    fn splits_audio_and_metadata_in_one_push() {
        let mut parser = IcyParser::new(4);
        let mut audio = Vec::new();
        let title = parser.push(&sample_stream("Artist - Song"), &mut audio);
        assert_eq!(audio, b"abcdefghij");
        assert_eq!(title.as_deref(), Some("Artist - Song"));
    }

    #[test]
    fn handles_byte_by_byte_input() {
        let mut parser = IcyParser::new(4);
        let mut audio = Vec::new();
        let mut titles = Vec::new();
        for byte in sample_stream("Artist - Song") {
            titles.extend(parser.push(&[byte], &mut audio));
        }
        assert_eq!(audio, b"abcdefghij");
        assert_eq!(titles, vec!["Artist - Song".to_string()]);
    }

    #[test]
    fn reader_yields_only_audio() {
        let mut titles = Vec::new();
        let mut reader = IcyReader::new(io::Cursor::new(sample_stream("X")), 4, |t| titles.push(t));
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        drop(reader);
        assert_eq!(out, b"abcdefghij");
        assert_eq!(titles, vec!["X".to_string()]);
    }
}
