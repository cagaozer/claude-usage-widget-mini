// SPDX-License-Identifier: GPL-3.0-or-later
//! The per-user menu entry, icon set and autostart entry for the desktop face.
//!
//! Everything is written under the user's XDG data and config homes; nothing needs root.

use std::ffi::OsStr;
use std::fmt;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The app id: desktop file name, icon name and window class.
pub const APP_ID: &str = "claude-usage-widget";

/// The icon set as `(size in px, PNG bytes)`.
pub const ICON_PNGS: [(u32, &[u8]); 7] = [
    (
        16,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-16.png"),
    ),
    (
        24,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-24.png"),
    ),
    (
        32,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-32.png"),
    ),
    (
        48,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-48.png"),
    ),
    (
        64,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-64.png"),
    ),
    (
        128,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-128.png"),
    ),
    (
        256,
        include_bytes!("../../packaging/linux/icons/claude-usage-widget-256.png"),
    ),
];

/// The scalable icon.
pub const ICON_SVG: &[u8] = include_bytes!("../../packaging/linux/icons/claude-usage-widget.svg");

#[derive(Debug)]
pub enum DesktopError {
    /// A path that is not UTF-8 or that contains a control character.
    BadPath(String),
    Io(PathBuf, std::io::Error),
}

impl fmt::Display for DesktopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DesktopError::BadPath(p) => {
                write!(f, "the path {p:?} cannot go in a desktop entry (not UTF-8, or it has a control character)")
            }
            DesktopError::Io(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for DesktopError {}

/// Where the per-user files go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Targets {
    pub data_home: PathBuf,
    pub config_home: PathBuf,
}

impl Targets {
    /// `XDG_DATA_HOME` / `XDG_CONFIG_HOME` with their defaults under `$HOME`; `None` without a `HOME`.
    pub fn from_env() -> Option<Targets> {
        targets_from(
            std::env::var_os("HOME").as_deref(),
            std::env::var_os("XDG_DATA_HOME").as_deref(),
            std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        )
    }
}

fn targets_from(
    home: Option<&OsStr>,
    data: Option<&OsStr>,
    config: Option<&OsStr>,
) -> Option<Targets> {
    let set = |v: Option<&OsStr>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = set(home)?;
    Some(Targets {
        data_home: set(data).unwrap_or_else(|| home.join(".local/share")),
        config_home: set(config).unwrap_or_else(|| home.join(".config")),
    })
}

pub fn menu_entry_path(t: &Targets) -> PathBuf {
    t.data_home
        .join("applications")
        .join(format!("{APP_ID}.desktop"))
}

pub fn autostart_path(t: &Targets) -> PathBuf {
    t.config_home
        .join("autostart")
        .join(format!("{APP_ID}.desktop"))
}

fn png_path(t: &Targets, size: u32) -> PathBuf {
    t.data_home
        .join(format!("icons/hicolor/{size}x{size}/apps/{APP_ID}.png"))
}

fn svg_path(t: &Targets) -> PathBuf {
    t.data_home
        .join(format!("icons/hicolor/scalable/apps/{APP_ID}.svg"))
}

fn checked(launcher: &Path) -> Result<&str, DesktopError> {
    match launcher.to_str() {
        Some(s) if !s.chars().any(char::is_control) => Ok(s),
        _ => Err(DesktopError::BadPath(
            launcher.to_string_lossy().into_owned(),
        )),
    }
}

/// The full `Exec=` value: the launcher quoted per the Desktop Entry spec, then ` --gui`.
pub fn exec_value(launcher: &Path) -> Result<String, DesktopError> {
    let s = checked(launcher)?;
    const RESERVED: &str = " \t\"'\\><~|&;$*?#()`";
    let arg = if s.chars().any(|c| RESERVED.contains(c)) {
        let mut q = String::from("\"");
        for c in s.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                q.push('\\');
            }
            q.push(c);
        }
        q.push('"');
        q
    } else {
        s.to_string()
    };
    // String-type escaping doubles every backslash; `%` is a field-code introducer in Exec.
    Ok(format!(
        "{} --gui",
        arg.replace('\\', "\\\\").replace('%', "%%")
    ))
}

/// The whole `.desktop` text for a launcher at `launcher`.
pub fn entry(launcher: &Path) -> Result<String, DesktopError> {
    let exec = exec_value(launcher)?;
    let try_exec = checked(launcher)?.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Claude Usage Widget\n\
         Comment=See your Claude session and weekly usage limits at a glance\n\
         Exec={exec}\n\
         TryExec={try_exec}\n\
         Icon={APP_ID}\n\
         Categories=Utility;\n\
         Keywords=claude;usage;limits;anthropic;quota;widget;\n\
         Terminal=false\n\
         StartupNotify=false\n\
         StartupWMClass={APP_ID}\n"
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub menu_entry: PathBuf,
    /// State after the call: `Some(true)` on, `Some(false)` off, `None` left unchanged.
    pub autostart: Option<bool>,
}

fn io_err(p: &Path) -> impl FnOnce(std::io::Error) -> DesktopError + '_ {
    move |e| DesktopError::Io(p.to_path_buf(), e)
}

/// Write `bytes` to `path` (mode exactly 0644) via `<name>.tmp` and a rename.
fn write_file(path: &Path, bytes: &[u8]) -> Result<(), DesktopError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(io_err(dir))?;
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = dir.join(tmp_name);
    let result = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o644)
            .open(&tmp)?;
        f.write_all(bytes)?;
        // The create mode is filtered by the umask; set it explicitly.
        f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    result.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        DesktopError::Io(path.to_path_buf(), e)
    })
}

/// Returns whether the file existed.
fn remove_file(path: &Path) -> Result<bool, DesktopError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(DesktopError::Io(path.to_path_buf(), e)),
    }
}

/// Install the menu entry and icons; switch autostart on or off, or leave its on/off state
/// as it was (`None`): an autostart entry that already exists is rewritten with the fresh
/// entry text (so it keeps pointing at this program), and an absent one stays absent.
pub fn install(
    t: &Targets,
    launcher: &Path,
    autostart: Option<bool>,
) -> Result<Installed, DesktopError> {
    let text = entry(launcher)?;
    for (size, bytes) in ICON_PNGS {
        write_file(&png_path(t, size), bytes)?;
    }
    write_file(&svg_path(t), ICON_SVG)?;
    let menu_entry = menu_entry_path(t);
    write_file(&menu_entry, text.as_bytes())?;
    match autostart {
        Some(true) => write_file(&autostart_path(t), text.as_bytes())?,
        Some(false) => {
            remove_file(&autostart_path(t))?;
        }
        None => {
            let auto = autostart_path(t);
            if auto.exists() {
                write_file(&auto, text.as_bytes())?;
            }
        }
    }
    Ok(Installed {
        menu_entry,
        autostart,
    })
}

/// Remove everything `install` writes; returns the files that were there.
pub fn uninstall(t: &Targets) -> Result<Vec<PathBuf>, DesktopError> {
    let mut all = vec![menu_entry_path(t)];
    all.extend(ICON_PNGS.iter().map(|(s, _)| png_path(t, *s)));
    all.push(svg_path(t));
    all.push(autostart_path(t));
    let mut removed = Vec::new();
    for p in all {
        if remove_file(&p)? {
            removed.push(p);
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    fn ev(p: &str) -> String {
        exec_value(Path::new(p)).unwrap()
    }

    #[test]
    fn plain_path_is_not_quoted() {
        assert_eq!(
            ev("/home/u/.local/bin/claude-usage-widget"),
            "/home/u/.local/bin/claude-usage-widget --gui"
        );
    }

    #[test]
    fn space_is_quoted() {
        assert_eq!(
            ev("/home/my name/.local/bin/claude-usage-widget"),
            "\"/home/my name/.local/bin/claude-usage-widget\" --gui"
        );
    }

    #[test]
    fn dollar_and_backslash_are_escaped_twice() {
        assert_eq!(ev("/a$b\\c"), "\"/a\\\\$b\\\\\\\\c\" --gui");
    }

    #[test]
    fn percent_is_doubled() {
        assert_eq!(
            ev("/a%b/claude-usage-widget"),
            "/a%%b/claude-usage-widget --gui"
        );
    }

    #[test]
    fn control_characters_and_non_utf8_are_refused() {
        assert!(matches!(
            exec_value(Path::new("/a\nb")),
            Err(DesktopError::BadPath(_))
        ));
        assert!(matches!(
            exec_value(Path::new(OsStr::from_bytes(b"/a\xff"))),
            Err(DesktopError::BadPath(_))
        ));
        assert!(matches!(
            entry(Path::new("/a\tb\u{7f}")),
            Err(DesktopError::BadPath(_))
        ));
    }

    #[test]
    fn entry_has_the_spec_keys() {
        let text = entry(Path::new("/home/u/bin/claude-usage-widget")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for want in [
            "[Desktop Entry]",
            "Name=Claude Usage Widget",
            "Comment=See your Claude session and weekly usage limits at a glance",
            "Categories=Utility;",
            "Keywords=claude;usage;limits;anthropic;quota;widget;",
            "Icon=claude-usage-widget",
            "StartupWMClass=claude-usage-widget",
            "Terminal=false",
            "TryExec=/home/u/bin/claude-usage-widget",
            "Exec=/home/u/bin/claude-usage-widget --gui",
        ] {
            assert!(lines.contains(&want), "missing {want}");
        }
        let t = entry(Path::new("/a\\b c")).unwrap();
        assert!(t.lines().any(|l| l == "TryExec=/a\\\\b c"));
    }

    #[test]
    fn shipped_desktop_file_matches_generated() {
        let shipped = include_str!("../../packaging/linux/claude-usage-widget.desktop");
        let generated: String = entry(Path::new("/x"))
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("TryExec="))
            .map(|l| {
                if l.starts_with("Exec=") {
                    "Exec=claude-usage-widget --gui"
                } else {
                    l
                }
            })
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(shipped, generated);
    }

    fn targets() -> (tempfile::TempDir, Targets) {
        let tmp = tempfile::tempdir().unwrap();
        let t = Targets {
            data_home: tmp.path().join("data"),
            config_home: tmp.path().join("config"),
        };
        (tmp, t)
    }

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn install_writes_entry_and_all_icons() {
        let (_tmp, t) = targets();
        let old = unsafe { libc::umask(0o077) };
        let r = install(&t, Path::new("/x/claude-usage-widget"), None);
        unsafe { libc::umask(old) };
        let done = r.unwrap();
        assert_eq!(done.autostart, None);
        assert_eq!(done.menu_entry, menu_entry_path(&t));
        assert_eq!(
            std::fs::read_to_string(&done.menu_entry).unwrap(),
            entry(Path::new("/x/claude-usage-widget")).unwrap()
        );
        assert_eq!(mode(&done.menu_entry), 0o644);
        for (size, bytes) in ICON_PNGS {
            let p = t.data_home.join(format!(
                "icons/hicolor/{size}x{size}/apps/claude-usage-widget.png"
            ));
            assert_eq!(std::fs::read(&p).unwrap(), bytes);
            assert_eq!(mode(&p), 0o644);
        }
        let svg = t
            .data_home
            .join("icons/hicolor/scalable/apps/claude-usage-widget.svg");
        assert_eq!(std::fs::read(&svg).unwrap(), ICON_SVG);
        assert_eq!(mode(&svg), 0o644);
        assert!(!autostart_path(&t).exists());
        // Unchanged autostart that was absent stays absent.
        install(&t, Path::new("/y/claude-usage-widget"), None).unwrap();
        assert!(!autostart_path(&t).exists());
    }

    #[test]
    fn autostart_on_off_and_unchanged() {
        let (_tmp, t) = targets();
        let p = Path::new("/x/claude-usage-widget");
        let on = install(&t, p, Some(true)).unwrap();
        assert_eq!(on.autostart, Some(true));
        assert_eq!(
            std::fs::read_to_string(autostart_path(&t)).unwrap(),
            entry(p).unwrap()
        );
        assert_eq!(mode(&autostart_path(&t)), 0o644);
        let same = install(&t, p, None).unwrap();
        assert_eq!(same.autostart, None);
        assert!(autostart_path(&t).exists());
        // An upgrade from elsewhere refreshes an existing autostart entry, still on.
        std::fs::write(autostart_path(&t), "stale").unwrap();
        install(&t, p, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(autostart_path(&t)).unwrap(),
            entry(p).unwrap()
        );
        let off = install(&t, p, Some(false)).unwrap();
        assert_eq!(off.autostart, Some(false));
        assert!(!autostart_path(&t).exists());
        // Turning off when already off is fine.
        assert_eq!(install(&t, p, Some(false)).unwrap().autostart, Some(false));
    }

    fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                all_files(&p, out);
            } else {
                out.push(p);
            }
        }
    }

    #[test]
    fn reinstall_overwrites_and_leaves_no_temp_files() {
        let (tmp, t) = targets();
        install(&t, Path::new("/first/claude-usage-widget"), Some(true)).unwrap();
        install(&t, Path::new("/second/claude-usage-widget"), Some(true)).unwrap();
        let text = std::fs::read_to_string(menu_entry_path(&t)).unwrap();
        assert!(text.contains("Exec=/second/claude-usage-widget --gui"));
        assert!(!text.contains("/first/"));
        let mut files = Vec::new();
        all_files(tmp.path(), &mut files);
        assert!(
            files
                .iter()
                .all(|f| f.extension().is_none_or(|e| e != "tmp")),
            "{files:?}"
        );
    }

    #[test]
    fn uninstall_removes_everything_and_is_idempotent() {
        let (_tmp, t) = targets();
        install(&t, Path::new("/x/claude-usage-widget"), Some(true)).unwrap();
        let removed = uninstall(&t).unwrap();
        assert_eq!(removed.len(), 10);
        assert!(removed.iter().all(|p| !p.exists()));
        assert_eq!(uninstall(&t).unwrap(), Vec::<PathBuf>::new());
    }

    #[test]
    fn targets_from_env_defaults_and_ignores_empty() {
        let s = |x: &'static str| Some(OsStr::new(x));
        let t = targets_from(s("/h"), None, None).unwrap();
        assert_eq!(t.data_home, PathBuf::from("/h/.local/share"));
        assert_eq!(t.config_home, PathBuf::from("/h/.config"));
        let t = targets_from(s("/h"), s(""), s("")).unwrap();
        assert_eq!(t.data_home, PathBuf::from("/h/.local/share"));
        assert_eq!(t.config_home, PathBuf::from("/h/.config"));
        let t = targets_from(s("/h"), s("/d"), s("/c")).unwrap();
        assert_eq!(t.data_home, PathBuf::from("/d"));
        assert_eq!(t.config_home, PathBuf::from("/c"));
        assert!(targets_from(None, s("/d"), s("/c")).is_none());
        assert!(targets_from(s(""), None, None).is_none());
    }
}
