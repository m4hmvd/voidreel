//! Color themes: OpenCode's 47 palettes (see `themes.rs`), each in a light and a dark variant,
//! and the palette the current frame draws with.

use std::cell::Cell;

pub(crate) use crate::themes::THEMES;

/// One variant of a theme, as `0xRRGGBB` colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    /// The page.
    pub bg: u32,
    /// Raised surfaces: cards, popovers, the transport.
    pub panel: u32,
    pub hover: u32,
    /// Headings and primary text.
    pub text: u32,
    /// Body text.
    pub body: u32,
    /// Hints and secondary labels.
    pub faint: u32,
    pub icon: u32,
    /// Hairlines and empty tracks.
    pub line: u32,
    /// The one accent: progress, what is switched on, focus.
    pub accent: u32,
    pub warn: u32,
    pub good: u32,
    pub bad: u32,
    /// Three syntax colors, for the swatches in the theme picker.
    pub keyword: u32,
    pub string: u32,
    pub kind: u32,
}

pub(crate) struct ThemeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

impl ThemeDef {
    pub(crate) fn palette(&self, dark: bool) -> Palette {
        if dark { self.dark } else { self.light }
    }
}

/// Light, dark, or whatever Windows is set to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    pub(crate) const ALL: [Mode; 3] = [Mode::System, Mode::Light, Mode::Dark];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::System => "System",
            Mode::Light => "Light",
            Mode::Dark => "Dark",
        }
    }

    pub(crate) fn code(self) -> u64 {
        self as u64
    }

    pub(crate) fn from_code(code: u64) -> Self {
        Self::ALL.get(code as usize).copied().unwrap_or_default()
    }

    pub(crate) fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Mode::System => system_dark,
            Mode::Light => false,
            Mode::Dark => true,
        }
    }
}

pub(crate) const DEFAULT_THEME: &str = "oc-2";

/// The theme with `id`, or OpenCode's own when there is none.
pub(crate) fn find(id: &str) -> &'static ThemeDef {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

thread_local! {
    static CURRENT: Cell<(Palette, bool)> = const { Cell::new((THEMES_FALLBACK, true)) };
}

/// Used before the first frame picks a theme.
const THEMES_FALLBACK: Palette = Palette {
    bg: 0x151515,
    panel: 0x191919,
    hover: 0x282828,
    text: 0xededed,
    body: 0xa0a0a0,
    faint: 0x707070,
    icon: 0x7e7e7e,
    line: 0x343434,
    accent: 0x1456f7,
    warn: 0xc78b05,
    good: 0x6bd586,
    bad: 0xf17471,
    keyword: 0xf799c6,
    string: 0x96e3a6,
    kind: 0x9e99f7,
};

/// Makes `palette` the one this frame draws with.
pub(crate) fn set(palette: Palette, dark: bool) {
    CURRENT.with(|c| c.set((palette, dark)));
}

pub(crate) fn get() -> Palette {
    CURRENT.with(|c| c.get().0)
}

pub(crate) fn is_dark() -> bool {
    CURRENT.with(|c| c.get().1)
}

/// `a` moved `t` of the way to `b`, per channel.
pub(crate) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
        ((x + (y - x) * t).round().clamp(0.0, 255.0) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_a_unique_id_and_readable_text() {
        assert_eq!(THEMES.len(), 47);
        let mut ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 47);
        let luma = |c: u32| {
            0.2126 * ((c >> 16) & 0xff) as f32
                + 0.7152 * ((c >> 8) & 0xff) as f32
                + 0.0722 * (c & 0xff) as f32
        };
        for t in &THEMES {
            for dark in [false, true] {
                let p = t.palette(dark);
                assert!(
                    (luma(p.text) - luma(p.bg)).abs() > 60.0,
                    "{} ({dark}) text stands out from its page",
                    t.name
                );
            }
        }
    }

    #[test]
    fn finds_themes_and_falls_back() {
        assert_eq!(find("dracula").name, "Dracula");
        assert_eq!(find("no such theme").id, DEFAULT_THEME);
        assert_eq!(Mode::from_code(Mode::Light.code()), Mode::Light);
        assert!(!Mode::Light.is_dark(true) && Mode::System.is_dark(true));
    }

    #[test]
    fn mixes_channels() {
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x808080);
        assert_eq!(mix(0x102030, 0x102030, 0.7), 0x102030);
    }
}
