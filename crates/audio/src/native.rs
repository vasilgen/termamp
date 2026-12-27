//! Pure-Rust decoding with symphonia.
//!
//! We drive symphonia ourselves instead of using rodio's decoder, because rodio's
//! stops at the first stream reset. Live Ogg streams send fresh headers at every song
//! ("chained Ogg"), so a reset has to start a new decoder and carry on.

use std::fmt;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader, Packet};
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadOnlySource};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::PcmFormat;
use crate::adts::AdtsReader;

/// Give up when this much input goes by without producing any audio. A live stream
/// never ends, so without this an unrecognised or undecodable stream would keep
/// symphonia scanning forever. 256 KB is far more than any single audio frame.
const MAX_BYTES_WITHOUT_AUDIO: u64 = 256 * 1024;

/// symphonia can't decode this stream (as opposed to a network problem): ffmpeg might.
#[derive(Debug)]
pub struct Unsupported(pub String);

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported format ({})", self.0)
    }
}

impl std::error::Error for Unsupported {}

pub struct NativeDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    bytes_since_audio: Arc<AtomicU64>,
    /// Some audio has come out.
    works: bool,
    /// symphonia's short codec name, e.g. `"mp3"` or `"aac"`.
    pub codec: &'static str,
}

impl NativeDecoder {
    /// `hint` is a file extension such as `"mp3"` or `"aac"`, from
    /// `termamp_core::media::codec_hint`. It saves symphonia from guessing.
    pub fn new(reader: Box<dyn Read + Send>, hint: Option<&str>) -> Result<Self> {
        let bytes_since_audio = Arc::new(AtomicU64::new(0));
        let reader = SyncReader { inner: Mutex::new(reader), bytes_since_audio: Arc::clone(&bytes_since_audio) };
        let source: Box<dyn MediaSource> = match hint {
            Some("aac") | None => Box::new(ReadOnlySource::new(AdtsReader::new(reader))),
            _ => Box::new(ReadOnlySource::new(reader)),
        };
        let stream = MediaSourceStream::new(source, Default::default());
        let mut format_hint = Hint::new();
        if let Some(extension) = hint {
            format_hint.with_extension(extension);
        }
        let probed = symphonia::default::get_probe()
            .format(&format_hint, stream, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|error| match error {
                // A real network problem, not a format symphonia doesn't know.
                Error::IoError(error)
                    if !matches!(error.kind(), io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof) =>
                {
                    anyhow!(error).context("could not read the stream")
                }
                other => anyhow!(Unsupported(other.to_string())),
            })?;
        let format = probed.format;
        let (track_id, decoder, codec) = open_track(format.as_ref())?;
        Ok(Self { format, decoder, track_id, bytes_since_audio, works: false, codec })
    }

    /// Decodes the next chunk of audio: interleaved samples (left, right, left, right…
    /// for stereo). `Ok(None)` means the stream ended.
    pub fn next_chunk(&mut self) -> Result<Option<(PcmFormat, Vec<f32>)>> {
        loop {
            let Some(packet) = self.next_packet()? else { return Ok(None) };
            if packet.track_id() != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                // Nothing has come out yet: it's the format.
                Err(Error::Unsupported(what)) if !self.works => return Err(anyhow!(Unsupported(what.into()))),
                // One damaged packet: skip it, the next one is likely fine.
                Err(Error::DecodeError(_) | Error::Unsupported(_)) => continue,
                Err(error) => return Err(anyhow!(error).context("could not decode the stream")),
            };
            if decoded.frames() == 0 {
                continue;
            }
            let spec = *decoded.spec();
            let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            samples.copy_interleaved_ref(decoded);
            self.bytes_since_audio.store(0, Ordering::Relaxed);
            self.works = true;
            let format = PcmFormat { sample_rate: spec.rate, channels: spec.channels.count() as u16 };
            return Ok(Some((format, samples.samples().to_vec())));
        }
    }

    /// The next packet of the stream. When the stream starts over with new headers,
    /// starts a new decoder for it and carries on. `Ok(None)` means the stream ended.
    fn next_packet(&mut self) -> Result<Option<Packet>> {
        loop {
            match self.format.next_packet() {
                Ok(packet) => return Ok(Some(packet)),
                Err(Error::ResetRequired) => {
                    (self.track_id, self.decoder, self.codec) = open_track(self.format.as_ref())?;
                }
                Err(Error::IoError(error)) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(error) => return Err(anyhow!(error).context("could not read the stream")),
            }
        }
    }
}

/// Finds the stream's audio track and a decoder for it: the track's id, the decoder,
/// and the codec's short name.
fn open_track(format: &dyn FormatReader) -> Result<(u32, Box<dyn Decoder>, &'static str)> {
    let is_audio = |codec| codec != CODEC_TYPE_NULL;
    let track = format
        .default_track()
        .filter(|track| is_audio(track.codec_params.codec))
        .or_else(|| format.tracks().iter().find(|track| is_audio(track.codec_params.codec)))
        .ok_or_else(|| anyhow!(Unsupported("no audio track".into())))?;
    let codecs = symphonia::default::get_codecs();
    let decoder = codecs
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|error| anyhow!(Unsupported(format!("no decoder for this codec: {error}"))))?;
    let codec = codecs.get_codec(track.codec_params.codec).map_or("?", |codec| codec.short_name);
    Ok((track.id, decoder, codec))
}

/// The network body as symphonia sees it.
///
/// symphonia wants a `Sync` source. A network body is only `Send`; the mutex makes it
/// `Sync`, and `get_mut` means it's never actually locked. It also enforces
/// [`MAX_BYTES_WITHOUT_AUDIO`].
struct SyncReader {
    inner: Mutex<Box<dyn Read + Send>>,
    bytes_since_audio: Arc<AtomicU64>,
}

impl Read for SyncReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.get_mut().map_err(|_| io::Error::other("reader poisoned"))?.read(buf)?;
        let total = self.bytes_since_audio.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
        if total > MAX_BYTES_WITHOUT_AUDIO {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("no playable audio in {} KB of stream", MAX_BYTES_WITHOUT_AUDIO / 1024),
            ));
        }
        Ok(n)
    }
}
