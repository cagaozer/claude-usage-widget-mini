// SPDX-License-Identifier: GPL-3.0-or-later
//! Widget geometry and colors shared by both platforms.
//!
//! Units are logical pixels on Windows (scaled by the monitor DPI at draw time) and
//! points on macOS (scaled by the system), so the widget looks the same on both.

use crate::format::Level;
use crate::settings::Theme;
use crate::view::ViewModel;

/// Widget width.
pub const W: i32 = 252;
/// Inner padding around the content.
pub const PAD: i32 = 8;
/// Height of one usage row.
pub const ROW_H: i32 = 20;
/// Height of the "Offline — retrying" note under the rows.
pub const NOTE_H: i32 = 16;
/// Size of the close (✕) box in the top-right corner.
pub const CLOSE: i32 = 14;

// Column spans (left, right) inside a row. Wide enough for the longest strings
// ("Sonnet wk", "130%", "resetting…"); each platform has a test that measures them.
pub const COL_LABEL: (i32, i32) = (PAD, 74);
pub const COL_BAR: (i32, i32) = (76, 124);
pub const COL_PCT: (i32, i32) = (126, 160);
pub const COL_REMAIN: (i32, i32) = (166, W - CLOSE - 6);

/// An sRGB color.
pub type Rgb = (u8, u8, u8);

/// The colours of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Rgb,
    pub text: Rgb,
    pub dim: Rgb,
    pub track: Rgb,
    pub green: Rgb,
    pub amber: Rgb,
    pub red: Rgb,
    /// Call-to-action colour (signed-out border and message); the same in both themes.
    pub accent: Rgb,
}

pub const ACCENT: Rgb = (0xD9, 0x77, 0x57);

pub const DARK: Palette = Palette {
    bg: (0x1F, 0x1F, 0x1E),
    text: (0xEC, 0xEC, 0xEA),
    dim: (0x8A, 0x8A, 0x85),
    track: (0x3A, 0x3A, 0x38),
    green: (0x5C, 0xB8, 0x5C),
    amber: (0xE0, 0xA0, 0x30),
    red: (0xE0, 0x55, 0x45),
    accent: ACCENT,
};

pub const LIGHT: Palette = Palette {
    bg: (0xF7, 0xF7, 0xF5),
    text: (0x1F, 0x1F, 0x1E),
    dim: (0x6B, 0x6B, 0x66),
    track: (0xDA, 0xDA, 0xD6),
    green: (0x2E, 0x7D, 0x32),
    amber: (0xA8, 0x62, 0x00),
    red: (0xC6, 0x28, 0x28),
    accent: ACCENT,
};

/// The palette for a theme. `system_dark` is what the face detected from the desktop;
/// it only matters for `Theme::System`.
pub fn palette(theme: Theme, system_dark: bool) -> &'static Palette {
    match theme {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
        Theme::System if system_dark => &DARK,
        Theme::System => &LIGHT,
    }
}

impl Palette {
    /// Bar color for a usage level. Stale data (offline) is drawn grey so old numbers
    /// don't look current.
    pub fn level(&self, l: Level, stale: bool) -> Rgb {
        if stale {
            return self.dim;
        }
        match l {
            Level::Green => self.green,
            Level::Amber => self.amber,
            Level::Red => self.red,
        }
    }
}

// Kept until every face uses `Palette`: the dark colours under their old names.
pub const BG: Rgb = DARK.bg;
pub const TEXT: Rgb = DARK.text;
pub const DIM: Rgb = DARK.dim;
pub const TRACK: Rgb = DARK.track;
pub const GREEN: Rgb = DARK.green;
pub const AMBER: Rgb = DARK.amber;
pub const RED: Rgb = DARK.red;

/// Kept until every face uses `Palette`: `DARK.level(l, stale)`.
pub fn level_color(l: Level, stale: bool) -> Rgb {
    DARK.level(l, stale)
}

/// Height of the widget for what it currently shows. Messages get two rows of room
/// so longer ones can wrap.
pub fn content_height(v: &ViewModel) -> i32 {
    match v {
        ViewModel::Message(_) => PAD * 2 + ROW_H * 2,
        ViewModel::Rows { rows, note, .. } => {
            PAD * 2 + ROW_H * rows.len() as i32 + if note.is_some() { NOTE_H } else { 0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Level;
    use crate::usage::{Limits, Window};
    use crate::view::{build_view, AppState};
    use chrono::Utc;

    fn rows(stale: bool) -> ViewModel {
        let w = Window { utilization: 10.0, resets_at: None };
        let limits = Limits { session: w.clone(), weekly: w, extra: vec![] };
        build_view(&AppState::Data { limits, stale }, Utc::now())
    }

    #[test]
    fn content_height_matches_windows() {
        assert_eq!(content_height(&ViewModel::Message("x".into())), 56);
        assert_eq!(content_height(&rows(false)), 56);
        assert_eq!(content_height(&rows(true)), 72); // stale adds the "Offline" note line
    }

    #[test]
    fn stale_rows_use_dim() {
        assert_eq!(level_color(Level::Red, true), DIM);
        assert_eq!(level_color(Level::Amber, false), AMBER);
        assert_eq!(level_color(Level::Green, false), GREEN);
        assert_eq!(level_color(Level::Red, false), RED);
    }

    fn luminance(c: Rgb) -> f64 {
        let f = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn light_bars_and_text_are_readable_on_light_bg() {
        let p = &LIGHT;
        for (name, c) in [("green", p.green), ("amber", p.amber), ("red", p.red), ("dim", p.dim)] {
            assert!(contrast(c, p.bg) >= 3.0, "{name} {:.2}", contrast(c, p.bg));
        }
        assert!(contrast(p.text, p.bg) >= 7.0);
        assert!(contrast(p.accent, p.bg) >= 2.5);
    }

    #[test]
    fn dark_palette_is_todays_colours() {
        assert_eq!(DARK.bg, (0x1F, 0x1F, 0x1E));
        assert_eq!(DARK.green, (0x5C, 0xB8, 0x5C));
        assert_eq!(DARK.accent, (0xD9, 0x77, 0x57));
        assert_eq!(LIGHT.accent, DARK.accent);
        assert_eq!((BG, TEXT, DIM, TRACK, GREEN, AMBER, RED), (DARK.bg, DARK.text, DARK.dim, DARK.track, DARK.green, DARK.amber, DARK.red));
    }

    #[test]
    fn palette_picks_by_theme_and_system() {
        assert_eq!(palette(Theme::Dark, false), &DARK);
        assert_eq!(palette(Theme::Light, true), &LIGHT);
        assert_eq!(palette(Theme::System, true), &DARK);
        assert_eq!(palette(Theme::System, false), &LIGHT);
    }

    #[test]
    fn palette_level_matches_old_rules() {
        for p in [&DARK, &LIGHT] {
            assert_eq!(p.level(Level::Red, true), p.dim);
            assert_eq!(p.level(Level::Amber, false), p.amber);
            assert_eq!(p.level(Level::Green, false), p.green);
            assert_eq!(p.level(Level::Red, false), p.red);
        }
    }
}
