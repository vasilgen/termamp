//! The parts of termamp that have nothing to do with the screen or the speakers: the
//! station directory, the local index of every station, and the web services for the
//! weather and town names.
//!
//! - [`station`]: one station from radio-browser.info, and what can be said about it
//! - [`genres`]: the curated genre list, each genre covering several directory tags
//! - [`index`]: the local copy of every station, for browsing and search
//! - [`api`]: radio-browser.info: searching it, and downloading every station
//! - [`stream`]: connecting to a station's audio stream
//! - [`media`]: content types and playlist files (.pls, .m3u)
//! - [`icy`]: the song titles Shoutcast and Icecast streams carry
//! - [`weather`]: the weather and local time, from Open-Meteo
//! - [`town`]: town names for coordinates, from OpenStreetMap
//! - [`files`]: writing files safely
//!
//! The web services are split in two: building a request and reading the answer are
//! plain functions (easy to test), and one small function sends the request.

pub mod api;
pub mod files;
pub mod genres;
mod http;
pub mod icy;
pub mod index;
pub mod media;
pub mod station;
pub mod stream;
pub mod town;
pub mod weather;

pub use station::Station;

/// Sent with every request: radio-browser asks apps to say who they are.
pub const USER_AGENT: &str = concat!("termamp/", env!("CARGO_PKG_VERSION"));
