//! AAC streams, as symphonia needs them.
//!
//! An AAC stream is a row of frames, each with a small header (called ADTS) that says how
//! long the frame is. Two things trip symphonia up:
//! - Many stations mark their frames as MPEG-2 instead of MPEG-4. The sound inside is the
//!   same, but symphonia only looks for MPEG-4's mark, and never finds a frame.
//! - We join a live stream in the middle of a frame, where the sound can look like a header.
//!
//! [`AdtsReader`] starts at the first whole frame, and marks them all as MPEG-4.

use std::io::{self, Read};

/// The part of a header we read: the mark, the kind of sound, and the frame's length.
const HEADER: usize = 6;
/// No frame in this much: it isn't AAC, whatever the station says. A frame is 8 KB at most.
const LOOK_FOR: usize = 20 * 1024;

pub struct AdtsReader<R> {
    inner: R,
    /// Read from `inner`, not handed on yet.
    buffer: Vec<u8>,
    /// How much of `buffer` can be handed on.
    ready: usize,
    /// Whether it's AAC, once that's known. If not, it's handed on as it is.
    aac: Option<bool>,
}

impl<R: Read> AdtsReader<R> {
    pub fn new(inner: R) -> Self {
        Self { inner, buffer: Vec::new(), ready: 0, aac: None }
    }

    /// Reads until there are `wanted` bytes in the buffer. False if the stream ended first.
    fn fill(&mut self, wanted: usize) -> io::Result<bool> {
        let mut bytes = [0; 4096];
        while self.buffer.len() < wanted {
            match self.inner.read(&mut bytes)? {
                0 => return Ok(false),
                n => self.buffer.extend_from_slice(&bytes[..n]),
            }
        }
        Ok(true)
    }

    /// Gets the next frame ready, dropping what's before it.
    fn next_frame(&mut self) -> io::Result<()> {
        let mut at = 0;
        while self.aac != Some(false) && self.fill(at + HEADER)? {
            // A real header has another one like it right after its frame.
            if let Some(length) = frame_length(&self.buffer[at..]) {
                let next = at + length;
                if !self.fill(next + 3)? || same_mark(&self.buffer[at..], &self.buffer[next..]) {
                    self.buffer.drain(..at);
                    self.buffer[1] &= !0x08; // MPEG-4
                    self.ready = length.min(self.buffer.len());
                    self.aac = Some(true);
                    return Ok(());
                }
            }
            at += 1;
            if at == LOOK_FOR && self.aac.is_none() {
                self.aac = Some(false);
            }
        }
        if self.buffer.is_empty() {
            self.fill(1)?;
        }
        self.ready = self.buffer.len();
        Ok(())
    }
}

impl<R: Read> Read for AdtsReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.ready == 0 {
            self.next_frame()?;
        }
        let n = self.ready.min(buf.len());
        buf[..n].copy_from_slice(&self.buffer[..n]);
        self.buffer.drain(..n);
        self.ready -= n;
        Ok(n)
    }
}

/// The length of the frame that starts here, its header included. None if none does.
fn frame_length(bytes: &[u8]) -> Option<usize> {
    let mark = bytes[0] == 0xff && bytes[1] | 0x08 == 0xf9;
    let length = usize::from(bytes[3] & 0x03) << 11 | usize::from(bytes[4]) << 3 | usize::from(bytes[5]) >> 5;
    (mark && length > HEADER).then_some(length)
}

/// Two headers with the same mark and the same kind of sound.
fn same_mark(a: &[u8], b: &[u8]) -> bool {
    a[..2] == b[..2] && a[2] & 0xfc == b[2] & 0xfc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::NativeDecoder;

    /// A frame of silence, in stereo at 44.1 kHz.
    const SILENCE: [u8; 9] = [0x21, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
    const MPEG4: u8 = 0xf1;
    const MPEG2: u8 = 0xf9;

    fn frame(mark: u8, sound: &[u8]) -> Vec<u8> {
        let length = (7 + sound.len()) as u8;
        [&[0xff, mark, 0x50, 0x80, length >> 3, length << 5 | 0x1f, 0xfc], sound].concat()
    }

    fn read(stream: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        AdtsReader::new(stream).read_to_end(&mut out).unwrap();
        out
    }

    /// How many pieces of sound come out of a stream.
    fn plays(stream: Vec<u8>) -> usize {
        let mut decoder = NativeDecoder::new(Box::new(io::Cursor::new(stream)), Some("aac")).unwrap();
        std::iter::from_fn(|| decoder.next_chunk().unwrap()).count()
    }

    #[test]
    fn plays_aac_marked_as_mpeg_2() {
        assert_eq!(plays(frame(MPEG4, &SILENCE).repeat(20)), 20);
        assert_eq!(plays(frame(MPEG2, &SILENCE).repeat(20)), 20);
        assert_eq!(read(&frame(MPEG2, &SILENCE).repeat(3)), frame(MPEG4, &SILENCE).repeat(3));
    }

    #[test]
    fn starts_at_the_first_whole_frame() {
        // The end of a frame, with sound that looks like a header.
        let mut stream = [&[0x12, 0xff, MPEG4, 0x50, 0x80, 0x02, 0x1f, 0xfc], &SILENCE[..]].concat();
        stream.extend(frame(MPEG2, &SILENCE).repeat(20));
        assert_eq!(plays(stream.clone()), 20);
        assert_eq!(read(&stream), frame(MPEG4, &SILENCE).repeat(20));
    }

    #[test]
    fn hands_on_whatever_isnt_aac() {
        let other: Vec<u8> = (0..50_000_u32).map(|n| (n * 7 % 251) as u8).collect();
        assert_eq!(read(&other), other);
        assert_eq!(read(&other[..100]), other[..100]);
        assert!(read(&[]).is_empty());
    }
}
