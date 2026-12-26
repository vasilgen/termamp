use serde::{Deserialize, Serialize};

/// One station from the radio-browser.info directory.
///
/// Only the fields we use are modelled. `#[serde(default)]` fills in anything missing,
/// because the community directory has sparse records and one bad record must not
/// fail a whole search.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub stationuuid: String,
    pub name: String,
    /// The URL as submitted. May point at a playlist file.
    pub url: String,
    /// The URL after radio-browser followed playlists and redirects. Prefer this one.
    pub url_resolved: String,
    pub homepage: String,
    /// Comma-separated genre tags, e.g. `"jazz,smooth jazz"`.
    pub tags: String,
    pub country: String,
    /// ISO 3166-1 alpha-2, e.g. `"DE"`.
    pub countrycode: String,
    /// Region within the country, e.g. `"Bayern"`.
    pub state: String,
    pub language: String,
    /// As reported by the directory: `"MP3"`, `"AAC"`, `"AAC+"`, `"OGG"`, ...
    pub codec: String,
    /// kbps, `0` when unknown.
    pub bitrate: u32,
    /// `1` when the stream is HLS (an .m3u8 playlist of short segments).
    pub hls: u8,
    pub clickcount: i64,
    pub geo_lat: Option<f64>,
    pub geo_long: Option<f64>,
}

impl Station {
    /// The URL to connect to.
    pub fn stream_url(&self) -> &str {
        if self.url_resolved.is_empty() { &self.url } else { &self.url_resolved }
    }

    pub fn is_hls(&self) -> bool {
        self.hls == 1 || self.stream_url().to_ascii_lowercase().contains(".m3u8")
    }

    pub fn display_name(&self) -> &str {
        self.name.trim()
    }

    /// The website's address without `https://`, `www.` or a page: `radioparadise.com`.
    /// A broadcaster's channels and streams share it.
    pub fn website(&self) -> Option<String> {
        let address = self.homepage.trim().to_lowercase();
        let address = address.split_once("://").map_or(address.as_str(), |(_, rest)| rest);
        let host = address.split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.strip_prefix("www.").unwrap_or(host);
        (!host.is_empty()).then(|| host.to_string())
    }

    /// The name for sorting: lowercase, without leading punctuation like `".:: "`.
    pub fn sort_name(&self) -> String {
        self.name.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
    }

    /// Languages as a list, like the tags: `english`, `french`.
    pub fn languages(&self) -> impl Iterator<Item = String> + '_ {
        self.language.split(',').map(|language| language.trim().to_lowercase()).filter(|language| !language.is_empty())
    }

    /// Tags as a list: lowercase, trimmed, without empties.
    pub fn tag_list(&self) -> impl Iterator<Item = String> + '_ {
        self.tags.split(',').map(|tag| tag.trim().to_lowercase()).filter(|tag| !tag.is_empty())
    }

    /// The tags that say what the station plays: not those about its stream ("hls",
    /// "128 kbit/s"), its frequency ("88.1 fm"), or true of any station ("radio").
    pub fn describing_tags(&self) -> impl Iterator<Item = String> + '_ {
        self.tag_list().filter(|tag| says_something(tag))
    }

    /// The country without radio-browser's formal prefix ("The United States Of America").
    pub fn country_name(&self) -> &str {
        let name = self.country.trim();
        name.strip_prefix("The ").unwrap_or(name)
    }

    /// The country as people say it, for small spaces: `"USA"`, `"UK"`, `"Russia"`,
    /// `"South Korea"`. Names that are already short stay as they are.
    pub fn short_country_name(&self) -> &str {
        short_country(&self.countrycode).unwrap_or_else(|| self.country_name())
    }

    /// The state or region, when the directory has one that says more than the
    /// country: `"Bavaria"`, `"California"`. None when it's empty or the country again.
    pub fn region(&self) -> Option<&str> {
        let region = self.state.trim();
        let repeats = |name: &str| !name.is_empty() && region.eq_ignore_ascii_case(name);
        let country = self.country_name();
        let same = repeats(country) || repeats(self.short_country_name()) || repeats(self.countrycode.trim());
        (!region.is_empty() && !same).then_some(region)
    }

    /// `"MP3 128"`, `"AAC"`, or `"?"` when the directory knows nothing.
    pub fn format_label(&self) -> String {
        let codec = if self.codec.is_empty() || self.codec == "UNKNOWN" { "?" } else { self.codec.as_str() };
        if self.bitrate > 0 { format!("{codec} {}", self.kbps()) } else { codec.to_string() }
    }

    /// Where the station is, if the directory knows: latitude and longitude.
    pub fn coordinates(&self) -> Option<(f64, f64)> {
        let (lat, long) = (self.geo_lat?, self.geo_long?);
        // 0, 0 is in the ocean off Africa: a placeholder, not a place.
        let valid = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&long) && (lat, long) != (0.0, 0.0);
        valid.then_some((lat, long))
    }

    /// Whether the station probably won't play without ffmpeg, judging by the
    /// directory's data. Only a hint for lists: the player decides by trying. (In the
    /// 2026-12 codec test, every popular "OGG" station turned out to be Opus.)
    pub fn likely_needs_ffmpeg(&self) -> bool {
        self.is_hls() || !matches!(self.codec.as_str(), "MP3" | "AAC" | "AAC+" | "" | "UNKNOWN")
    }

    /// A rough score for comparing streams of the same station: lossless first, then
    /// bitrate, with AAC, Vorbis and Opus counting for more than MP3 at the same
    /// bitrate (they sound as good with less). 0 when the bitrate is unknown.
    pub fn quality(&self) -> u32 {
        let codec = self.codec.to_ascii_uppercase();
        if codec.contains("FLAC") || name_words(&self.name).any(|word| word == "flac" || word == "lossless") {
            return LOSSLESS;
        }
        let factor = match codec.as_str() {
            "AAC+" | "HE-AAC" => 16,
            "AAC" | "OGG" | "VORBIS" => 14,
            "OPUS" => 18,
            _ => 10,
        };
        self.kbps().min(LOSSLESS / 20) * factor
    }

    /// The bitrate in kbps. Some streams give it in bits a second (320000 for 320).
    pub fn kbps(&self) -> u32 {
        if self.bitrate >= 8_000 { self.bitrate / 1000 } else { self.bitrate }
    }

    /// Which station this stream belongs to. The same station is often listed once per
    /// stream ("SomaFM Groove Salad (128k MP3)", "… (64k AAC)", "… (HLS FLAC)"): this
    /// is the name without the format words, letters and digits only, and the
    /// country, so "Radio 1" in two countries stays apart. None if nothing is left.
    pub fn same_station_key(&self) -> Option<String> {
        let name = self.station_name();
        (!name.is_empty()).then(|| format!("{name}|{}", self.countrycode.trim().to_uppercase()))
    }

    /// The name without the format words ("128k", "MP3", "HQ"…), lowercase, letters
    /// and digits only. Sorting by it keeps a station's streams together.
    pub fn station_name(&self) -> String {
        let words: Vec<String> = name_words(&self.name).collect();
        let mut name = String::new();
        for (i, word) in words.iter().enumerate() {
            if !describes_stream(&words, i) {
                name.push_str(word);
            }
        }
        name
    }
}

/// [`Station::quality`] of lossless streams: above any bitrate.
pub const LOSSLESS: u32 = 100_000;
/// Words in station names that describe the stream, not the station.
const FORMAT_WORDS: [&str; 17] = [
    "mp3",
    "aac",
    "aacplus",
    "heaac",
    "ogg",
    "vorbis",
    "opus",
    "flac",
    "lossless",
    "hls",
    "hq",
    "lq",
    "hd",
    "hifi",
    "meta",
    "icecast",
    "shoutcast",
];
/// Bitrates that, next to a format word, describe the stream: "128 AAC".
const COMMON_BITRATES: [&str; 11] = ["32", "48", "56", "64", "96", "112", "128", "160", "192", "256", "320"];
/// "128k", "128 kbps", "48kbit".
const BITRATE_UNITS: [&str; 6] = ["k", "kb", "kbs", "kbps", "kbit", "kbits"];

/// True if word `i` of a name describes the stream, not the station: a format ("mp3",
/// "hq"), a bitrate ("128k"; or "128" before "kbps", and that "kbps"), or a usual
/// bitrate next to a format ("128 AAC").
fn describes_stream(words: &[String], i: usize) -> bool {
    let word = words[i].as_str();
    let before = if i > 0 { words[i - 1].as_str() } else { "" };
    let after = words.get(i + 1).map_or("", String::as_str);
    let is_format = |word: &str| FORMAT_WORDS.contains(&word);
    let is_unit = |word: &str| BITRATE_UNITS.contains(&word);

    // "mp3", "hq"
    if is_format(word) {
        return true;
    }
    // "128 AAC", "AAC 128"
    if COMMON_BITRATES.contains(&word) && (is_format(before) || is_format(after)) {
        return true;
    }
    // "128k", "48kbit"; "128" before "kbps"
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    if is_number(digits) && (is_unit(&word[digits.len()..]) || is_unit(after)) {
        return true;
    }
    // "kbps" after "128"
    is_unit(word) && is_number(before)
}

/// Words that say nothing about a station when a tag has no others: [`says_something`].
const EMPTY_WORDS: [&str; 20] = [
    "radio",
    "webradio",
    "station",
    "estación",
    "fm",
    "am",
    "dab",
    "web",
    "internet",
    "online",
    "live",
    "stream",
    "streaming",
    "livestream",
    "http",
    "https",
    "m3u",
    "m3u8",
    "video",
    "test",
];

/// Whether a tag has a word about what the station plays. "80" does (the decade), but
/// not "88.1" or "24/7".
fn says_something(tag: &str) -> bool {
    let words: Vec<String> = name_words(tag.trim_end_matches("/s")).collect(); // "128 kbit/s"
    let empty = |i: usize| {
        let word = words[i].as_str();
        EMPTY_WORDS.contains(&word) || (is_number(word) && words.len() > 1) || describes_stream(&words, i)
    };
    !(0..words.len()).all(empty)
}

/// Digits only, at least one.
fn is_number(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_digit())
}

/// The words of a name, lowercase: letters and digits, split at anything else.
fn name_words(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase)
}

/// One row of radio-browser's CSV export. Every value arrives as text; numbers can be
/// empty. [`Station::from`] does the conversion.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CsvStation {
    stationuuid: String,
    name: String,
    url: String,
    url_resolved: String,
    homepage: String,
    tags: String,
    country: String,
    countrycode: String,
    state: String,
    language: String,
    codec: String,
    bitrate: String,
    hls: String,
    clickcount: String,
    geo_lat: String,
    geo_long: String,
}

impl From<CsvStation> for Station {
    fn from(row: CsvStation) -> Self {
        fn number<T: std::str::FromStr + Default>(text: &str) -> T {
            text.trim().parse().unwrap_or_default()
        }
        Self {
            stationuuid: row.stationuuid,
            name: row.name,
            // Only the address the app connects to, to keep the saved station list small.
            url: if row.url_resolved.is_empty() { row.url } else { String::new() },
            url_resolved: row.url_resolved,
            homepage: row.homepage,
            tags: row.tags,
            country: row.country,
            countrycode: row.countrycode,
            state: row.state,
            language: row.language,
            codec: row.codec,
            bitrate: number(&row.bitrate),
            hls: number(&row.hls),
            clickcount: number(&row.clickcount),
            geo_lat: row.geo_lat.trim().parse().ok(),
            geo_long: row.geo_long.trim().parse().ok(),
        }
    }
}

/// Short names for countries whose official names are long: `"US"` → `"USA"`,
/// `"GB"` → `"UK"`. None for the others, whose usual names are short already.
pub(crate) fn short_country(code: &str) -> Option<&'static str> {
    let code = code.trim().to_ascii_uppercase();
    include_str!("../assets/countries.txt").lines().find_map(|line| line.strip_prefix(&code)?.strip_prefix(' '))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_records_still_parse() {
        let json = r#"[{"stationuuid":"a","name":" Jazz FM ","url_resolved":"https://x/stream","bitrate":128,"codec":"MP3","geo_lat":null},{"name":"bare"}]"#;
        let stations: Vec<Station> = serde_json::from_str(json).unwrap();
        assert_eq!(stations.len(), 2);
        assert_eq!(stations[0].display_name(), "Jazz FM");
        assert_eq!(stations[0].format_label(), "MP3 128");
        assert_eq!(stations[1].format_label(), "?");
    }

    #[test]
    fn falls_back_to_submitted_url() {
        let s = Station { url: "http://a/live.m3u8".into(), ..Default::default() };
        assert_eq!(s.stream_url(), "http://a/live.m3u8");
        assert!(s.is_hls());
    }

    #[test]
    fn reads_csv_rows() {
        let csv = "stationuuid,name,tags,countrycode,bitrate,hls,clickcount,geo_lat,geo_long,extra\n\
                   u1,\"Radio, One\",\" Jazz ,smooth jazz,\",DE,128,0,42,,,x\n";
        let mut reader = csv::Reader::from_reader(csv.as_bytes());
        let row: CsvStation = reader.deserialize().next().unwrap().unwrap();
        let station = Station::from(row);
        assert_eq!(station.name, "Radio, One");
        assert_eq!(station.bitrate, 128);
        assert_eq!(station.clickcount, 42);
        assert_eq!(station.geo_lat, None);
        assert_eq!(station.tag_list().collect::<Vec<_>>(), ["jazz", "smooth jazz"]);
    }

    #[test]
    fn leaves_out_tags_that_say_nothing() {
        let tags = "hls,m3u8,Musique,128 kbit/s,64kbps,MP3,aac+,128 aac,hls video,fm,88.1 FM,104.1,1030 am,24/7,\
                    radio,online radio,estación,public radio,radio france,80,80s,8 bit,live music,#";
        let station = Station { tags: tags.into(), ..Default::default() };
        let left: Vec<String> = station.describing_tags().collect();
        assert_eq!(left, ["musique", "public radio", "radio france", "80", "80s", "8 bit", "live music"]);
    }

    #[test]
    fn recognizes_streams_of_the_same_station() {
        let stream = |name: &str, cc: &str| Station { name: name.into(), countrycode: cc.into(), ..Default::default() };
        let key = |name: &str| stream(name, "us").same_station_key().unwrap();
        let groove = key("SomaFM Groove Salad");
        for name in
            ["SomaFM Groove Salad (128k MP3)", "SomaFM Groove Salad (HLS FLAC)", "SOMAFM GROOVE SALAD 64 kbps AAC+"]
        {
            assert_eq!(key(name), groove, "{name}");
        }
        assert_eq!(key("Deutschlandfunk | DLF | AAC 192k"), key("Deutschlandfunk | DLF | MP3 128k"));
        assert_eq!(key("Europe 1"), key("Europe1"));
        assert_eq!(key("Radio Paradise Main Mix 128 AAC"), key("Radio Paradise Main Mix FLAC+Meta"));
        assert_ne!(key("Radio 24 MP3"), key("Radio MP3"), "24 isn't a usual bitrate");
        assert_ne!(key("Radio 24"), key("Radio"), "a number in the name stays");
        assert_ne!(key("101 Smooth Jazz"), key("Smooth Jazz"));
        assert_ne!(key("K-Love"), key("Love"), "a lone k is part of the name");
        assert_ne!(stream("Radio 1", "DE").same_station_key(), stream("Radio 1", "NL").same_station_key());
        assert_eq!(stream("MP3 128k", "DE").same_station_key(), None, "nothing left of the name");
    }

    #[test]
    fn ranks_stream_quality() {
        let stream = |name: &str, codec: &str, bitrate| Station {
            name: name.into(),
            codec: codec.into(),
            bitrate,
            ..Default::default()
        };
        let flac = stream("Groove Salad (HLS FLAC)", "MP4", 0);
        let aac = stream("x", "AAC", 128);
        let mp3 = stream("x", "MP3", 160);
        assert!(flac.quality() > aac.quality() && aac.quality() > mp3.quality());
        assert_eq!(stream("x", "MP3", 0).quality(), 0, "unknown bitrate comes last");
        assert_eq!(stream("x", "AAC", 320_000).quality(), stream("x", "AAC", 320).quality(), "bits, not kilobits");
        assert!(stream("x", "OGG", 0).likely_needs_ffmpeg() && !mp3.likely_needs_ffmpeg());
        assert!(stream("x", "FLV", 0).likely_needs_ffmpeg());
        assert!(Station { codec: "AAC".into(), hls: 1, ..Default::default() }.likely_needs_ffmpeg(), "HLS");
    }

    #[test]
    fn cleans_names_for_sorting_and_display() {
        let s = Station { name: ".:: Zebra FM".into(), country: "The Netherlands".into(), ..Default::default() };
        assert_eq!(s.sort_name(), "zebra fm");
        assert_eq!(s.country_name(), "Netherlands");
        assert_eq!(s.short_country_name(), "Netherlands", "short enough already");
        let usa =
            Station { country: "The United States Of America".into(), countrycode: "US".into(), ..Default::default() };
        assert_eq!(usa.short_country_name(), "USA");
        assert_eq!(short_country("de"), None);
    }

    #[test]
    fn knows_the_region_when_it_says_more_than_the_country() {
        let at = |state: &str| Station {
            country: "The United States Of America".into(),
            countrycode: "US".into(),
            state: state.into(),
            ..Default::default()
        };
        assert_eq!(at(" California ").region(), Some("California"));
        assert_eq!(at("").region(), None);
        assert_eq!(at("usa").region(), None, "the country again");
        assert_eq!(at("US").region(), None);
        assert_eq!(at("United States Of America").region(), None);
    }
}
