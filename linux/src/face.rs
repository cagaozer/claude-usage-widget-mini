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

/// Parsed command line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Args {
    pub flags: Flags,
    pub demo: bool,
    /// Debug builds only: a source whose requests hang for 10 s (quit-latency tests).
    pub stall_source: bool,
    /// Debug builds only: open the desktop sign-in without touching the stored session.
    pub signin_smoke: bool,
    /// Debug builds only: load this page in the sign-in window instead of claude.ai.
    pub signin_url: Option<String>,
    pub sign_in: bool,
    pub sign_out: bool,
    pub quit_after: Option<f64>,
    pub panic_after: Option<f64>,
    pub help: bool,
    pub version: bool,
}

/// Parse arguments (without the program name). `--demo`, `--stall-source`, `--signin-smoke`, `--signin-url`, `--quit-after` and `--panic-after` are debug-only.
pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tui" => out.flags.tui = true,
            "--gui" => out.flags.gui = true,
            "--sign-in" => out.sign_in = true,
            "--sign-out" => out.sign_out = true,
            "--help" | "-h" => out.help = true,
            "--version" | "-V" => out.version = true,
            "--demo" if cfg!(debug_assertions) => out.demo = true,
            "--stall-source" if cfg!(debug_assertions) => out.stall_source = true,
            "--signin-smoke" if cfg!(debug_assertions) => out.signin_smoke = true,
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
    Ok(out)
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

    #[cfg(debug_assertions)]
    #[test]
    fn signin_debug_flags() {
        let a = parse_args(&s(&["--signin-smoke", "--signin-url", "about:blank"])).unwrap();
        assert!(a.signin_smoke);
        assert_eq!(a.signin_url.as_deref(), Some("about:blank"));
        assert!(parse_args(&s(&["--signin-url"])).is_err());
    }
}
