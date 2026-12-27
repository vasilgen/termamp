//! The look: the theme, the equalizer's style, the globe on or off, the weather in °C or
//! °F, and motion on or off. The keys that change them (`t`, `e`, `m`, `w`, `x`), and the
//! settings that keep them, with the volume and the rest, between runs (see [`Settings`]).

use termamp_core::weather::Units;

use crate::globe::MapStyle;
use crate::popups::Popup;
use crate::popups::intro::Intro;
use crate::settings::Settings;
use crate::state::{Command, State};
use crate::theme::{Depth, Palette, Theme, default_index};

pub struct Look {
    pub theme: Theme,
    /// The themes `t` goes through, and which one is on.
    themes: Vec<Palette>,
    index: usize,
    /// How many colours the terminal shows.
    depth: Depth,
    pub map_style: MapStyle,
    /// °C or °F, if you've chosen in the app (see [`State::units`]).
    pub units: Option<Units>,
    /// Motion off: nothing moves but what shows the sound (see [`State::toggle_motion`]).
    pub still: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self::new(&Settings::default(), Vec::new(), Depth::TrueColor)
    }
}

impl Look {
    /// The theme chosen last time, from `themes` (the built-in ones if there are none).
    pub fn new(settings: &Settings, themes: Vec<Palette>, depth: Depth) -> Self {
        let themes = if themes.is_empty() { Palette::builtin() } else { themes };
        let chosen =
            settings.theme.as_ref().and_then(|name| themes.iter().position(|p| p.name.eq_ignore_ascii_case(name)));
        let index = chosen.unwrap_or_else(|| default_index(&themes));
        Self {
            theme: Theme::new(&themes[index], depth),
            themes,
            index,
            depth,
            map_style: settings.map,
            units: settings.units,
            still: settings.still,
        }
    }
}

impl State {
    /// What was chosen last time, and the themes to choose from.
    pub fn apply_settings(&mut self, settings: &Settings, themes: Vec<Palette>, depth: Depth) {
        self.look = Look::new(settings, themes, depth);
        self.player.eq_style = settings.equalizer;
        self.lists.best_streams = settings.best_streams;
        // With nothing in the playlist yet, it asks what you like first.
        let new = self.library.favorites.is_empty();
        // The introduction, unless this build's was seen, or a newer one's: the terminal app
        // and the desktop app share these settings. Its number is a time, so it's in order.
        match &settings.intro {
            Some(seen) if *seen >= self.build => (self.popup, self.build) = (None, seen.clone()),
            _ => self.popup = Some(Popup::Intro(Intro::new(new))),
        }
        if let Some(volume) = settings.volume {
            self.player.volume = volume.clamp(0.0, 1.0);
        }
    }

    /// `0` in the help: the settings as on the first start, and the introduction from its
    /// beginning. The playlist, the songs and the volume stay.
    pub(crate) fn start_over(&mut self) -> Vec<Command> {
        let settings = Settings { volume: Some(self.player.volume), ..Settings::default() };
        let themes = std::mem::take(&mut self.look.themes);
        self.apply_settings(&settings, themes, self.look.depth);
        self.popup = Some(Popup::Intro(Intro::new(true)));
        self.refresh(); // it may have shown only the best streams
        vec![Command::SaveSettings]
    }

    /// What's kept for next time.
    pub fn settings(&self) -> Settings {
        Settings {
            theme: Some(self.look.theme.name.clone()),
            equalizer: self.player.eq_style,
            volume: Some(self.player.volume),
            best_streams: self.lists.best_streams,
            map: self.look.map_style,
            units: self.look.units,
            still: self.look.still,
            intro: (!matches!(self.popup, Some(Popup::Intro(_)))).then(|| self.build.clone()),
        }
    }

    /// °C or °F: what you chose with `w`, or else the config's.
    pub fn units(&self) -> Units {
        self.look.units.unwrap_or(self.config.units)
    }

    /// `t`: the next theme.
    pub(crate) fn cycle_theme(&mut self) -> Vec<Command> {
        let look = &mut self.look;
        look.index = (look.index + 1) % look.themes.len();
        look.theme = Theme::new(&look.themes[look.index], look.depth);
        let (number, of) = (look.index + 1, look.themes.len());
        self.say(format!("Theme: {} ({number} of {of}). Press t for the next.", self.look.theme.name));
        vec![Command::SaveSettings]
    }

    /// `e`: the equalizer's next style.
    pub(crate) fn cycle_equalizer(&mut self) -> Vec<Command> {
        self.player.eq_style = self.player.eq_style.next();
        self.say(format!("Equalizer: {}. Click it or press e to change.", self.player.eq_style.label()));
        vec![Command::SaveSettings]
    }

    /// `m`: the globe off, or back on.
    pub(crate) fn toggle_globe(&mut self) -> Vec<Command> {
        self.look.map_style = self.look.map_style.next();
        self.say(match self.look.map_style {
            MapStyle::Globe => "Globe on. Press m to turn it off.".into(),
            MapStyle::Off => "Globe off. Press m to bring it back.".into(),
        });
        vec![Command::SaveSettings]
    }

    /// `w`, or a click on the weather: the temperature in °C or °F.
    pub(crate) fn toggle_units(&mut self) -> Vec<Command> {
        let units = self.units().next();
        self.look.units = Some(units);
        self.say(format!("Weather: {}. Click it or press w to change.", units.label()));
        vec![Command::SaveSettings]
    }

    /// `x`: motion off, or back on. Off, nothing moves but the equalizer, which shows the
    /// sound (it has its own `e`): the globe jumps to a station instead of turning, the
    /// dot in the header stays lit, a long song title is cut with "…" instead of
    /// scrolling, the weather's pictures rest, and there are no effects (see
    /// [`crate::effects`]). The spinner stays: it says something is happening.
    pub(crate) fn toggle_motion(&mut self) -> Vec<Command> {
        self.look.still = !self.look.still;
        self.say(
            if self.look.still {
                "Motion off. Press x to bring it back."
            } else {
                "Motion on. Press x to turn it off."
            }
            .into(),
        );
        vec![Command::SaveSettings]
    }
}
