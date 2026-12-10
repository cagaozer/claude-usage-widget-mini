// SPDX-License-Identifier: GPL-3.0-or-later
//! Config directory locations: `$XDG_CONFIG_HOME/claude-usage-widget`, falling back to
//! `~/.config/claude-usage-widget`. Desktop settings live there; console settings in `tui/`.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

const APP_DIR: &str = "claude-usage-widget";

/// The private (0700) config directory, created if missing. `None` if it can't be
/// determined or created.
pub fn config_dir() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x),
        None => PathBuf::from(std::env::var_os("HOME").filter(|v| !v.is_empty())?).join(".config"),
    };
    config_dir_in(&base)
}

/// `<base>/claude-usage-widget`, created with mode 0700 (the recursive create applies 0700 to any parents it makes too).
pub fn config_dir_in(base: &Path) -> Option<PathBuf> {
    let dir = base.join(APP_DIR);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).ok()?;
    // An existing directory keeps its old mode; tighten it.
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
    Some(dir)
}

/// The console face's own directory (`config_dir/tui`), so the two faces never share settings.
pub fn tui_dir() -> Option<PathBuf> {
    let dir = config_dir()?.join("tui");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_under_xdg_is_private() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = config_dir_in(tmp.path()).unwrap();
        assert_eq!(dir, tmp.path().join("claude-usage-widget"));
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn unwritable_base_gives_none() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("not-a-dir");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(config_dir_in(&file), None);
    }
}
