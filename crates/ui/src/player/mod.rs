//! The player: what's playing, the volume, the equalizer and ffmpeg ([`state`]); playing
//! a station from the lists, and what the engine says ([`playback`]); and its
//! components on screen ([`view`]), with the station's name in big letters ([`bigtext`])
//! or in pixels ([`title`]).

pub(crate) mod bigtext;
pub(crate) mod equalizer;
pub(crate) mod playback;
pub(crate) mod state;
pub(crate) mod title;
pub(crate) mod view;
