//! Content types and playlist files.
//!
//! Some station URLs point at a small text file (.pls or .m3u) that lists the real
//! stream URL. HLS (.m3u8 with `#EXT-X-` tags) is a different thing: a playlist of
//! short segments that must be fetched one after another. It's detected here and
//! handed to ffmpeg.

/// `"Audio/MPEG; charset=x"` → `"audio/mpeg"`.
pub fn base_type(content_type: &str) -> String {
    content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

pub fn is_playlist_type(content_type: &str) -> bool {
    matches!(
        base_type(content_type).as_str(),
        "audio/x-scpls"
            | "application/pls+xml"
            | "audio/mpegurl"
            | "audio/x-mpegurl"
            | "application/mpegurl"
            | "application/x-mpegurl"
            | "application/vnd.apple.mpegurl"
    )
}

/// True for audio content types that are not playlists.
pub fn is_audio_type(content_type: &str) -> bool {
    let base = base_type(content_type);
    (base.starts_with("audio/") || base == "application/ogg") && !is_playlist_type(&base)
}

pub fn looks_like_playlist_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    path.ends_with(".pls") || path.ends_with(".m3u") || path.ends_with(".m3u8")
}

/// A file-extension hint for the decoder, so it doesn't have to guess the format.
pub fn codec_hint(content_type: &str) -> Option<&'static str> {
    match base_type(content_type).as_str() {
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" => Some("mp3"),
        "audio/aac" | "audio/aacp" | "audio/x-aac" | "audio/x-aacp" => Some("aac"),
        "audio/ogg" | "application/ogg" | "audio/vorbis" => Some("ogg"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Playlist {
    /// HLS segment playlist.
    Hls,
    /// The first stream URL listed.
    Entry(String),
    Empty,
}

/// Reads a .pls (`File1=http://...`) or .m3u (one URL per line) playlist.
pub fn parse_playlist(text: &str) -> Playlist {
    let text = text.trim_start_matches('\u{feff}');
    if text.lines().any(|line| line.trim_start().starts_with("#EXT-X-")) {
        return Playlist::Hls;
    }
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if is_http_url(line) {
            return Playlist::Entry(line.to_string());
        }
        if let Some((key, value)) = line.split_once('=') {
            let value = value.trim();
            if key.trim().to_ascii_lowercase().starts_with("file") && is_http_url(value) {
                return Playlist::Entry(value.to_string());
            }
        }
    }
    Playlist::Empty
}

fn is_http_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        assert_eq!(base_type("Audio/MPEG; charset=utf-8"), "audio/mpeg");
        assert!(is_audio_type("audio/aacp"));
        assert!(!is_audio_type("audio/x-mpegurl"));
        assert!(is_playlist_type("audio/x-scpls"));
        assert_eq!(codec_hint("audio/aacp"), Some("aac"));
        assert_eq!(codec_hint("text/html"), None);
    }

    #[test]
    fn playlist_urls() {
        assert!(looks_like_playlist_url("http://a/listen.PLS?x=1"));
        assert!(!looks_like_playlist_url("http://a/stream.mp3"));
    }

    #[test]
    fn reads_pls() {
        let pls = "[playlist]\nNumberOfEntries=2\nFile1=http://a/one\nTitle1=One\nFile2=http://a/two\n";
        assert_eq!(parse_playlist(pls), Playlist::Entry("http://a/one".into()));
    }

    #[test]
    fn reads_m3u_with_query_string() {
        let m3u = "#EXTM3U\n#EXTINF:-1,Station\nhttp://a/stream?type=.mp3\n";
        assert_eq!(parse_playlist(m3u), Playlist::Entry("http://a/stream?type=.mp3".into()));
    }

    #[test]
    fn detects_hls() {
        let hls = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nchunklist.m3u8\n";
        assert_eq!(parse_playlist(hls), Playlist::Hls);
        assert_eq!(parse_playlist("nothing here"), Playlist::Empty);
    }
}
