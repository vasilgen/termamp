//! Colours. The default, Classic, is a 90s desktop player: green text on black, a nod
//! to Winamp. The built-in themes are TOML files in `assets/themes/`, the
//! same kind you can write yourself, and terminals with only 256 colours get the
//! nearest match.

use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::{Deserialize, Deserializer};
use termamp_app::share::DEFAULT_THEME;

/// Red, green, blue. Written `"#rrggbb"` in theme files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl TryFrom<String> for Rgb {
    type Error = anyhow::Error;

    fn try_from(text: String) -> Result<Self> {
        match format!("#{}", text.trim().trim_start_matches('#')).parse() {
            Ok(Color::Rgb(r, g, b)) => Ok(Self(r, g, b)),
            _ => bail!("{text:?} isn't a colour like \"#39ff78\""),
        }
    }
}

/// How many colours the terminal can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    TrueColor,
    Ansi256,
}

impl Depth {
    /// From the environment: `COLORTERM`, then terminals known to show every colour.
    /// The rest get 256 colours, which every modern terminal can show.
    pub fn detect(var: impl Fn(&str) -> Option<String>) -> Self {
        let colorterm = var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm == "truecolor" || colorterm == "24bit" {
            return Self::TrueColor;
        }
        let program = var("TERM_PROGRAM").unwrap_or_default();
        let term = var("TERM").unwrap_or_default();
        let programs = ["iTerm.app", "WezTerm", "ghostty", "vscode", "WarpTerminal", "Hyper", "rio"];
        let terms = ["kitty", "ghostty", "wezterm", "alacritty", "direct"];
        if programs.contains(&program.as_str()) || terms.iter().any(|t| term.contains(t)) {
            return Self::TrueColor;
        }
        Self::Ansi256
    }

    fn color(self, Rgb(r, g, b): Rgb) -> Color {
        match self {
            Self::TrueColor => Color::Rgb(r, g, b),
            Self::Ansi256 => Color::Indexed(nearest_256(Rgb(r, g, b))),
        }
    }
}

/// The built-in themes, by the name a theme file's `base` uses, in the order `t` goes
/// through them: the light one last.
const BUILT_IN: [(&str, &str); 6] = [
    ("classic", include_str!("../assets/themes/classic.toml")),
    ("amber", include_str!("../assets/themes/amber.toml")),
    ("phosphor", include_str!("../assets/themes/phosphor.toml")),
    ("catppuccin", include_str!("../assets/themes/catppuccin.toml")),
    ("gruvbox", include_str!("../assets/themes/gruvbox.toml")),
    ("paper", include_str!("../assets/themes/paper.toml")),
];

/// The base of a theme file that names none: Phosphor's file sets every colour.
const BASE: &str = "phosphor";

/// Where Classic, the theme you start with, is among `themes` (the phone's page wears it
/// too when a link names none).
pub fn default_index(themes: &[Palette]) -> usize {
    themes.iter().position(|p| p.name.eq_ignore_ascii_case(DEFAULT_THEME)).unwrap_or(0)
}

/// The colours of one theme, as written in its file (`assets/themes/phosphor.toml` says
/// what each one is for). [`Theme`] is the same, ready to draw with.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub name: String,
    /// The built-in theme this one is, or starts from (its file's `base`), by its name in
    /// [`BUILT_IN`]: the colours the phone's player wears (see `termamp_app::share`).
    #[serde(skip)]
    pub base: &'static str,
    /// Painted behind everything. None: the terminal's own background.
    #[serde(deserialize_with = "or_terminal")]
    pub background: Option<Rgb>,
    /// Inside the boxes and popups: a step from the background, so they stand out from
    /// it. None: the background's (flat boxes).
    #[serde(default, deserialize_with = "or_terminal")]
    pub panel: Option<Rgb>,
    /// Ordinary text. None: the terminal's own text colour.
    #[serde(deserialize_with = "or_terminal")]
    pub text: Option<Rgb>,
    pub accent: Rgb,
    pub dim: Rgb,
    pub border: Rgb,
    pub border_focus: Rgb,
    pub selection: Rgb,
    pub selection_dim: Rgb,
    pub star: Rgb,
    pub matched: Rgb,
    pub warn: Rgb,
    pub error: Rgb,
    pub on_accent: Rgb,
    /// From the bottom of a bar to the top: two or more.
    pub equalizer: Vec<Rgb>,
    pub peak: Rgb,
}

impl Palette {
    /// Every other row of a list: the box's colour, a shade towards the text's. None
    /// with the terminal's own background.
    pub fn stripe(&self) -> Option<Rgb> {
        let panel = self.panel.or(self.background)?;
        Some(mix(panel, self.text.unwrap_or(Rgb(204, 204, 204)), STRIPE))
    }

    /// The border colour, faded: `toward_page` of the way to the page's colour.
    pub fn faded_border(&self, toward_page: f32) -> Rgb {
        mix(self.border, self.background.unwrap_or(Rgb(0, 0, 0)), toward_page)
    }

    /// The built-in themes, in the order of [`BUILT_IN`].
    pub fn builtin() -> Vec<Self> {
        static THEMES: LazyLock<Vec<Palette>> = LazyLock::new(|| {
            BUILT_IN.iter().map(|(_, text)| Palette::from_toml(text).expect("a built-in theme")).collect()
        });
        THEMES.clone()
    }

    /// A theme file: a `name`, optionally a built-in `base` to start from (Phosphor if
    /// left out), and the colours to change. Its colours are laid over the base's.
    pub fn from_toml(text: &str) -> Result<Self> {
        let mut theme: toml::Table = text.parse()?;
        if !theme.contains_key("name") {
            bail!("a theme needs a name");
        }
        let base = theme.remove("base");
        let base = base.as_ref().map_or(Some(BASE), toml::Value::as_str).unwrap_or_default();
        let (base_name, base) = BUILT_IN
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(base))
            .copied()
            .with_context(|| format!("there's no built-in theme called {base:?}"))?;
        let mut palette: toml::Table = base.parse()?;
        // A background of your own, with no panel colour: flat boxes, not the base's.
        if theme.contains_key("background") && !theme.contains_key("panel") {
            palette.remove("panel");
        }
        palette.extend(theme);
        let mut palette: Self = palette.try_into()?;
        // A built-in theme is its own base, and so is a file of yours named like one.
        let own = BUILT_IN.iter().find(|(name, _)| name.eq_ignore_ascii_case(&palette.name));
        palette.base = own.map_or(base_name, |(name, _)| name);
        if palette.equalizer.len() < 2 {
            bail!("equalizer needs at least two colours, bottom to top");
        }
        Ok(palette)
    }
}

/// `"terminal"` (or nothing) for the terminal's own colour, or a colour.
fn or_terminal<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Rgb>, D::Error> {
    match String::deserialize(from)?.as_str() {
        "" | "terminal" => Ok(None),
        text => Rgb::try_from(text.to_string()).map(Some).map_err(serde::de::Error::custom),
    }
}

/// The built-in themes, then any `*.toml` in `folder`, in name order. Problems with a
/// file come back as messages, and the file is skipped.
pub fn load_all(folder: &Path) -> (Vec<Palette>, Vec<String>) {
    let mut palettes = Palette::builtin();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else { return (palettes, problems) };
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    for path in paths {
        let loaded =
            std::fs::read_to_string(&path).map_err(anyhow::Error::from).and_then(|text| Palette::from_toml(&text));
        match loaded {
            Ok(palette) => {
                // A file named like a built-in theme replaces it.
                palettes.retain(|p| !p.name.eq_ignore_ascii_case(&palette.name));
                palettes.push(palette);
            }
            Err(error) => problems.push(format!("Theme {} skipped: {error:#}", path.display())),
        }
    }
    (palettes, problems)
}

/// A theme ready to draw with.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    pub background: Option<Color>,
    /// Inside the boxes and popups. None: the terminal's own background.
    pub panel: Option<Color>,
    /// `Color::Reset`: the terminal's own.
    pub text: Color,
    pub accent: Color,
    pub dim: Color,
    pub border: Color,
    pub border_focus: Color,
    /// The frames of the boxes you're not in, and the lines inside them.
    pub border_faint: Color,
    /// The scroll bars of the boxes you're not in: between their faint frame and the border.
    pub scroll: Color,
    pub selection: Color,
    pub selection_dim: Color,
    /// Every other row of a list. None: no stripes.
    pub stripe: Option<Color>,
    pub star: Color,
    pub matched: Color,
    pub warn: Color,
    pub error: Color,
    pub on_accent: Color,
    pub peak: Color,
    palette: Palette,
    depth: Depth,
}

/// How much of a colour shows through a popup; the rest is the background's.
const SEEN_THROUGH: f32 = 0.4;
/// How far a list's striped rows go from the box's colour towards the text's.
const STRIPE: f32 = 0.02;
/// How far the frames of the boxes you're not in go from the border colour to the page's.
const FAINT: f32 = 0.5;
/// And their scroll bars: half as far, so they show on the frame (about 1.2:1 against it).
const SCROLL: f32 = 0.25;
/// The afterglow at its brightest, as a share of the bar's own colour.
const AFTERGLOW: f32 = 0.45;
/// The least contrast between a QR code's dark and light squares.
const QR_CONTRAST: f64 = 7.0;

impl Theme {
    pub fn new(palette: &Palette, depth: Depth) -> Self {
        let c = |rgb| depth.color(rgb);
        Self {
            name: palette.name.clone(),
            background: palette.background.map(c),
            panel: palette.panel.or(palette.background).map(c),
            text: palette.text.map_or(Color::Reset, c),
            accent: c(palette.accent),
            dim: c(palette.dim),
            border: c(palette.border),
            border_focus: c(palette.border_focus),
            border_faint: c(palette.faded_border(FAINT)),
            scroll: c(palette.faded_border(SCROLL)),
            selection: c(palette.selection),
            selection_dim: c(palette.selection_dim),
            stripe: palette.stripe().map(c),
            star: c(palette.star),
            matched: c(palette.matched),
            warn: c(palette.warn),
            error: c(palette.error),
            on_accent: c(palette.on_accent),
            peak: c(palette.peak),
            palette: palette.clone(),
            depth,
        }
    }

    /// The colours behind a popup: most of the way to the background's, like a page
    /// dimmed under a dialog. A terminal can't make things see-through, so this is how
    /// it looks. The terminal's own colours can't be known: a theme of yours that uses
    /// them gets black and a light grey.
    pub fn faded(&self) -> Self {
        let p = &self.palette;
        let to = p.background.unwrap_or(Rgb(0, 0, 0));
        let fade = |rgb: Rgb| mix(to, rgb, SEEN_THROUGH);
        let faded = Palette {
            name: p.name.clone(),
            base: p.base,
            background: p.background,
            panel: p.panel,
            text: Some(fade(p.text.unwrap_or(Rgb(204, 204, 204)))),
            accent: fade(p.accent),
            dim: fade(p.dim),
            border: fade(p.border),
            border_focus: fade(p.border_focus),
            selection: fade(p.selection),
            selection_dim: fade(p.selection_dim),
            star: fade(p.star),
            matched: fade(p.matched),
            warn: fade(p.warn),
            error: fade(p.error),
            on_accent: fade(p.on_accent),
            equalizer: p.equalizer.iter().copied().map(fade).collect(),
            peak: fade(p.peak),
        };
        Self::new(&faded, self.depth)
    }

    /// The colours of what's behind a popup, if one is open: faded. Otherwise as they are.
    pub fn behind(&self, popup: bool) -> Self {
        if popup { self.faded() } else { self.clone() }
    }

    /// The colours it was made from, as RGB: for pictures (the globe in pixels).
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// The equalizer's colour at `height`, from 0 (bottom) to 1 (top).
    pub fn equalizer(&self, height: f32) -> Color {
        self.depth.color(self.equalizer_rgb(height))
    }

    pub(crate) fn equalizer_rgb(&self, height: f32) -> Rgb {
        let stops = &self.palette.equalizer;
        let position = height.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
        let i = (position.floor() as usize).min(stops.len() - 2);
        mix(stops[i], stops[i + 1], position - i as f32)
    }

    /// The afterglow where a bar has just fallen from: the bar's colour at that
    /// height, faded toward the box's. `strength` 1 is right above the bar, 0 where
    /// the afterglow ends.
    pub fn afterglow(&self, height: f32, strength: f32) -> Color {
        let inside = self.palette.panel.or(self.palette.background).unwrap_or(Rgb(0, 0, 0));
        self.depth.color(mix(self.equalizer_rgb(height), inside, 1.0 - AFTERGLOW * strength.clamp(0.0, 1.0)))
    }

    /// The built-in theme this one is or starts from, by its name in the theme files:
    /// the phone's player wears its colours.
    pub fn base(&self) -> &'static str {
        self.palette.base
    }

    /// The QR code's colours, the dark squares' and the light ones': the box's colour
    /// and the text's, the darker of the two for the dark squares (a dark theme's box,
    /// Paper's text). Black on white when they're less than 7:1 apart, so any phone
    /// reads it, or when a theme uses the terminal's own colours, which can't be known.
    pub fn qr_colours(&self) -> (Color, Color) {
        let p = &self.palette;
        let (dark, light) = match (p.panel.or(p.background), p.text) {
            (Some(a), Some(b)) if contrast(a, b) >= QR_CONTRAST => {
                if luminance(a) < luminance(b) {
                    (a, b)
                } else {
                    (b, a)
                }
            }
            _ => (Rgb(0, 0, 0), Rgb(255, 255, 255)),
        };
        (self.depth.color(dark), self.depth.color(light))
    }

    /// The accent colour, `amount` of the way (0 to 1) to the page's: the dot before
    /// termamp's name, pulsing while the radio plays.
    pub fn accent_toward_page(&self, amount: f32) -> Color {
        let page = self.palette.background.unwrap_or(Rgb(0, 0, 0));
        self.depth.color(mix(self.palette.accent, page, amount.clamp(0.0, 1.0)))
    }
}

/// How bright a colour looks, as WCAG measures it: from 0 (black) to 1 (white).
fn luminance(Rgb(r, g, b): Rgb) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The contrast between two colours, as WCAG measures it: from 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colour `t` of the way (0 to 1) from `a` to `b`.
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Rgb(one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
}

impl Default for Theme {
    fn default() -> Self {
        let themes = Palette::builtin();
        Self::new(&themes[default_index(&themes)], Depth::TrueColor)
    }
}

/// The closest of the 240 standard colours (the 6×6×6 cube and the grey ramp) in a
/// 256-colour terminal. The first 16 are left out: terminals redefine them.
pub fn nearest_256(Rgb(r, g, b): Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |v: u8| LEVELS.iter().enumerate().min_by_key(|(_, l)| l.abs_diff(v)).map_or(0, |(i, _)| i);
    let distance = |Rgb(r2, g2, b2): Rgb| {
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        // Eyes are most sensitive to green and least to blue.
        2 * d(r, r2) + 4 * d(g, g2) + 3 * d(b, b2)
    };
    let (ri, gi, bi) = (level(r), level(g), level(b));
    let cube = Rgb(LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let grey_index = ((u32::from(r) + u32::from(g) + u32::from(b)) / 3).saturating_sub(3) / 10;
    let grey_index = grey_index.min(23) as u8;
    let grey = 8 + 10 * grey_index;
    if distance(Rgb(grey, grey, grey)) < distance(cube) {
        232 + grey_index
    } else {
        16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Palette {
        Palette::builtin().into_iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn has_six_built_in_themes() {
        let names: Vec<_> = Palette::builtin().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Classic", "Amber", "Phosphor", "Catppuccin", "Gruvbox", "Paper"], "the light one last");
        assert_eq!(names[default_index(&Palette::builtin())], "Classic", "the one you start with");
        for ((key, _), name) in BUILT_IN.iter().zip(&names) {
            assert!(key.eq_ignore_ascii_case(name), "{key} is called {name}");
        }
        let phosphor = named("Phosphor");
        assert_eq!((phosphor.accent, phosphor.panel), (Rgb(57, 255, 120), Some(Rgb(11, 15, 12))));
        assert_eq!(named("Amber").text, Some(Rgb(242, 232, 216)), "its own, over its base's");
        assert_eq!(named("Classic").equalizer.len(), 4);
    }

    #[test]
    fn built_in_colours_read_on_the_page_the_boxes_and_the_selected_rows() {
        // 4.5:1 for text, 3:1 for the star (a symbol). Rows have the text colours and
        // the star; the error shows only in the header, on the page.
        for p in Palette::builtin() {
            let page = p.background.expect("the built-in themes paint their own page");
            let panel = p.panel.expect("and their own boxes");
            let text = p.text.expect("and their own text");
            let backgrounds = [
                ("the page", page),
                ("a box", panel),
                ("a striped row", p.stripe().unwrap()),
                ("the selected row", p.selection),
                ("a faint row", p.selection_dim),
            ];
            let colours = [
                ("text", text, 4.5),
                ("dim", p.dim, 4.5),
                ("accent", p.accent, 4.5),
                ("matched", p.matched, 4.5),
                ("warn", p.warn, 4.5),
                ("star", p.star, 3.0),
            ];
            for ((what, colour, needed), (on, background)) in colours.iter().flat_map(|c| backgrounds.map(|b| (*c, b)))
            {
                let ratio = contrast(colour, background);
                assert!(ratio >= needed, "{}'s {what}: {ratio:.2}:1 on {on}, {needed} needed", p.name);
            }
            let ratio = contrast(p.error, page);
            assert!(ratio >= 4.5, "{}'s error: {ratio:.2}:1 on the page", p.name);
            // Every box has a frame: the one you're in shows by 3:1 against the others.
            let ratio = contrast(p.border_focus, p.faded_border(FAINT));
            assert!(ratio >= 3.0, "{}'s focus frame: {ratio:.2}:1 against a faint one", p.name);
        }
    }

    #[test]
    fn qr_codes_take_the_themes_colours() {
        let rgb = |colour| match colour {
            Color::Rgb(r, g, b) => Rgb(r, g, b),
            other => panic!("{other:?}"),
        };
        let black_on_white = (Color::Rgb(0, 0, 0), Color::Rgb(255, 255, 255));
        for p in Palette::builtin() {
            let colours = Theme::new(&p, Depth::TrueColor).qr_colours();
            assert_ne!(colours, black_on_white, "{} keeps its own colours", p.name);
            let (dark, light) = (rgb(colours.0), rgb(colours.1));
            assert!(luminance(dark) < luminance(light), "{}: dark squares on light", p.name);
            let ratio = contrast(dark, light);
            assert!(ratio >= QR_CONTRAST, "{}'s QR code: {ratio:.2}:1", p.name);
        }
        let colours = |p: &Palette| Theme::new(p, Depth::TrueColor).qr_colours();
        let (phosphor, paper) = (named("Phosphor"), named("Paper"));
        assert_eq!(colours(&phosphor), (rgb_colour(phosphor.panel), rgb_colour(phosphor.text)), "the box, the text");
        assert_eq!(colours(&paper), (rgb_colour(paper.text), rgb_colour(paper.panel)), "Paper the other way round");
        let own = Palette::from_toml("name = \"x\"\ntext = \"terminal\"").unwrap();
        assert_eq!(colours(&own), black_on_white, "the terminal's own text");
        let grey = Palette::from_toml("name = \"x\"\nbackground = \"#303030\"\ntext = \"#909090\"").unwrap();
        assert_eq!(colours(&grey), black_on_white, "too close");
    }

    #[test]
    fn the_web_player_wears_the_same_colours() {
        // termamp.com's stylesheet: the default in `:root`, each other theme in its own block.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/style.css");
        let css = std::fs::read_to_string(path).expect("web/style.css");
        for p in Palette::builtin() {
            let selector =
                if p.base == DEFAULT_THEME { ":root {".to_string() } else { format!("[data-theme=\"{}\"] {{", p.base) };
            let block = css.split_once(&selector).map(|(_, rest)| rest.split('}').next().unwrap_or_default());
            let block = block.unwrap_or_else(|| panic!("no {selector} in style.css"));
            let colour = |name: &str| {
                let line = block.lines().find_map(|line| line.trim().strip_prefix(&format!("--{name}: ")));
                let value = line.unwrap_or_else(|| panic!("{}: no --{name}", p.name)).trim_end_matches(';');
                Rgb::try_from(value.to_string()).unwrap()
            };
            let expected = [
                ("page", p.background.unwrap()),
                ("box", p.panel.unwrap()),
                ("text", p.text.unwrap()),
                ("weak", p.dim),
                ("accent", p.accent),
                ("on-accent", p.on_accent),
                ("line", p.border),
                ("focus", p.border_focus),
                ("selection", p.selection),
                ("spot", p.matched),
                ("land", Theme::new(&p, Depth::TrueColor).equalizer_rgb(0.4)),
                ("warn", p.warn),
            ];
            for (name, rgb) in expected {
                assert_eq!(colour(name), rgb, "{}'s --{name} in style.css", p.name);
            }
        }
    }

    fn rgb_colour(rgb: Option<Rgb>) -> Color {
        let Rgb(r, g, b) = rgb.unwrap();
        Color::Rgb(r, g, b)
    }

    #[test]
    fn picks_the_nearest_of_256_colours() {
        assert_eq!(nearest_256(Rgb(0, 0, 0)), 16);
        assert_eq!(nearest_256(Rgb(255, 255, 255)), 231);
        assert_eq!(nearest_256(Rgb(0, 255, 0)), 46);
        assert_eq!(nearest_256(Rgb(128, 128, 128)), 244, "greys use the grey ramp");
        let phosphor = nearest_256(Rgb(57, 255, 120));
        assert!((16..232).contains(&phosphor), "a green from the cube: {phosphor}");
    }

    #[test]
    fn detects_colour_depth() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
        };
        assert_eq!(Depth::detect(env(&[("COLORTERM", "truecolor")])), Depth::TrueColor);
        assert_eq!(Depth::detect(env(&[("TERM_PROGRAM", "ghostty")])), Depth::TrueColor);
        let apple = env(&[("TERM_PROGRAM", "Apple_Terminal"), ("TERM", "xterm-256color")]);
        assert_eq!(Depth::detect(apple), Depth::Ansi256);
    }

    #[test]
    fn reads_theme_files() {
        let text = "name = \"Mine\"\nbase = \"classic\"\naccent = \"#ff0000\"\nbackground = \"terminal\"\n\
                    equalizer = [\"#000000\", \"#ffffff\"]\n";
        let palette = Palette::from_toml(text).unwrap();
        assert_eq!(palette.name, "Mine");
        assert_eq!(palette.accent, Rgb(255, 0, 0));
        assert_eq!(palette.star, named("Classic").star, "the rest comes from the base");
        assert_eq!(palette.text, named("Classic").text);
        assert_eq!(palette.background, None, "\"terminal\" for the terminal's own");
        assert_eq!(palette.panel, None, "a background of its own: flat boxes, not the base's");
        let boxed = Palette::from_toml("name = \"x\"\nbase = \"gruvbox\"\naccent = \"#ff0000\"").unwrap();
        assert_eq!((boxed.background, boxed.panel), (named("Gruvbox").background, named("Gruvbox").panel));
        assert_eq!(Palette::from_toml("name = \"x\"").unwrap().accent, named("Phosphor").accent, "no base: Phosphor");
        assert_eq!(
            (palette.base, boxed.base, named("Amber").base, named("Phosphor").base),
            ("classic", "gruvbox", "amber", "phosphor")
        );
        assert_eq!(Palette::from_toml("name = \"x\"").unwrap().base, "phosphor");

        assert!(Palette::from_toml("name = \"x\"\naccent = \"green\"").is_err());
        assert!(Palette::from_toml("name = \"x\"\nacent = \"#ffffff\"").is_err(), "typos are caught");
        assert!(Palette::from_toml("name = \"x\"\nbase = \"nope\"").is_err());
        assert!(Palette::from_toml("name = \"x\"\nequalizer = [\"#000000\"]").is_err());
        assert!(Palette::from_toml("accent = \"#ffffff\"").is_err(), "a theme needs a name");
    }

    #[test]
    fn grades_the_equalizer() {
        let theme = Theme::new(&named("Classic"), Depth::TrueColor);
        assert_eq!(theme.equalizer(0.0), Color::Rgb(0, 170, 30));
        assert_eq!(theme.equalizer(1.0), Color::Rgb(245, 60, 0));
        let theme256 = Theme::new(&named("Phosphor"), Depth::Ansi256);
        assert!(matches!(theme256.accent, Color::Indexed(_)));
        assert!(matches!(theme256.equalizer(0.5), Color::Indexed(_)));
    }
}
