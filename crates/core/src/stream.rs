//! Opening a station's audio stream over HTTP (blocking, ureq).

use std::io::Read;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ureq::Agent;

use crate::media::{self, Playlist};

const MAX_PLAYLIST_BYTES: u64 = 64 * 1024;

/// What a station URL turned out to be.
pub enum Opened {
    /// A continuous audio stream, ready to read.
    Audio(OpenStream),
    /// An HLS playlist (short segments fetched one by one). `url` is the playlist to
    /// hand to a player that understands HLS, such as ffmpeg.
    Hls { url: String },
}

/// A connected stream, ready to read.
pub struct OpenStream {
    /// Raw body. If `metaint` is set it still contains ICY metadata blocks:
    /// wrap it in [`crate::icy::IcyReader`] to get pure audio.
    pub body: Box<dyn Read + Send>,
    pub content_type: String,
    pub metaint: Option<usize>,
    /// The station's self-reported name (`icy-name` header).
    pub icy_name: Option<String>,
}

/// An HTTP client for audio streams. There's no time limit in all (a stream never
/// ends), only for each step, so a stalled station fails instead of hanging forever.
pub fn stream_agent() -> Agent {
    Agent::config_builder()
        .user_agent(crate::USER_AGENT)
        .tls_config(crate::http::tls())
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
}

/// Connects to a stream URL, following one level of .pls/.m3u playlist.
pub fn open(agent: &Agent, url: &str) -> Result<Opened> {
    open_inner(agent, url, true)
}

fn open_inner(agent: &Agent, url: &str, may_follow_playlist: bool) -> Result<Opened> {
    let response =
        agent.get(url).header("Icy-MetaData", "1").call().with_context(|| format!("could not connect to {url}"))?;

    let header = |name: &str| {
        response.headers().get(name).and_then(|value| value.to_str().ok()).map(|value| value.trim().to_string())
    };
    let content_type = header("content-type").unwrap_or_default();
    let metaint = header("icy-metaint").and_then(|v| v.parse::<usize>().ok()).filter(|&n| n > 0);
    let icy_name = header("icy-name").filter(|name| !name.is_empty());

    let is_playlist = media::is_playlist_type(&content_type)
        || (media::looks_like_playlist_url(url) && !media::is_audio_type(&content_type));

    if is_playlist {
        let text = response
            .into_body()
            .into_with_config()
            .limit(MAX_PLAYLIST_BYTES)
            .read_to_string()
            .context("could not read the station's playlist")?;
        return match media::parse_playlist(&text) {
            Playlist::Hls => Ok(Opened::Hls { url: url.to_string() }),
            Playlist::Entry(next) if may_follow_playlist => open_inner(agent, &next, false),
            _ => bail!("the station's playlist has no playable stream"),
        };
    }

    Ok(Opened::Audio(OpenStream {
        body: Box::new(response.into_body().into_reader()),
        content_type,
        metaint,
        icy_name,
    }))
}
