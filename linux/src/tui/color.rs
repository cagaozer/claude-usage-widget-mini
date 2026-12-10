// SPDX-License-Identifier: GPL-3.0-or-later
//! Colours for terminals of different depth. The shared palette is true colour; a terminal
//! that can't show it gets the nearest xterm-256 index, or failing that the nearest of the
//! basic ANSI colours (bars green, yellow or red; background black; text white).

use ratatui::style::Color;
use usage_core::layout::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    True,
    Indexed,
    Basic,
}

impl ColorMode {
    /// From the environment (`COLORTERM`, `TERM`).
    pub fn detect() -> ColorMode {
        let get = |k: &str| std::env::var(k).ok();
        ColorMode::from_vars(get("COLORTERM").as_deref(), get("TERM").as_deref())
    }

    /// `COLORTERM` of truecolor/24bit means true colour; a `TERM` with `256color` means the
    /// 256-colour palette; anything else gets the basic colours.
    pub fn from_vars(colorterm: Option<&str>, term: Option<&str>) -> ColorMode {
        let lower = |s: Option<&str>| s.unwrap_or("").to_ascii_lowercase();
        let ct = lower(colorterm);
        if ct.contains("truecolor") || ct.contains("24bit") {
            ColorMode::True
        } else if lower(term).contains("256color") {
            ColorMode::Indexed
        } else {
            ColorMode::Basic
        }
    }

    /// The terminal colour for a palette colour.
    pub fn map(self, (r, g, b): Rgb) -> Color {
        match self {
            ColorMode::True => Color::Rgb(r, g, b),
            ColorMode::Indexed => Color::Indexed(nearest_256(r, g, b)),
            ColorMode::Basic => nearest_basic(r, g, b),
        }
    }
}

fn dist((r1, g1, b1): Rgb, (r2, g2, b2): Rgb) -> i32 {
    let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
    d(r1, r2) + d(g1, g2) + d(b1, b2)
}

/// Nearest of the xterm-256 colour cube (16..=231) and grey ramp (232..=255).
fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let step = |v: u8| (0..6).min_by_key(|&i| (LEVELS[i] as i32 - v as i32).abs()).unwrap();
    let (ri, gi, bi) = (step(r), step(g), step(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let cube_index = 16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8;
    // Grey ramp: 8, 18, ... 238.
    let avg = (r as i32 + g as i32 + b as i32) / 3;
    let gi = ((avg - 8 + 5) / 10).clamp(0, 23);
    let grey_v = (8 + 10 * gi) as u8;
    if dist((r, g, b), (grey_v, grey_v, grey_v)) < dist((r, g, b), cube) {
        232 + gi as u8
    } else {
        cube_index
    }
}

/// Nearest basic ANSI colour. Greys by lightness (black, dark grey, white); anything with
/// a hue by the closest of red, green, yellow, blue, magenta, cyan.
fn nearest_basic(r: u8, g: u8, b: u8) -> Color {
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi - lo < 40 {
        let l = (r as u32 + g as u32 + b as u32) / 3;
        return match l {
            0..=63 => Color::Black,
            64..=169 => Color::DarkGray,
            _ => Color::White,
        };
    }
    // Orange and brown (hue 20-75 degrees) are the amber bars: the nearest basic colour by
    // distance would be red for the dark orange of the light palette, so they go to yellow.
    let (rf, gf, bf) = (r as f32, g as f32, b as f32);
    let span = (hi - lo) as f32;
    let hue = if hi == r {
        ((gf - bf) / span).rem_euclid(6.0) * 60.0
    } else if hi == g {
        ((bf - rf) / span + 2.0) * 60.0
    } else {
        ((rf - gf) / span + 4.0) * 60.0
    };
    if (20.0..75.0).contains(&hue) {
        return Color::Yellow;
    }
    const HUES: [(Color, Rgb); 6] = [
        (Color::Red, (205, 0, 0)),
        (Color::Green, (0, 205, 0)),
        (Color::Yellow, (205, 205, 0)),
        (Color::Blue, (0, 0, 238)),
        (Color::Magenta, (205, 0, 205)),
        (Color::Cyan, (0, 205, 205)),
    ];
    HUES.iter().min_by_key(|(_, c)| dist((r, g, b), *c)).map(|(c, _)| *c).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use usage_core::layout::{DARK, LIGHT};

    #[test]
    fn mode_from_the_environment() {
        use ColorMode::*;
        assert_eq!(ColorMode::from_vars(Some("truecolor"), Some("xterm")), True);
        assert_eq!(ColorMode::from_vars(Some("24bit"), None), True);
        assert_eq!(ColorMode::from_vars(Some("TrueColor"), Some("dumb")), True);
        assert_eq!(ColorMode::from_vars(None, Some("xterm-256color")), Indexed);
        assert_eq!(ColorMode::from_vars(Some(""), Some("screen-256color")), Indexed);
        assert_eq!(ColorMode::from_vars(None, Some("xterm")), Basic);
        assert_eq!(ColorMode::from_vars(None, Some("linux")), Basic);
        assert_eq!(ColorMode::from_vars(None, None), Basic);
    }

    #[test]
    fn true_colour_is_exact() {
        assert_eq!(ColorMode::True.map(DARK.green), Color::Rgb(0x5C, 0xB8, 0x5C));
    }

    #[test]
    fn basic_colours_keep_the_meaning() {
        let m = |c| ColorMode::Basic.map(c);
        assert_eq!(m(DARK.green), Color::Green);
        assert_eq!(m(DARK.amber), Color::Yellow);
        assert_eq!(m(DARK.red), Color::Red);
        assert_eq!(m(DARK.bg), Color::Black);
        assert_eq!(m(DARK.text), Color::White);
        assert_eq!(m(DARK.dim), Color::DarkGray);
    }

    #[test]
    fn indexed_colours_are_near() {
        let m = |c| ColorMode::Indexed.map(c);
        // Pure cube and ramp points map exactly.
        assert_eq!(ColorMode::Indexed.map((255, 0, 0)), Color::Indexed(196));
        assert_eq!(ColorMode::Indexed.map((0, 0, 0)), Color::Indexed(16));
        assert_eq!(ColorMode::Indexed.map((8, 8, 8)), Color::Indexed(232));
        assert_eq!(ColorMode::Indexed.map((238, 238, 238)), Color::Indexed(255));
        // The palette stays distinct from each other.
        let all = [m(DARK.green), m(DARK.amber), m(DARK.red), m(DARK.bg), m(DARK.text), m(DARK.dim)];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // DARK.bg is a dark grey-ramp entry, DARK.text a light one.
        assert!(matches!(m(DARK.bg), Color::Indexed(n) if (232..240).contains(&n)));
        assert!(matches!(m(DARK.text), Color::Indexed(n) if n >= 252));
    }

    #[test]
    fn amber_is_never_red_or_green_at_any_depth() {
        use usage_core::layout::{DARK, LIGHT};
        for pal in [&DARK, &LIGHT] {
            for mode in [ColorMode::Basic, ColorMode::Indexed, ColorMode::True] {
                let m = |c| mode.map(c);
                assert_ne!(m(pal.amber), m(pal.red), "{mode:?}");
                assert_ne!(m(pal.amber), m(pal.green), "{mode:?}");
                assert_ne!(m(pal.red), m(pal.green), "{mode:?}");
            }
        }
        assert_eq!(ColorMode::Basic.map(LIGHT.amber), Color::Yellow);
        assert_eq!(ColorMode::Basic.map(LIGHT.red), Color::Red);
    }

    #[test]
    fn the_light_palette_maps_to_white_and_black_on_basic_terminals() {
        let m = |c| ColorMode::Basic.map(c);
        assert_eq!(m(LIGHT.bg), Color::White);
        assert_eq!(m(LIGHT.text), Color::Black);
        assert_eq!(m(LIGHT.dim), Color::DarkGray);
        assert_eq!(m(LIGHT.green), Color::Green);
        assert_eq!(m(LIGHT.red), Color::Red);
        // 256 colours: a light grey-ramp background, a dark text.
        assert!(matches!(ColorMode::Indexed.map(LIGHT.bg), Color::Indexed(n) if n >= 252));
        assert!(matches!(ColorMode::Indexed.map(LIGHT.text), Color::Indexed(n) if (232..240).contains(&n)));
    }
}
