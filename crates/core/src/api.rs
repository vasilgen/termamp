//! The radio-browser.info API: <https://api.radio-browser.info>
//!
//! [`Query`] is what to search for, and how it maps to URL parameters. [`search`],
//! [`count_click`] and [`download_all`] send requests.

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use ureq::Agent;

use crate::station::CsvStation;
use crate::{Station, http};

/// Long-lived first-party mirrors, tried in order. radio-browser also offers DNS
/// discovery via `all.api.radio-browser.info`; a fixed list keeps the MVP simple.
pub const MIRRORS: [&str; 3] =
    ["https://de1.api.radio-browser.info", "https://de2.api.radio-browser.info", "https://fi1.api.radio-browser.info"];

pub const SEARCH_PATH: &str = "/json/stations/search";

/// The same search as CSV: about a third smaller than JSON, for downloading everything.
pub const CSV_PATH: &str = "/csv/stations/search";

/// Stations per page when downloading the whole directory (about 6 MB of CSV).
pub const DOWNLOAD_PAGE: usize = 10_000;

/// Query-string parameters for one page of the full download. Ordered by last change,
/// so a station edited mid-download moves to the end and is still picked up.
pub fn download_params(offset: usize) -> Vec<(&'static str, String)> {
    vec![
        ("hidebroken", "true".to_string()),
        ("order", "changetimestamp".to_string()),
        ("limit", DOWNLOAD_PAGE.to_string()),
        ("offset", offset.to_string()),
    ]
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    /// Most played stations.
    Top,
    /// Station name contains this text.
    Name(String),
    /// Stations with this genre tag.
    Tag(String),
}

impl Query {
    /// Parses the search box: `#jazz` searches tags, anything else searches names,
    /// and an empty box means the top list.
    pub fn parse(input: &str) -> Query {
        let input = input.trim();
        if let Some(tag) = input.strip_prefix('#') {
            Query::Tag(tag.trim().to_lowercase())
        } else if input.is_empty() {
            Query::Top
        } else {
            Query::Name(input.to_string())
        }
    }

    /// Query-string parameters for [`SEARCH_PATH`], most popular first.
    pub fn params(&self, limit: usize) -> Vec<(&'static str, String)> {
        let mut params = vec![
            ("hidebroken", "true".to_string()),
            ("order", "clickcount".to_string()),
            ("reverse", "true".to_string()),
            ("limit", limit.to_string()),
        ];
        match self {
            Query::Top => {}
            Query::Name(name) => params.push(("name", name.clone())),
            Query::Tag(tag) => params.push(("tag", tag.clone())),
        }
        params
    }
}

/// Path that counts a play. radio-browser's usage policy asks clients to call it
/// whenever a user starts a station; it feeds the "most played" ranking.
pub fn click_path(stationuuid: &str) -> String {
    format!("/json/url/{stationuuid}")
}

// ---- talking to radio-browser.info -----------------------------------------------

/// Searches radio-browser.info, most played first.
pub fn search(query: &Query, limit: usize) -> Result<Vec<Station>> {
    let agent = http::agent(Duration::from_secs(15));
    let params = query.params(limit);
    from_a_mirror(|base| {
        let mut response = http::get(&agent, &format!("{base}{SEARCH_PATH}"), &params)?;
        Ok(response.body_mut().read_json::<Vec<Station>>()?)
    })
    .context("could not reach radio-browser.info")
}

/// Tells radio-browser a station was played: its usage policy asks for it, and it
/// feeds the "most played" list. Best effort: a failure only affects its statistics.
pub fn count_click(stationuuid: &str) {
    let agent = http::agent(Duration::from_secs(15));
    let _ = from_a_mirror(|base| Ok(http::get(&agent, &format!("{base}{}", click_path(stationuuid)), &[])?));
}

/// Downloads every working station, page by page. `progress` gets the count so far
/// after each page. Takes a few seconds on a good connection.
pub fn download_all(mut progress: impl FnMut(usize)) -> Result<Vec<Station>> {
    // A page is several MB: allow more time than for a search.
    let agent = http::agent(Duration::from_secs(120));
    let mut stations = Vec::new();
    for page in 0.. {
        let rows = download_page(&agent, page * DOWNLOAD_PAGE)?;
        let last_page = rows.len() < DOWNLOAD_PAGE;
        stations.extend(rows);
        progress(stations.len());
        if last_page {
            break;
        }
    }
    Ok(stations)
}

/// One page of the whole directory, in CSV.
fn download_page(agent: &Agent, offset: usize) -> Result<Vec<Station>> {
    let params = download_params(offset);
    from_a_mirror(|base| {
        let mut response = http::get(agent, &format!("{base}{CSV_PATH}"), &params)?;
        // About 6 MB: more than ureq reads by default.
        let reader = response.body_mut().with_config().limit(64 * 1024 * 1024).reader();
        let mut stations = Vec::new();
        for row in csv::Reader::from_reader(reader).deserialize::<CsvStation>() {
            stations.push(Station::from(row?).slimmed());
        }
        Ok(stations)
    })
    .context("could not download the station list")
}

/// Asks each mirror in turn until one answers: its answer, or the last one's error.
fn from_a_mirror<T>(mut ask: impl FnMut(&str) -> Result<T>) -> Result<T> {
    let mut last_error = anyhow!("no mirrors");
    for base in MIRRORS {
        match ask(base) {
            Ok(answer) => return Ok(answer),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_box() {
        assert_eq!(Query::parse("  "), Query::Top);
        assert_eq!(Query::parse("#Jazz "), Query::Tag("jazz".into()));
        assert_eq!(Query::parse("radio paradise"), Query::Name("radio paradise".into()));
    }

    #[test]
    fn builds_params() {
        let params = Query::Tag("jazz".into()).params(50);
        assert!(params.contains(&("tag", "jazz".to_string())));
        assert!(params.contains(&("limit", "50".to_string())));
        assert!(params.contains(&("hidebroken", "true".to_string())));
    }
}
