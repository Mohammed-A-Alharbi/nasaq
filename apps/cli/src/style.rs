//! Brand colours for terminal output, from `brand/tokens.json` (Night and Day roles).
//!
//! Output goes through `anstream`, which drops the colours when the stream is not a terminal,
//! honours `NO_COLOR` / `CLICOLOR_FORCE`, and handles the Windows console.

use std::sync::OnceLock;

use anstyle::{Effects, RgbColor, Style};

/// Which brand theme to colour for: Night suits dark terminals, Day light ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum Theme {
    #[default]
    Night,
    Day,
}

/// When to use colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum ColorWhen {
    /// Colour when writing to a terminal and `NO_COLOR` is not set.
    #[default]
    Auto,
    Always,
    Never,
}

/// Text styles by role. Text itself keeps the terminal's own colour.
pub struct Palette {
    pub primary: Style,
    pub dot: Style,
    pub muted: Style,
    pub subtle: Style,
    pub success: Style,
    pub warning: Style,
    pub danger: Style,
    pub info: Style,
    pub bold: Style,
}

/// Role hex values, `[night, day]`. A test checks them against brand/tokens.json.
const ROLES: [(&str, [u32; 2]); 8] = [
    ("primary", [0xCDDFA0, 0x335145]),
    ("dot", [0xCDDFA0, 0x9DB65C]),
    ("textMuted", [0xA8A5A1, 0x55584F]),
    ("textSubtle", [0x7B7774, 0x80857A]),
    ("success", [0x8FD3A0, 0x2E7D4F]),
    ("warning", [0xE8B95A, 0x96600A]),
    ("danger", [0xF28E7C, 0xB8402D]),
    ("info", [0x94B4F5, 0x2D5FB8]),
];

fn fg(hex: u32) -> Style {
    let [_, r, g, b] = hex.to_be_bytes();
    Style::new().fg_color(Some(RgbColor(r, g, b).into()))
}

impl Palette {
    fn new(theme: Theme) -> Self {
        let i = usize::from(theme == Theme::Day);
        let c = |n: usize| fg(ROLES[n].1[i]);
        Self {
            primary: c(0),
            dot: c(1),
            muted: c(2),
            subtle: c(3),
            success: c(4),
            warning: c(5),
            danger: c(6),
            info: c(7),
            bold: Style::new().effects(Effects::BOLD),
        }
    }
}

static PALETTE: OnceLock<Palette> = OnceLock::new();

/// Set the theme and colour choice once, at start-up.
pub fn init(theme: Theme, when: ColorWhen) {
    let choice = match when {
        ColorWhen::Auto => anstream::ColorChoice::Auto,
        ColorWhen::Always => anstream::ColorChoice::Always,
        ColorWhen::Never => anstream::ColorChoice::Never,
    };
    choice.write_global();
    let _ = PALETTE.set(Palette::new(theme));
}

/// The palette chosen at start-up (Night if `init` was not called).
pub fn p() -> &'static Palette {
    PALETTE.get_or_init(|| Palette::new(Theme::Night))
}

/// `text` in `style`, reset afterwards.
pub fn paint(style: Style, text: impl std::fmt::Display) -> String {
    format!("{style}{text}{style:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_match_brand_tokens() {
        let tokens: serde_json::Value =
            serde_json::from_str(include_str!("../../../brand/tokens.json")).expect("tokens.json parses");
        for (role, [night, day]) in ROLES {
            for (scheme, want) in [("dark", night), ("light", day)] {
                let have = tokens["color"][scheme][role].as_str().unwrap_or_else(|| panic!("{scheme}.{role} missing"));
                assert_eq!(have.to_ascii_uppercase(), format!("#{want:06X}"), "{scheme}.{role}");
            }
        }
    }

    #[test]
    fn paint_wraps_and_resets() {
        let s = paint(fg(0x335145), "hi");
        assert!(s.starts_with("\x1b[38;2;51;81;69m"), "{s:?}");
        assert!(s.ends_with("hi\x1b[0m"), "{s:?}");
    }
}
