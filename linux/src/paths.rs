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

/// Where settings go when there is no usable config directory (no `HOME`, a read-only
/// config home): a path nothing can be created under, so loading gives the defaults and
/// saving quietly fails. Never an empty or relative path, which would write into the
/// current directory.
pub fn unwritable_dir() -> PathBuf {
    PathBuf::from("/dev/null").join(APP_DIR)
}

/// The desktop config directory, or `unwritable_dir()` when there is none.
pub fn config_dir_or_default() -> PathBuf {
    config_dir().unwrap_or_else(unwritable_dir)
}

/// The console's directory, or `unwritable_dir()` when there is none.
pub fn tui_dir_or_default() -> PathBuf {
    tui_dir().unwrap_or_else(|| unwritable_dir().join("tui"))
}

/// The result of asking for the one-widget-per-user lock.
#[derive(Debug)]
pub enum Instance {
    /// Ours; held until the file is dropped.
    Held(std::fs::File),
    /// Another widget holds it: this launch should end quietly.
    Other,
    /// The lock file can't be opened (no usable config directory): run without one.
    Unavailable,
}

/// Take the lock on `dir/.lock`. Only a lock that is actually held by another process
/// means "already running"; not being able to open the file does not.
pub fn lock_instance(dir: &Path) -> Instance {
    let Ok(()) = std::fs::create_dir_all(dir) else { return Instance::Unavailable };
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock")) else {
        return Instance::Unavailable;
    };
    match file.try_lock() {
        Ok(()) => Instance::Held(file),
        Err(std::fs::TryLockError::WouldBlock) => Instance::Other,
        Err(std::fs::TryLockError::Error(_)) => Instance::Unavailable,
    }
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

    #[test]
    fn lock_is_held_then_other_then_released() {
        let tmp = tempfile::tempdir().unwrap();
        let first = lock_instance(tmp.path());
        assert!(matches!(first, Instance::Held(_)));
        assert!(matches!(lock_instance(tmp.path()), Instance::Other));
        drop(first);
        // A child forked by another test thread can briefly hold the lock's descriptor.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if matches!(lock_instance(tmp.path()), Instance::Held(_)) {
                break;
            }
            assert!(std::time::Instant::now() < end, "lock was never released");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn an_unusable_directory_means_run_unlocked_not_already_running() {
        assert!(matches!(lock_instance(&unwritable_dir()), Instance::Unavailable));
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("not-a-dir");
        std::fs::write(&file, b"x").unwrap();
        assert!(matches!(lock_instance(&file), Instance::Unavailable));
    }

    #[test]
    fn the_fallback_directory_can_never_be_created() {
        let d = unwritable_dir();
        assert!(d.is_absolute());
        assert!(std::fs::create_dir_all(&d).is_err());
        assert!(std::fs::create_dir_all(unwritable_dir().join("tui")).is_err());
    }
}
