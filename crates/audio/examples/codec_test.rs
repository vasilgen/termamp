//! Phase 0: which popular stations play with which decoder?
//!
//! Test matrix, no sound (popular stations grouped by codec):
//!     cargo run --release -p radio-audio --example codec_test
//! Listen to one station:
//!     cargo run --release -p radio-audio --example codec_test -- --play "station name" [--ffmpeg] [--seconds 20] [--volume 0.6]

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use radio_audio::ffmpeg::{self, FfmpegDecoder, Input};
use radio_audio::native::NativeDecoder;
use radio_core::api::{self, Query};
use radio_core::icy::IcyReader;
use radio_core::stream::{self, OpenStream, Opened};
use radio_core::{Station, media};

const PER_CATEGORY: usize = 5;
const AUDIO_SECONDS: f64 = 8.0;
const WALL_LIMIT: Duration = Duration::from_secs(25);
const WORKERS: usize = 8;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--play") {
        let query = args.get(i + 1).context("--play needs a station name")?;
        let use_ffmpeg = args.iter().any(|a| a == "--ffmpeg");
        let seconds =
            args.iter().position(|a| a == "--seconds").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(20);
        let volume =
            args.iter().position(|a| a == "--volume").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(0.6);
        return play(query, use_ffmpeg, Duration::from_secs(seconds), volume);
    }
    matrix()
}

// ---------------------------------------------------------------------------------------
// Test matrix

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Method {
    Native,
    Ffmpeg,
}

#[derive(Default)]
struct Outcome {
    ok: bool,
    /// Played, but only the HE-AAC core layer: half sample rate, no treble.
    muffled: bool,
    format: String,
    seconds: f64,
    first_audio: Option<Duration>,
    title: Option<String>,
    notes: Vec<String>,
    error: Option<String>,
}

fn category(station: &Station) -> &'static str {
    if station.is_hls() {
        return "HLS";
    }
    match station.codec.as_str() {
        "MP3" => "MP3",
        "AAC" => "AAC",
        "AAC+" => "AAC+",
        "OGG" => "OGG",
        "" | "UNKNOWN" => "UNKNOWN",
        _ => "OTHER",
    }
}

fn matrix() -> Result<()> {
    let ffmpeg_path = ffmpeg::find();
    eprintln!("ffmpeg: {}", ffmpeg_path.as_deref().map_or("not found".into(), |p| p.display().to_string()));

    let top = api::search(&Query::Top, 1000)?;
    let mut picked: BTreeMap<&str, Vec<Station>> = BTreeMap::new();
    for station in &top {
        let list = picked.entry(category(station)).or_default();
        if list.len() < PER_CATEGORY {
            list.push(station.clone());
        }
    }
    let stations: Vec<Station> = picked.values().flatten().cloned().collect();

    let mut jobs = VecDeque::new();
    for index in 0..stations.len() {
        jobs.push_back((index, Method::Native));
        if ffmpeg_path.is_some() {
            jobs.push_back((index, Method::Ffmpeg));
        }
    }
    eprintln!("testing {} stations, {} jobs, {WORKERS} at a time…", stations.len(), jobs.len());

    let jobs = Mutex::new(jobs);
    let results = Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let Some((index, method)) = jobs.lock().unwrap().pop_front() else { break };
                    let station = &stations[index];
                    let outcome = run_with_watchdog(station.clone(), method, ffmpeg_path.clone());
                    if !outcome.ok {
                        eprintln!("✗ {method:?} {}: {}", station.display_name(), describe(&outcome));
                    }
                    results.lock().unwrap().insert((index, method), outcome);
                }
            });
        }
    });
    let results = results.into_inner().unwrap();

    // HLS segment formats, to judge whether native HLS is worth building later.
    let agent = stream::stream_agent();
    let mut hls_notes = BTreeMap::new();
    for (index, station) in stations.iter().enumerate() {
        if station.is_hls() {
            hls_notes.insert(
                index,
                probe_hls(&agent, station.stream_url()).unwrap_or_else(|e| format!("probe failed: {e:#}")),
            );
        }
    }

    println!("| Category | Station | Native (symphonia) | ffmpeg |");
    println!("|---|---|---|---|");
    for (index, station) in stations.iter().enumerate() {
        let cell = |method| results.get(&(index, method)).map_or("–".to_string(), describe);
        let mut name = truncate(station.display_name(), 26);
        if let Some(note) = hls_notes.get(&index) {
            name = format!("{name} ({note})");
        }
        println!("| {} | {} | {} | {} |", category(station), name, cell(Method::Native), cell(Method::Ffmpeg));
    }

    println!("\n| Category | Native, full quality | Native, muffled | ffmpeg |");
    println!("|---|---|---|---|");
    for (cat, list) in &picked {
        let count = |method, muffled: Option<bool>| {
            stations
                .iter()
                .enumerate()
                .filter(|(i, s)| {
                    category(s) == *cat
                        && results.get(&(*i, method)).is_some_and(|o| o.ok && muffled.is_none_or(|m| o.muffled == m))
                })
                .count()
        };
        let n = list.len();
        println!(
            "| {cat} | {}/{n} | {}/{n} | {}/{n} |",
            count(Method::Native, Some(false)),
            count(Method::Native, Some(true)),
            count(Method::Ffmpeg, None)
        );
    }
    Ok(())
}

/// Runs one test on its own thread and stops waiting if it hangs. A hung thread is
/// left behind (Rust can't kill threads); it dies when the program exits.
fn run_with_watchdog(station: Station, method: Method, ffmpeg_path: Option<PathBuf>) -> Outcome {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let agent = stream::stream_agent();
        let outcome = match method {
            Method::Native => test_native(&agent, &station),
            Method::Ffmpeg => test_ffmpeg(&agent, &station, ffmpeg_path.as_deref().unwrap()),
        };
        let _ = sender.send(outcome);
    });
    let patience = WALL_LIMIT + Duration::from_secs(20);
    receiver.recv_timeout(patience).unwrap_or_else(|_| Outcome {
        error: Some(format!("HUNG: no result after {} s", patience.as_secs())),
        ..Default::default()
    })
}

fn describe(outcome: &Outcome) -> String {
    if let Some(error) = &outcome.error {
        return format!("✗ {}", truncate(error, 70));
    }
    let mut parts = vec![format!(
        "{} {} {:.1}s, first audio {} ms",
        if outcome.ok { "✓" } else { "✗" },
        outcome.format,
        outcome.seconds,
        outcome.first_audio.map_or(0, |d| d.as_millis())
    )];
    if outcome.title.is_some() {
        parts.push("title ✓".into());
    }
    parts.extend(outcome.notes.iter().cloned());
    parts.join(", ")
}

/// Audio bytes plus their content type, or the URL of an HLS playlist.
type AudioOrHls = Result<(Box<dyn Read + Send>, String), String>;

/// Opens the station and strips ICY metadata. Returns the HLS URL instead if it is one.
fn open_audio(agent: &ureq::Agent, station: &Station, title: Arc<Mutex<Option<String>>>) -> Result<AudioOrHls> {
    if station.is_hls() {
        return Ok(Err(station.stream_url().to_string()));
    }
    match stream::open(agent, station.stream_url())? {
        Opened::Hls { url } => Ok(Err(url)),
        Opened::Audio(OpenStream { body, content_type, metaint, .. }) => {
            let reader: Box<dyn Read + Send> = match metaint {
                Some(metaint) => Box::new(IcyReader::new(body, metaint, move |t| *title.lock().unwrap() = Some(t))),
                None => body,
            };
            Ok(Ok((reader, content_type)))
        }
    }
}

fn test_native(agent: &ureq::Agent, station: &Station) -> Outcome {
    let start = Instant::now();
    let title = Arc::new(Mutex::new(None));
    let run = || -> Result<Outcome> {
        let (reader, content_type) = match open_audio(agent, station, Arc::clone(&title))? {
            Ok(audio) => audio,
            Err(_) => bail!("HLS (needs ffmpeg)"),
        };
        let mut decoder = NativeDecoder::new(reader, media::codec_hint(&content_type))?;
        let mut outcome = Outcome::default();
        let mut last_format = None;
        while outcome.seconds < AUDIO_SECONDS && start.elapsed() < WALL_LIMIT {
            let Some((format, samples)) = decoder.next_chunk()? else { break };
            outcome.first_audio.get_or_insert(start.elapsed());
            outcome.seconds += format.seconds(samples.len());
            last_format = Some(format);
        }
        let format = last_format.context("no audio decoded")?;
        outcome.ok = outcome.seconds >= AUDIO_SECONDS * 0.9;
        outcome.format = format!("{} {} Hz {}ch", decoder.codec, format.sample_rate, format.channels);
        // HE-AAC (AAC+) carries a half-rate AAC-LC core plus SBR data for the treble.
        // symphonia decodes only the core, so the stream comes out at ≤ 24 kHz.
        if decoder.codec == "aac" && format.sample_rate <= 24_000 {
            outcome.muffled = true;
            outcome.notes.push("⚠ HE-AAC core only (muffled)".into());
        }
        if decoder.decode_errors > 0 {
            outcome.notes.push(format!("{} bad packets", decoder.decode_errors));
        }
        if decoder.resets > 0 {
            outcome.notes.push(format!("{} resets", decoder.resets));
        }
        Ok(outcome)
    };
    finish(run(), &title)
}

fn test_ffmpeg(agent: &ureq::Agent, station: &Station, ffmpeg_path: &Path) -> Outcome {
    let start = Instant::now();
    let title = Arc::new(Mutex::new(None));
    let run = || -> Result<Outcome> {
        let input = match open_audio(agent, station, Arc::clone(&title))? {
            Ok((reader, _)) => Input::Stream(reader),
            Err(url) => Input::Url(url),
        };
        let mut decoder = FfmpegDecoder::spawn(ffmpeg_path, input)?;
        let mut outcome = Outcome::default();
        while outcome.seconds < AUDIO_SECONDS && start.elapsed() < WALL_LIMIT {
            let Some(samples) = decoder.next_chunk()? else { break };
            outcome.first_audio.get_or_insert(start.elapsed());
            outcome.seconds += ffmpeg::OUTPUT.seconds(samples.len());
        }
        outcome.ok = outcome.seconds >= AUDIO_SECONDS * 0.9;
        outcome.format = decoder.input_description().unwrap_or_else(|| "?".into());
        Ok(outcome)
    };
    finish(run(), &title)
}

fn finish(result: Result<Outcome>, title: &Mutex<Option<String>>) -> Outcome {
    match result {
        Ok(mut outcome) => {
            outcome.title = title.lock().unwrap().clone();
            outcome
        }
        Err(error) => Outcome { error: Some(format!("{error:#}")), ..Default::default() },
    }
}

/// Follows an HLS playlist to its first segment and reports the segment type.
fn probe_hls(agent: &ureq::Agent, url: &str) -> Result<String> {
    let mut playlist_url = url.to_string();
    for _ in 0..3 {
        let text =
            agent.get(&playlist_url).call()?.into_body().into_with_config().limit(256 * 1024).read_to_string()?;
        let first_uri =
            text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).context("empty playlist")?;
        let next = join_url(&playlist_url, first_uri);
        if text.contains("#EXT-X-STREAM-INF") {
            playlist_url = next; // master playlist: go to the first variant
            continue;
        }
        let fmp4 = text.contains("#EXT-X-MAP");
        let path = next.split(['?', '#']).next().unwrap_or(&next);
        let extension = path.rsplit_once('.').map_or("?", |(_, ext)| ext);
        return Ok(format!("segments: .{extension}{}", if fmp4 { ", fMP4" } else { "" }));
    }
    bail!("too many playlist levels")
}

fn join_url(base: &str, relative: &str) -> String {
    if relative.starts_with("http://") || relative.starts_with("https://") {
        return relative.to_string();
    }
    let scheme_end = base.find("://").map_or(0, |i| i + 3);
    if relative.starts_with('/') {
        let host_end = base[scheme_end..].find('/').map_or(base.len(), |i| scheme_end + i);
        return format!("{}{relative}", &base[..host_end]);
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    let dir_end = path.rfind('/').filter(|&i| i >= scheme_end).map_or(path.len(), |i| i + 1);
    format!("{}{relative}", &path[..dir_end])
}

fn truncate(text: &str, max: usize) -> String {
    let text = text.replace('|', "/");
    if text.chars().count() <= max { text } else { format!("{}…", text.chars().take(max - 1).collect::<String>()) }
}

// ---------------------------------------------------------------------------------------
// Listening

fn play(query: &str, use_ffmpeg: bool, duration: Duration, volume: f32) -> Result<()> {
    let station = api::search(&Query::Name(query.to_string()), 1)?
        .into_iter()
        .next()
        .with_context(|| format!("no station matches {query:?}"))?;
    println!("{} · {} · {}", station.display_name(), station.format_label(), station.stream_url());
    api::count_click(&station.stationuuid);

    let device = radio_audio::output::open(|error| eprintln!("audio output: {error}"))?;
    let player = rodio::Player::connect_new(device.mixer());
    player.set_volume(volume);

    let agent = stream::stream_agent();
    let title = Arc::new(Mutex::new(None::<String>));
    let audio = open_audio(&agent, &station, Arc::clone(&title))?;
    let start = Instant::now();
    let mut shown_title = None;
    let mut push = |rate: u32, channels: u16, samples: Vec<f32>| {
        player.append(rodio::buffer::SamplesBuffer::new(
            NonZero::new(channels).unwrap(),
            NonZero::new(rate).unwrap(),
            samples,
        ));
        let current = title.lock().unwrap().clone();
        if current.is_some() && current != shown_title {
            println!("♪ {}", current.as_deref().unwrap_or_default());
            shown_title = current;
        }
    };

    if use_ffmpeg {
        let path: PathBuf = ffmpeg::find().context("ffmpeg not found")?;
        let input = match audio {
            Ok((reader, _)) => Input::Stream(reader),
            Err(url) => Input::Url(url),
        };
        let mut decoder = FfmpegDecoder::spawn(&path, input)?;
        while start.elapsed() < duration {
            let Some(samples) = decoder.next_chunk()? else { break };
            push(ffmpeg::OUTPUT.sample_rate, ffmpeg::OUTPUT.channels, samples);
        }
        println!("ffmpeg input: {}", decoder.input_description().unwrap_or_default());
    } else {
        let (reader, content_type) = audio.map_err(|_| anyhow::anyhow!("HLS station: try --ffmpeg"))?;
        let mut decoder = NativeDecoder::new(reader, media::codec_hint(&content_type))?;
        let mut announced = false;
        while start.elapsed() < duration {
            let codec = decoder.codec;
            let Some((format, samples)) = decoder.next_chunk()? else { break };
            if !announced {
                println!("native: {codec} {} Hz {}ch", format.sample_rate, format.channels);
                announced = true;
            }
            push(format.sample_rate, format.channels, samples);
        }
    }
    player.stop();
    Ok(())
}
