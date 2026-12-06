//! What the app remembers between runs: theme, equalizer, volume and the like. Changed
//! from inside the app, so it's JSON like the other files the app writes (see
//! [`termamp_app::files`]).

use serde::{Deserialize, Serialize};

use crate::{bigtext, equalizer, globe};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Option<String>,
    pub equalizer: equalizer::Style,
    pub volume: Option<f32>,
    /// Only the best stream of each station.
    pub best_streams: bool,
    pub map: globe::MapStyle,
    /// How the station's name is drawn.
    pub title: bigtext::Style,
    /// The introduction was seen: it opens on the first start only.
    pub welcomed: bool,
}

#[cfg(test)]
mod tests {
    use termamp_app::files::{load_json, save_json};

    use super::*;

    #[test]
    fn remembers_settings() {
        let dir = std::env::temp_dir().join(format!("termamp-settings-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(load_json::<Settings>(&path), Settings::default());
        let settings = Settings {
            theme: Some("Amber".into()),
            equalizer: equalizer::Style::Big,
            volume: Some(0.4),
            best_streams: true,
            map: globe::MapStyle::Off,
            title: bigtext::Style::Dots,
            welcomed: true,
        };
        save_json(&path, &settings).unwrap();
        assert_eq!(load_json::<Settings>(&path), settings);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
