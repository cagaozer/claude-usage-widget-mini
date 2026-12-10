// SPDX-License-Identifier: GPL-3.0-or-later
//! User settings persisted as `settings.json` in the platform's app data folder
//! (`%APPDATA%\ClaudeUsageWidget` on Windows, `~/Library/Application Support/ClaudeUsageWidget` on macOS, `$XDG_CONFIG_HOME/claude-usage-widget` on Linux).

use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

pub const OPACITY_CHOICES: [u8; 4] = [100, 85, 70, 50];
pub const INTERVAL_CHOICES: [u32; 4] = [30, 60, 120, 300];
pub const MIN_INTERVAL_SECS: u32 = 30;
const FILE: &str = "settings.json";

/// Which colours the widget uses. `System` follows the desktop's light/dark setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

/// The theme choices in menu order.
pub const THEME_CHOICES: [Theme; 3] = [Theme::System, Theme::Dark, Theme::Light];

/// Reads `theme` leniently: an unknown, misspelt or null value means `System`, so one
/// bad field never resets the rest of the file (serde would otherwise fail the whole load).
fn lenient_theme<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Theme, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(Theme::deserialize(v).unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub opacity_pct: u8,
    pub interval_secs: u32,
    pub pos: Option<(i32, i32)>,
    pub org_id: Option<String>,
    #[serde(deserialize_with = "lenient_theme")]
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { opacity_pct: 100, interval_secs: 60, pos: None, org_id: None, theme: Theme::System }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(s.trim_start_matches('\u{FEFF}')).ok())
            .unwrap_or_default()
            .sanitized()
    }

    /// Write to a temp file then rename, so a crash never leaves a half-written file.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, dir.join(FILE))
    }

    pub fn sanitized(mut self) -> Settings {
        self.interval_secs = self.interval_secs.max(MIN_INTERVAL_SECS);
        let want = self.opacity_pct as i32;
        self.opacity_pct = *OPACITY_CHOICES
            .iter()
            .min_by_key(|&&c| (c as i32 - want).abs())
            .unwrap();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings { opacity_pct: 85, interval_secs: 120, pos: Some((10, -20)), org_id: Some("abc".into()), theme: Theme::Light };
        s.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), s);
    }

    #[test]
    fn old_file_without_theme_loads_as_system() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), r#"{"interval_secs":120,"opacity_pct":85}"#).unwrap();
        assert_eq!(Settings::load(dir.path()).theme, Theme::System);
    }

    #[test]
    fn theme_serializes_lowercase() {
        assert_eq!(serde_json::to_string(&Theme::Light).unwrap(), "\"light\"");
        assert_eq!(serde_json::from_str::<Theme>("\"dark\"").unwrap(), Theme::Dark);
    }

    #[test]
    fn settings_missing_or_corrupt_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        std::fs::write(dir.path().join("settings.json"), "{not json").unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
    }

    #[test]
    fn sanitize_clamps() {
        let s = |opacity_pct, interval_secs| Settings { opacity_pct, interval_secs, ..Settings::default() }.sanitized();
        assert_eq!(s(100, 5).interval_secs, 30);
        assert_eq!(s(63, 60).opacity_pct, 70);
        assert_eq!(s(0, 60).opacity_pct, 50);
        assert_eq!(s(85, 300), Settings { opacity_pct: 85, interval_secs: 300, ..Settings::default() });
    }

    #[test]
    fn unknown_theme_keeps_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [r#""sepia""#, r#""Light""#, "null", "3"] {
            let json = format!(r#"{{"opacity_pct":70,"interval_secs":300,"theme":{bad}}}"#);
            std::fs::write(dir.path().join("settings.json"), json).unwrap();
            let s = Settings::load(dir.path());
            assert_eq!((s.opacity_pct, s.interval_secs, s.theme), (70, 300, Theme::System), "theme {bad}");
        }
    }

    #[test]
    fn load_accepts_utf8_bom() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "\u{FEFF}{\"interval_secs\":120,\"opacity_pct\":85}").unwrap();
        let s = Settings::load(dir.path());
        assert_eq!((s.interval_secs, s.opacity_pct), (120, 85));
    }

    #[test]
    fn load_sanitizes_hand_edited_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), r#"{"interval_secs":1,"opacity_pct":7}"#).unwrap();
        let s = Settings::load(dir.path());
        assert_eq!((s.interval_secs, s.opacity_pct), (30, 50));
    }
}
