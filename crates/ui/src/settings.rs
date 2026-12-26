//! What the app remembers between runs: theme, equalizer, volume and the like. Changed
//! from inside the app, so it's JSON like the other files the app writes (see
//! [`termamp_app::files`]).

use serde::{Deserialize, Serialize};
use termamp_core::weather::Units;

use crate::globe;
use crate::player::equalizer;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Option<String>,
    pub equalizer: equalizer::Style,
    pub volume: Option<f32>,
    /// Only the best stream of each station.
    pub best_streams: bool,
    pub map: globe::MapStyle,
    /// °C or °F, once you've chosen in the app; before that, the config's.
    pub units: Option<Units>,
    /// Motion off (`x`): nothing moves but what shows the sound.
    pub still: bool,
    /// The build whose introduction was seen last: a newer build shows it again (see
    /// `app::build_stamp`).
    pub intro: Option<String>,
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
            equalizer: equalizer::Style::Led,
            volume: Some(0.4),
            best_streams: true,
            map: globe::MapStyle::Off,
            units: Some(Units::Fahrenheit),
            still: true,
            intro: Some("1765000000".into()),
        };
        save_json(&path, &settings).unwrap();
        assert_eq!(load_json::<Settings>(&path), settings);
        // A file from before the motion setting: motion is on.
        std::fs::write(&path, r#"{ "theme": "Amber" }"#).unwrap();
        assert!(!load_json::<Settings>(&path).still);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
