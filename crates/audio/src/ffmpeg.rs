//! Decoding with an `ffmpeg` child process, for formats symphonia can't handle
//! (AAC+/HE-AAC, HLS, Opus, FLV). When people don't have ffmpeg, the app downloads it
//! (see [`crate::download`]).
//!
//! For normal streams we still do the HTTP ourselves and pipe the bytes in, so ICY song
//! titles keep working. HLS playlists are handed to ffmpeg as a URL.

use std::env;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use termamp_core::USER_AGENT;

use crate::PcmFormat;

/// ffmpeg always gives us this, whatever the station sends.
pub const OUTPUT: PcmFormat = PcmFormat { sample_rate: 48_000, channels: 2 };

/// About 0.1 s of output per chunk.
const CHUNK_BYTES: usize = (OUTPUT.sample_rate as usize / 10) * OUTPUT.channels as usize * 4;

/// The program's file.
pub const NAME: &str = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

/// Finds `ffmpeg` on the PATH, or in Homebrew's folders (a terminal started from
/// a GUI launcher may not have them on its PATH).
pub fn find() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH").map(|p| env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(target_os = "macos") {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.into_iter().map(|dir| dir.join(NAME)).find(|path| path.is_file())
}

/// This computer's trusted certificate authorities, in one file: where macOS keeps
/// them, then the usual places on Linux.
fn system_certificates() -> Option<&'static Path> {
    [
        "/etc/ssl/cert.pem",                  // macOS, Alpine
        "/etc/ssl/certs/ca-certificates.crt", // Debian, Ubuntu, Arch
        "/etc/pki/tls/certs/ca-bundle.crt",   // Fedora, RHEL
        "/etc/ssl/ca-bundle.pem",             // openSUSE
    ]
    .into_iter()
    .map(Path::new)
    .find(|path| path.is_file())
}

/// Where to get ffmpeg on a computer [`crate::download`] has no build for.
pub const DOWNLOAD_PAGE: &str = "https://ffmpeg.org/download.html";

pub enum Input {
    /// Audio bytes we fetched ourselves (ICY metadata already removed).
    Stream(Box<dyn Read + Send>),
    /// A URL for ffmpeg to fetch, e.g. an HLS playlist.
    Url(String),
}

/// Kills an ffmpeg process from another thread, e.g. when the user switches station
/// while the decoder thread is waiting for data.
#[derive(Clone)]
pub struct Killer(Arc<Mutex<Child>>);

impl Killer {
    pub fn kill(&self) {
        if let Ok(mut child) = self.0.lock() {
            let _ = child.kill();
        }
    }
}

pub struct FfmpegDecoder {
    child: Arc<Mutex<Child>>,
    stdout: ChildStdout,
    bytes: Vec<u8>,
    log: Arc<Mutex<Log>>,
    stderr_thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Log {
    /// ffmpeg's description of the input, e.g. `"aac (HE-AAC), 44100 Hz, stereo, fltp"`.
    input: Option<String>,
    /// From the stream's own metadata (Ogg streams carry titles this way, not as ICY).
    title: Option<String>,
    artist: Option<String>,
    title_changed: bool,
    last_line: Option<String>,
}

impl FfmpegDecoder {
    /// Starts ffmpeg on `input`. It answers with raw samples in the [`OUTPUT`] format.
    pub fn spawn(ffmpeg: &Path, input: Input) -> Result<Self> {
        let mut command = Command::new(ffmpeg);
        // `info` level so we can read the input format; `-nostats` drops the progress line.
        command.args(["-hide_banner", "-nostats", "-loglevel", "info"]);
        let mut feed = None;
        match input {
            Input::Url(url) => {
                // -rw_timeout (µs): give up when the server goes quiet, instead of waiting forever.
                command.args(["-user_agent", USER_AGENT, "-rw_timeout", "15000000", "-i", &url]).stdin(Stdio::null());
            }
            Input::Stream(reader) => {
                command.args(["-i", "pipe:0"]).stdin(Stdio::piped());
                feed = Some(reader);
            }
        }
        // Out: no video, 32-bit float samples, OUTPUT's channels and rate, to stdout.
        let rate = OUTPUT.sample_rate.to_string();
        let channels = OUTPUT.channels.to_string();
        command
            .args(["-vn", "-f", "f32le", "-ac", &channels, "-ar", &rate, "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Windows would open a terminal for it behind the desktop app, which has none.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
        // Since version 9, ffmpeg checks the certificate of every https address. The
        // ffmpeg the app downloads has OpenSSL built in, which looks for the trusted
        // certificates in a folder of the computer it was built on. Point it at this
        // computer's list instead (OpenSSL reads SSL_CERT_FILE).
        if env::var_os("SSL_CERT_FILE").is_none()
            && let Some(certificates) = system_certificates()
        {
            command.env("SSL_CERT_FILE", certificates);
        }
        let mut child = command.spawn().with_context(|| format!("could not start {}", ffmpeg.display()))?;

        if let (Some(reader), Some(stdin)) = (feed, child.stdin.take()) {
            feed_in_background(reader, stdin);
        }
        let log = Arc::new(Mutex::new(Log::default()));
        let stderr = child.stderr.take().context("ffmpeg has no stderr")?;
        let stderr_thread = read_log_in_background(stderr, Arc::clone(&log));
        let stdout = child.stdout.take().context("ffmpeg has no stdout")?;
        Ok(Self {
            child: Arc::new(Mutex::new(child)),
            stdout,
            bytes: vec![0; CHUNK_BYTES],
            log,
            stderr_thread: Some(stderr_thread),
        })
    }

    pub fn killer(&self) -> Killer {
        Killer(Arc::clone(&self.child))
    }

    /// What ffmpeg says the input is, once it has looked at it.
    pub fn input_description(&self) -> Option<String> {
        self.log.lock().unwrap().input.clone()
    }

    /// The song title from the stream's own metadata, when it changed since the last call.
    pub fn take_title(&self) -> Option<String> {
        let mut log = self.log.lock().unwrap();
        if !std::mem::take(&mut log.title_changed) {
            return None;
        }
        match (&log.artist, &log.title) {
            (Some(artist), Some(title)) => Some(format!("{artist} - {title}")),
            (None, Some(title)) => Some(title.clone()),
            _ => None,
        }
    }

    /// Decodes the next chunk (always [`OUTPUT`] format). `Ok(None)` means the stream ended.
    pub fn next_chunk(&mut self) -> Result<Option<Vec<f32>>> {
        // Fill the buffer: ffmpeg writes in bits, and a pipe hands them over as they come.
        let mut filled = 0;
        while filled < self.bytes.len() {
            match self.stdout.read(&mut self.bytes[filled..]) {
                Ok(0) => break, // ffmpeg closed its output: it's done
                Ok(n) => filled += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error).context("could not read from ffmpeg"),
            }
        }
        if filled == 0 {
            // Not `wait`: it would keep the lock until ffmpeg quits, and `kill` needs it.
            let status = loop {
                let quit = self.child.lock().unwrap().try_wait().context("ffmpeg vanished")?;
                if let Some(status) = quit {
                    break status;
                }
                thread::sleep(Duration::from_millis(20));
            };
            if status.success() {
                return Ok(None);
            }
            let last = self.log.lock().unwrap().last_line.clone().unwrap_or_default();
            bail!("ffmpeg stopped ({status}): {last}");
        }
        // Every 4 bytes are one sample. A partial sample at the end is dropped.
        let (whole, _partial) = self.bytes[..filled].as_chunks::<4>();
        Ok(Some(whole.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()))
    }
}

/// Copies the stream into ffmpeg on a thread of its own. It ends when the stream ends
/// or ffmpeg exits (broken pipe). Nobody waits for it: it may be waiting on the network,
/// and the read timeout ends it soon enough.
fn feed_in_background(mut reader: Box<dyn Read + Send>, mut stdin: ChildStdin) {
    thread::spawn(move || {
        let _ = io::copy(&mut reader, &mut stdin);
    });
}

/// Reads what ffmpeg says, line by line, into `log`, on a thread of its own.
fn read_log_in_background(stderr: ChildStderr, log: Arc<Mutex<Log>>) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            log.lock().unwrap().read_line(line);
        }
    })
}

impl Log {
    fn read_line(&mut self, line: String) {
        if self.input.is_none()
            && let Some((_, description)) = line.split_once("Audio: ")
        {
            self.input = Some(description.trim().to_string());
        }
        // Metadata lines look like `      title           : Song name`.
        if let Some((key, value)) = line.split_once(" : ") {
            let value = value.trim();
            let slot = match key.trim().to_ascii_lowercase().as_str() {
                "title" | "streamtitle" => Some(&mut self.title),
                "artist" => Some(&mut self.artist),
                _ => None,
            };
            if let Some(slot) = slot
                && !value.is_empty()
                && slot.as_deref() != Some(value)
            {
                *slot = Some(value.to_string());
                self.title_changed = true;
            }
        }
        self.last_line = Some(line);
    }
}

/// `"aac (HE-AACv2) ([15][0][0][0] / 0x000F), 48000 Hz, stereo, fltp"` → `"HE-AACv2 · 48 kHz · stereo"`.
pub fn pretty_input(description: &str) -> String {
    let mut parts = description.split(", ");
    let codec_part = parts.next().unwrap_or_default();
    let (codec, profile) = match codec_part.split_once(" (") {
        Some((codec, rest)) => (codec, rest.split(')').next().unwrap_or_default()),
        None => (codec_part, ""),
    };
    let name = if profile.starts_with("HE-AAC") { profile.to_string() } else { codec.to_ascii_uppercase() };
    let mut pretty = vec![name];
    for part in parts {
        if let Some(hz) = part.strip_suffix(" Hz").and_then(|hz| hz.parse::<u32>().ok()) {
            pretty.push(crate::pretty_rate(hz));
        } else if matches!(part, "mono" | "stereo") {
            pretty.push(part.to_string());
        }
    }
    pretty.join(" · ")
}

impl Drop for FfmpegDecoder {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prettifies_ffmpeg_descriptions() {
        assert_eq!(
            pretty_input("aac (HE-AACv2) ([15][0][0][0] / 0x000F), 48000 Hz, stereo, fltp, start 1.0"),
            "HE-AACv2 · 48 kHz · stereo"
        );
        assert_eq!(pretty_input("mp3 (mp3float), 44100 Hz, stereo, fltp, 128 kb/s"), "MP3 · 44.1 kHz · stereo");
        assert_eq!(pretty_input("opus, 48000 Hz, mono, fltp"), "OPUS · 48 kHz · mono");
    }

    /// Between closing its sound and quitting, ffmpeg can still wait on the network.
    /// Stopping the station then mustn't wait with it: the app would freeze.
    #[test]
    #[cfg(unix)]
    fn can_be_stopped_while_it_quits() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;
        use std::time::Instant;

        let folder = env::temp_dir().join(format!("termamp-quits-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let slow = folder.join("ffmpeg");
        fs::write(&slow, "#!/bin/sh\nexec 1>&-\nexec sleep 5\n").unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();

        let mut decoder = FfmpegDecoder::spawn(&slow, Input::Url(String::new())).unwrap();
        let killer = decoder.killer();
        let playing = thread::spawn(move || decoder.next_chunk().is_err());
        thread::sleep(Duration::from_millis(300)); // it's waiting for ffmpeg to quit
        let started = Instant::now();
        killer.kill();
        assert!(started.elapsed() < Duration::from_secs(1), "waited {:?}", started.elapsed());
        assert!(playing.join().unwrap(), "stopped, not ended");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn finds_the_system_certificates() {
        if cfg!(target_os = "macos") {
            assert_eq!(system_certificates(), Some(Path::new("/etc/ssl/cert.pem")));
        }
    }

    #[test]
    fn reads_titles_from_metadata() {
        let mut log = Log::default();
        log.read_line("    Metadata:".into());
        log.read_line("      ENCODER         : butt 1.47.0".into());
        assert!(!log.title_changed);
        log.read_line("      TITLE           : Song".into());
        log.read_line("      ARTIST          : Band".into());
        assert!(log.title_changed);
        assert_eq!(log.title.as_deref(), Some("Song"));
        assert_eq!(log.artist.as_deref(), Some("Band"));
    }
}
