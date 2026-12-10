// SPDX-License-Identifier: GPL-3.0-or-later
//! "Match system" for a terminal: the only hint a console has is `COLORFGBG`
//! (`fg;bg` or `fg;default;bg`), set by rxvt-style terminals and some others.

/// Whether the terminal background looks dark. The last field of `COLORFGBG` is the
/// background's colour index: 0-6 and 8 are dark, 7, 9-15, 231 and 244-255 light. Absent, empty or
/// unparsable means dark (today's look).
pub fn dark_from_colorfgbg(v: Option<&str>) -> bool {
    let bg = v.and_then(|s| s.rsplit(';').next()).and_then(|f| f.trim().parse::<u8>().ok());
    !matches!(bg, Some(7 | 9..=15 | 231 | 244..=255))
}

/// `dark_from_colorfgbg` for this process's environment.
pub fn system_dark() -> bool {
    dark_from_colorfgbg(std::env::var("COLORFGBG").ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_index_decides() {
        for v in ["15;0", "7;0", "0;0", "15;default;0", "15;6", "0;8"] {
            assert!(dark_from_colorfgbg(Some(v)), "{v}");
        }
        for v in ["0;15", "0;7", "0;default;7", "0;9", "12;11", "0; 15", "0;231", "0;250", "0;255"] {
            assert!(!dark_from_colorfgbg(Some(v)), "{v}");
        }
    }

    #[test]
    fn missing_or_garbage_is_dark() {
        for v in [None, Some(""), Some("abc"), Some("0;"), Some("0;default"), Some("0;999"), Some("0;-1"), Some(";")] {
            assert!(dark_from_colorfgbg(v), "{v:?}");
        }
    }
}
