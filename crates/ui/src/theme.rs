//! Colours. The default is phosphor green on the terminal's own background, a nod to
//! Winamp and old green-screen terminals. More themes are built in, you can add your
//! own as TOML files, and terminals with only 256 colours get the nearest match.

use std::path::Path;

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::Deserialize;

/// Red, green, blue.
pub type Rgb = (u8, u8, u8);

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

    fn color(self, (r, g, b): Rgb) -> Color {
        match self {
            Self::TrueColor => Color::Rgb(r, g, b),
            Self::Ansi256 => Color::Indexed(nearest_256((r, g, b))),
        }
    }
}

/// The colours of one theme, as written. [`Theme`] is the same, ready to draw with.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub name: String,
    /// Painted behind everything. None: the terminal's own background.
    pub background: Option<Rgb>,
    /// Ordinary text. None: the terminal's own text colour.
    pub text: Option<Rgb>,
    /// Focused selection, the LIVE badge, the song title, keys.
    pub accent: Rgb,
    /// Secondary text: counts, codecs, hints.
    pub dim: Rgb,
    pub border: Rgb,
    /// The frame of the column you're in.
    pub border_focus: Rgb,
    /// Selected row in the column you're in.
    pub selection: Rgb,
    /// Selected rows in the other columns (the path you took), and quiet badges.
    pub selection_dim: Rgb,
    /// Favorite stars.
    pub star: Rgb,
    /// Letters that match the search.
    pub matched: Rgb,
    pub warn: Rgb,
    pub error: Rgb,
    /// Text on the accent colour (the LIVE badge, buttons).
    pub on_accent: Rgb,
    /// The equalizer's colours from the bottom of a bar to the top: two or more.
    pub equalizer: Vec<Rgb>,
    /// The little marks where bars peaked a moment ago.
    pub peak: Rgb,
}

impl Palette {
    /// Phosphor green, the default.
    pub fn phosphor() -> Self {
        Self {
            name: "Phosphor".into(),
            background: None,
            text: None,
            accent: (57, 255, 120),
            dim: (108, 148, 118),
            border: (38, 78, 50),
            border_focus: (40, 170, 90),
            selection: (18, 58, 32),
            selection_dim: (22, 36, 27),
            star: (255, 196, 46),
            matched: (255, 196, 46),
            warn: (240, 200, 90),
            error: (255, 98, 88),
            on_accent: (4, 24, 10),
            equalizer: vec![(26, 96, 52), (40, 190, 95), (57, 255, 120)],
            peak: (180, 240, 195),
        }
    }

    /// Amber monochrome, like the other classic terminal.
    pub fn amber() -> Self {
        Self {
            name: "Amber".into(),
            accent: (255, 176, 0),
            dim: (170, 130, 64),
            border: (84, 60, 22),
            border_focus: (196, 134, 20),
            selection: (62, 42, 8),
            selection_dim: (38, 28, 12),
            star: (255, 232, 150),
            matched: (255, 240, 190),
            warn: (255, 214, 120),
            error: (255, 104, 80),
            on_accent: (32, 18, 0),
            equalizer: vec![(110, 72, 8), (210, 140, 0), (255, 190, 40)],
            peak: (255, 228, 170),
            ..Self::phosphor()
        }
    }

    /// A 90s desktop player: green text on black, blue selection, and bars that go
    /// from green through yellow to red.
    pub fn classic() -> Self {
        Self {
            name: "Classic".into(),
            background: Some((14, 14, 22)),
            text: Some((200, 204, 214)),
            accent: (0, 232, 40),
            dim: (128, 132, 150),
            border: (62, 64, 84),
            border_focus: (150, 152, 172),
            selection: (16, 28, 120),
            selection_dim: (28, 30, 52),
            star: (255, 214, 0),
            matched: (255, 214, 0),
            warn: (255, 200, 0),
            error: (255, 70, 50),
            on_accent: (0, 0, 0),
            equalizer: vec![(0, 170, 30), (0, 232, 40), (230, 230, 0), (245, 60, 0)],
            peak: (210, 212, 222),
        }
    }

    /// Light: dark green on paper.
    pub fn paper() -> Self {
        Self {
            name: "Paper".into(),
            background: Some((246, 243, 234)),
            text: Some((38, 46, 40)),
            accent: (18, 120, 56),
            dim: (106, 120, 108),
            border: (196, 204, 194),
            border_focus: (72, 150, 96),
            selection: (212, 234, 216),
            selection_dim: (232, 236, 226),
            star: (200, 130, 0),
            matched: (200, 110, 0),
            warn: (170, 110, 0),
            error: (192, 40, 30),
            on_accent: (246, 243, 234),
            equalizer: vec![(150, 200, 164), (60, 160, 96), (18, 120, 56)],
            peak: (60, 90, 70),
        }
    }

    /// Catppuccin Mocha (catppuccin.com, MIT).
    pub fn catppuccin() -> Self {
        Self {
            name: "Catppuccin".into(),
            background: Some((30, 30, 46)),
            text: Some((205, 214, 244)),
            accent: (166, 227, 161),
            dim: (127, 132, 156),
            border: (69, 71, 90),
            border_focus: (148, 226, 213),
            selection: (49, 50, 68),
            selection_dim: (36, 36, 54),
            star: (249, 226, 175),
            matched: (250, 179, 135),
            warn: (250, 179, 135),
            error: (243, 139, 168),
            on_accent: (17, 17, 27),
            equalizer: vec![(116, 199, 236), (148, 226, 213), (166, 227, 161)],
            peak: (245, 224, 220),
        }
    }

    /// Gruvbox dark (github.com/morhetz/gruvbox, MIT).
    pub fn gruvbox() -> Self {
        Self {
            name: "Gruvbox".into(),
            background: Some((40, 40, 40)),
            text: Some((235, 219, 178)),
            accent: (184, 187, 38),
            dim: (146, 131, 116),
            border: (80, 73, 69),
            border_focus: (152, 151, 26),
            selection: (60, 56, 54),
            selection_dim: (50, 48, 47),
            star: (250, 189, 47),
            matched: (254, 128, 25),
            warn: (254, 128, 25),
            error: (251, 73, 52),
            on_accent: (40, 40, 40),
            equalizer: vec![(104, 157, 106), (184, 187, 38), (250, 189, 47)],
            peak: (235, 219, 178),
        }
    }

    pub fn builtin() -> Vec<Self> {
        vec![Self::phosphor(), Self::amber(), Self::classic(), Self::paper(), Self::catppuccin(), Self::gruvbox()]
    }

    /// A theme file: a `name`, optionally a built-in `base` to start from (Phosphor
    /// if left out), and any colours to change, as `"#rrggbb"`.
    pub fn from_toml(text: &str, builtin: &[Self]) -> Result<Self> {
        let file: ThemeFile = toml::from_str(text)?;
        let mut palette = match &file.base {
            Some(base) => builtin
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(base))
                .cloned()
                .with_context(|| format!("there's no built-in theme called {base:?}"))?,
            None => Self::phosphor(),
        };
        palette.name = file.name;
        let colors = [
            (&file.accent, &mut palette.accent),
            (&file.dim, &mut palette.dim),
            (&file.border, &mut palette.border),
            (&file.border_focus, &mut palette.border_focus),
            (&file.selection, &mut palette.selection),
            (&file.selection_dim, &mut palette.selection_dim),
            (&file.star, &mut palette.star),
            (&file.matched, &mut palette.matched),
            (&file.warn, &mut palette.warn),
            (&file.error, &mut palette.error),
            (&file.on_accent, &mut palette.on_accent),
            (&file.peak, &mut palette.peak),
        ];
        for (value, slot) in colors {
            if let Some(value) = value {
                *slot = parse_hex(value)?;
            }
        }
        for (value, slot) in [(&file.background, &mut palette.background), (&file.text, &mut palette.text)] {
            match value.as_deref() {
                None => {}
                Some("" | "terminal") => *slot = None,
                Some(value) => *slot = Some(parse_hex(value)?),
            }
        }
        if let Some(colors) = &file.equalizer {
            if colors.len() < 2 {
                bail!("equalizer needs at least two colours, bottom to top");
            }
            palette.equalizer = colors.iter().map(|c| parse_hex(c)).collect::<Result<_>>()?;
        }
        Ok(palette)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: String,
    base: Option<String>,
    background: Option<String>,
    text: Option<String>,
    accent: Option<String>,
    dim: Option<String>,
    border: Option<String>,
    border_focus: Option<String>,
    selection: Option<String>,
    selection_dim: Option<String>,
    star: Option<String>,
    matched: Option<String>,
    warn: Option<String>,
    error: Option<String>,
    on_accent: Option<String>,
    equalizer: Option<Vec<String>>,
    peak: Option<String>,
}

fn parse_hex(text: &str) -> Result<Rgb> {
    let hex = text.trim().trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("x"), 16);
    match (hex.len(), channel(0), channel(2), channel(4)) {
        (6, Ok(r), Ok(g), Ok(b)) => Ok((r, g, b)),
        _ => bail!("{text:?} isn't a colour like \"#39ff78\""),
    }
}

/// The built-in themes, then any `*.toml` in `folder`, in name order. Problems with a
/// file come back as messages, and the file is skipped.
pub fn load_all(folder: &Path) -> (Vec<Palette>, Vec<String>) {
    let mut palettes = Palette::builtin();
    let builtin = palettes.clone();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else { return (palettes, problems) };
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    for path in paths {
        let loaded = std::fs::read_to_string(&path)
            .map_err(anyhow::Error::from)
            .and_then(|text| Palette::from_toml(&text, &builtin));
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
    /// `Color::Reset`: the terminal's own.
    pub text: Color,
    pub accent: Color,
    pub dim: Color,
    pub border: Color,
    pub border_focus: Color,
    pub selection: Color,
    pub selection_dim: Color,
    pub star: Color,
    pub matched: Color,
    pub warn: Color,
    pub error: Color,
    pub on_accent: Color,
    pub peak: Color,
    equalizer: Vec<Rgb>,
    depth: Depth,
}

impl Theme {
    pub fn new(palette: &Palette, depth: Depth) -> Self {
        let c = |rgb| depth.color(rgb);
        Self {
            name: palette.name.clone(),
            background: palette.background.map(c),
            text: palette.text.map_or(Color::Reset, c),
            accent: c(palette.accent),
            dim: c(palette.dim),
            border: c(palette.border),
            border_focus: c(palette.border_focus),
            selection: c(palette.selection),
            selection_dim: c(palette.selection_dim),
            star: c(palette.star),
            matched: c(palette.matched),
            warn: c(palette.warn),
            error: c(palette.error),
            on_accent: c(palette.on_accent),
            peak: c(palette.peak),
            equalizer: palette.equalizer.clone(),
            depth,
        }
    }

    /// The equalizer's colour at `height`, from 0 (bottom) to 1 (top).
    pub fn equalizer(&self, height: f32) -> Color {
        let stops = &self.equalizer;
        let position = height.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
        let i = (position.floor() as usize).min(stops.len() - 2);
        let t = position - i as f32;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        let (from, to) = (stops[i], stops[i + 1]);
        self.depth.color((mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2)))
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(&Palette::phosphor(), Depth::TrueColor)
    }
}

/// The closest of the 240 standard colours (the 6×6×6 cube and the grey ramp) in a
/// 256-colour terminal. The first 16 are left out: terminals redefine them.
pub fn nearest_256((r, g, b): Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |v: u8| LEVELS.iter().enumerate().min_by_key(|(_, l)| l.abs_diff(v)).map_or(0, |(i, _)| i);
    let distance = |(r2, g2, b2): Rgb| {
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        // Eyes are most sensitive to green and least to blue.
        2 * d(r, r2) + 4 * d(g, g2) + 3 * d(b, b2)
    };
    let (ri, gi, bi) = (level(r), level(g), level(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let grey_index = ((u32::from(r) + u32::from(g) + u32::from(b)) / 3).saturating_sub(3) / 10;
    let grey_index = grey_index.min(23) as u8;
    let grey = 8 + 10 * grey_index;
    if distance((grey, grey, grey)) < distance(cube) {
        232 + grey_index
    } else {
        16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_nearest_of_256_colours() {
        assert_eq!(nearest_256((0, 0, 0)), 16);
        assert_eq!(nearest_256((255, 255, 255)), 231);
        assert_eq!(nearest_256((0, 255, 0)), 46);
        assert_eq!(nearest_256((128, 128, 128)), 244, "greys use the grey ramp");
        let phosphor = nearest_256((57, 255, 120));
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
        let builtin = Palette::builtin();
        let text = "name = \"Mine\"\nbase = \"amber\"\naccent = \"#ff0000\"\nbackground = \"terminal\"\n\
                    equalizer = [\"#000000\", \"#ffffff\"]\n";
        let palette = Palette::from_toml(text, &builtin).unwrap();
        assert_eq!(palette.name, "Mine");
        assert_eq!(palette.accent, (255, 0, 0));
        assert_eq!(palette.star, Palette::amber().star, "the rest comes from the base");
        assert_eq!(palette.background, None);

        assert!(Palette::from_toml("name = \"x\"\naccent = \"green\"", &builtin).is_err());
        assert!(Palette::from_toml("name = \"x\"\nacent = \"#ffffff\"", &builtin).is_err(), "typos are caught");
        assert!(Palette::from_toml("name = \"x\"\nbase = \"nope\"", &builtin).is_err());
    }

    #[test]
    fn grades_the_equalizer() {
        let theme = Theme::new(&Palette::classic(), Depth::TrueColor);
        assert_eq!(theme.equalizer(0.0), Color::Rgb(0, 170, 30));
        assert_eq!(theme.equalizer(1.0), Color::Rgb(245, 60, 0));
        let theme256 = Theme::new(&Palette::phosphor(), Depth::Ansi256);
        assert!(matches!(theme256.accent, Color::Indexed(_)));
        assert!(matches!(theme256.equalizer(0.5), Color::Indexed(_)));
    }
}
