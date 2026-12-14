// SPDX-License-Identifier: GPL-3.0-or-later
//! Which face to show (console or desktop) and command-line parsing.

/// What to show the widget in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Console,
    Desktop,
    NoDisplay,
}

/// What the environment offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Env {
    pub display: bool,
    pub gui_binary: bool,
    pub tty: bool,
}

/// Explicit face requests from the command line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    pub tui: bool,
    pub gui: bool,
}

/// Flags win; otherwise a terminal gets the console (even with a display), a menu launch
/// gets the desktop face, and with neither there is nothing to show.
pub fn choose(flags: Flags, env: Env) -> Face {
    let desktop = || if env.display && env.gui_binary { Face::Desktop } else { Face::NoDisplay };
    if flags.tui {
        Face::Console
    } else if flags.gui || !env.tty {
        desktop()
    } else {
        Face::Console
    }
}

/// Adding the desktop widget to (or removing it from) the application menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// `autostart`: `Some(true)` on, `Some(false)` off, `None` leave as is.
    Install { autostart: Option<bool> },
    Uninstall,
}

/// Parsed command line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args {
    pub flags: Flags,
    pub demo: bool,
    /// Debug builds only: a source whose requests hang for 10 s (quit-latency tests).
    pub stall_source: bool,
    /// Debug builds only: open the desktop sign-in without touching the stored session.
    pub signin_smoke: bool,
    /// Debug builds only: demo data with the About window opened (never checks for updates).
    pub about_smoke: bool,
    /// Debug builds only: start as a first launch (nothing stored) so sign-in opens by itself.
    pub first_launch_smoke: bool,
    /// Debug builds only: load this page in the sign-in window instead of claude.ai.
    pub signin_url: Option<String>,
    pub sign_in: bool,
    pub sign_out: bool,
    pub quit_after: Option<f64>,
    pub panic_after: Option<f64>,
    pub help: bool,
    pub version: bool,
    pub menu: Option<MenuAction>,
}

/// Parse arguments (without the program name). `--demo`, `--stall-source`, `--signin-smoke`, `--about-smoke`, `--first-launch-smoke`, `--signin-url`, `--quit-after` and `--panic-after` are debug-only.
pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let (mut install, mut uninstall, mut autostart, mut no_autostart) = (false, false, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--install-menu" => install = true,
            "--uninstall-menu" => uninstall = true,
            "--autostart" => autostart = true,
            "--no-autostart" => no_autostart = true,
            "--tui" => out.flags.tui = true,
            "--gui" => out.flags.gui = true,
            "--sign-in" => out.sign_in = true,
            "--sign-out" => out.sign_out = true,
            "--help" | "-h" => out.help = true,
            "--version" | "-V" => out.version = true,
            "--demo" if cfg!(debug_assertions) => out.demo = true,
            "--stall-source" if cfg!(debug_assertions) => out.stall_source = true,
            "--signin-smoke" if cfg!(debug_assertions) => out.signin_smoke = true,
            "--about-smoke" if cfg!(debug_assertions) => out.about_smoke = true,
            "--first-launch-smoke" if cfg!(debug_assertions) => out.first_launch_smoke = true,
            "--signin-url" if cfg!(debug_assertions) => {
                out.signin_url = Some(it.next().ok_or("--signin-url needs a URL")?.clone());
            }
            "--quit-after" if cfg!(debug_assertions) => {
                let v = it.next().ok_or("--quit-after needs a number of seconds")?;
                out.quit_after = Some(v.parse().map_err(|_| format!("bad --quit-after value: {v}"))?);
            }
            "--panic-after" if cfg!(debug_assertions) => {
                let v = it.next().ok_or("--panic-after needs a number of seconds")?;
                out.panic_after = Some(v.parse().map_err(|_| format!("bad --panic-after value: {v}"))?);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    const MENU: &str = "--install-menu and --uninstall-menu";
    if install && uninstall {
        return Err(format!("{MENU} cannot be used together"));
    }
    if autostart && no_autostart {
        return Err("--autostart and --no-autostart cannot be used together".into());
    }
    if (autostart || no_autostart) && !install {
        return Err(format!("--autostart and --no-autostart only go with --install-menu (see {MENU})"));
    }
    if (install || uninstall) && (out.flags.tui || out.flags.gui || out.sign_in || out.sign_out) {
        return Err(format!("{MENU} cannot be combined with --tui, --gui, --sign-in or --sign-out"));
    }
    out.menu = if install {
        Some(MenuAction::Install { autostart: autostart.then_some(true).or(no_autostart.then_some(false)) })
    } else if uninstall {
        Some(MenuAction::Uninstall)
    } else {
        None
    };
    Ok(out)
}

const GUI_NAME: &str = "claude-usage-widget-gui";

/// Is this a regular file we may execute?
fn is_executable(p: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    p.is_file() && unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0
}

/// The desktop binary: `claude-usage-widget-gui` in `beside` (the launcher's own folder),
/// then in each `PATH` entry. Empty `PATH` entries are skipped (they would mean the
/// current directory), and a file without the executable bit does not count.
pub fn find_gui(beside: Option<&std::path::Path>, path: Option<&std::ffi::OsStr>) -> Option<std::path::PathBuf> {
    let dirs = beside.map(|d| d.to_path_buf()).into_iter().chain(
        path.into_iter().flat_map(std::env::split_paths).filter(|d| !d.as_os_str().is_empty()),
    );
    dirs.map(|d| d.join(GUI_NAME)).find(|p| is_executable(p))
}

/// [`find_gui`] for this process: beside the running executable, then `PATH`.
pub fn find_gui_here() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok();
    find_gui(exe.as_deref().and_then(|p| p.parent()), std::env::var_os("PATH").as_deref())
}

/// The arguments handed on to the desktop binary: only the debug-only flags (and their
/// values), and only in debug builds. Release builds never forward anything.
pub fn gui_args(argv: &[String], debug: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !debug {
        return out;
    }
    let mut it = argv.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--demo" | "--stall-source" | "--signin-smoke" | "--about-smoke" | "--first-launch-smoke" => out.push(a.clone()),
            "--signin-url" | "--quit-after" | "--panic-after" => {
                out.push(a.clone());
                out.extend(it.next().cloned());
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(display: bool, gui_binary: bool, tty: bool) -> Env {
        Env { display, gui_binary, tty }
    }
    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn terminal_gets_console_even_with_display() {
        assert_eq!(choose(Flags::default(), env(true, true, true)), Face::Console);
    }

    #[test]
    fn menu_launch_gets_desktop() {
        assert_eq!(choose(Flags::default(), env(true, true, false)), Face::Desktop);
    }

    #[test]
    fn flags_win() {
        let tui = Flags { tui: true, gui: false };
        let gui = Flags { tui: false, gui: true };
        assert_eq!(choose(tui, env(true, true, false)), Face::Console);
        assert_eq!(choose(gui, env(true, true, true)), Face::Desktop);
        assert_eq!(choose(gui, env(false, true, true)), Face::NoDisplay);
        assert_eq!(choose(gui, env(true, false, true)), Face::NoDisplay);
    }

    #[test]
    fn nothing_to_show_in() {
        assert_eq!(choose(Flags::default(), env(false, true, false)), Face::NoDisplay);
    }

    #[test]
    fn parse_args_cases() {
        assert!(parse_args(&s(&["--tui"])).unwrap().flags.tui);
        assert!(parse_args(&s(&["--gui"])).unwrap().flags.gui);
        assert!(parse_args(&s(&["--sign-in"])).unwrap().sign_in);
        assert!(parse_args(&s(&["--bogus"])).unwrap_err().contains("--bogus"));
    }

    #[test]
    fn menu_flags() {
        use MenuAction::*;
        let m = |a: &[&str]| parse_args(&s(a)).unwrap().menu;
        assert_eq!(m(&["--install-menu"]), Some(Install { autostart: None }));
        assert_eq!(m(&["--install-menu", "--autostart"]), Some(Install { autostart: Some(true) }));
        assert_eq!(m(&["--no-autostart", "--install-menu"]), Some(Install { autostart: Some(false) }));
        assert_eq!(m(&["--uninstall-menu"]), Some(Uninstall));
        assert_eq!(m(&["--tui"]), None);
    }

    #[test]
    fn menu_flag_combinations_are_rejected() {
        // (arguments, the two flags the message must name)
        let cases: [(&[&str], [&str; 2]); 9] = [
            (&["--autostart"], ["--autostart", "--install-menu"]),
            (&["--no-autostart"], ["--no-autostart", "--install-menu"]),
            (&["--install-menu", "--autostart", "--no-autostart"], ["--autostart", "--no-autostart"]),
            (&["--install-menu", "--uninstall-menu"], ["--install-menu", "--uninstall-menu"]),
            (&["--uninstall-menu", "--autostart"], ["--autostart", "--install-menu"]),
            (&["--install-menu", "--tui"], ["--install-menu", "--tui"]),
            (&["--install-menu", "--gui"], ["--install-menu", "--gui"]),
            (&["--install-menu", "--sign-in"], ["--install-menu", "--sign-in"]),
            (&["--uninstall-menu", "--sign-out"], ["--uninstall-menu", "--sign-out"]),
        ];
        for (args, names) in cases {
            let e = parse_args(&s(args)).unwrap_err();
            for n in names {
                assert!(e.contains(n), "{args:?}: {e} does not name {n}");
            }
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn signin_debug_flags() {
        let a = parse_args(&s(&["--signin-smoke", "--signin-url", "about:blank"])).unwrap();
        assert!(a.signin_smoke);
        assert_eq!(a.signin_url.as_deref(), Some("about:blank"));
        assert!(parse_args(&s(&["--signin-url"])).is_err());
    }

    #[test]
    fn gui_args_only_in_debug() {
        let a = s(&["--gui", "--demo", "--quit-after", "2", "--sign-in"]);
        assert_eq!(gui_args(&a, true), s(&["--demo", "--quit-after", "2"]));
        assert!(gui_args(&a, false).is_empty());
    }

    fn put(dir: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(GUI_NAME);
        std::fs::write(&p, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn find_gui_needs_the_executable_bit() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), 0o644);
        assert_eq!(find_gui(Some(t.path()), None), None);
        put(t.path(), 0o755);
        assert_eq!(find_gui(Some(t.path()), None), Some(t.path().join(GUI_NAME)));
    }

    #[test]
    fn find_gui_prefers_beside_then_path_and_skips_empty_entries() {
        let beside = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        put(other.path(), 0o755);
        let path = std::env::join_paths([std::path::Path::new(""), other.path()]).unwrap();
        assert_eq!(find_gui(Some(beside.path()), Some(&path)), Some(other.path().join(GUI_NAME)));
        put(beside.path(), 0o755);
        assert_eq!(find_gui(Some(beside.path()), Some(&path)), Some(beside.path().join(GUI_NAME)));
        // An empty entry alone must not match the current directory.
        let empty = std::ffi::OsString::from("");
        assert_eq!(find_gui(None, Some(&empty)), None);
    }
}
