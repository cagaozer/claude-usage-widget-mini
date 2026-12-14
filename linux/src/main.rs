// SPDX-License-Identifier: GPL-3.0-or-later
//! Claude Usage Widget for Linux: entry point and face launcher.
//!
//! Linux-only. On other targets this crate builds an empty program so that
//! `cargo build --workspace` works on any OS.

#[cfg(target_os = "linux")]
fn main() {
    use claude_usage_widget_linux::face::{choose, parse_args, Env, Face};
    use std::io::IsTerminal;

    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("claude-usage-widget: {e}");
            std::process::exit(2);
        }
    };
    if args.help {
        println!("Usage: claude-usage-widget [--tui | --gui] [--sign-in] [--sign-out] [--help] [--version]");
        println!("  --install-menu [--autostart|--no-autostart]  add the desktop widget to the application menu");
        println!("  --uninstall-menu  remove it (and autostart) again");
        println!("  --sign-in, --sign-out  console only (the desktop widget signs in from its own window)");
        return;
    }
    if args.version {
        println!("claude-usage-widget {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if let Some(action) = args.menu {
        std::process::exit(menu(action));
    }

    if args.sign_out {
        if args.sign_in {
            eprintln!("claude-usage-widget: --sign-in and --sign-out cannot be used together");
            std::process::exit(2);
        }
        // Signing out must not claim more than happened: a locked keyring keeps its copy.
        match claude_usage_widget_linux::store::LinuxStore::new_default().try_clear() {
            Ok(()) => println!("Signed out."),
            Err(e) => {
                eprintln!("claude-usage-widget: {}", sign_out_failure(&e));
                std::process::exit(1);
            }
        }
        return;
    }

    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let gui = claude_usage_widget_linux::face::find_gui_here();
    let env = Env {
        display: set("DISPLAY") || set("WAYLAND_DISPLAY"),
        gui_binary: gui.is_some(),
        tty: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
    };
    match choose(args.flags, env) {
        Face::NoDisplay if env.display && gui.is_none() => {
            eprintln!("claude-usage-widget: claude-usage-widget-gui was not found next to this program or on PATH; the desktop widget needs it (try --tui in a terminal)");
            std::process::exit(2);
        }
        Face::NoDisplay => {
            eprintln!("claude-usage-widget: no terminal or display to show the widget in (try --tui in a terminal)");
            std::process::exit(2);
        }
        Face::Console => {
            use claude_usage_widget_linux::{store::LinuxStore, tui::app};
            let opts = app::RunOpts { demo: args.demo, sign_in: args.sign_in, quit_after: args.quit_after, panic_after: args.panic_after };
            std::process::exit(match app::run(&|| Box::new(LinuxStore::new_default()), opts) {
                c if c == std::process::ExitCode::SUCCESS => 0,
                _ => 1,
            });
        }
        Face::Desktop => launch_desktop(gui.expect("Desktop implies a GUI binary"), &argv, args.flags.gui && env.tty),
    }
}

/// `--install-menu` / `--uninstall-menu`: returns the exit code.
#[cfg(target_os = "linux")]
fn menu(action: claude_usage_widget_linux::face::MenuAction) -> i32 {
    use claude_usage_widget_linux::desktop::{install, uninstall, Targets};
    use claude_usage_widget_linux::face::MenuAction;

    let Some(targets) = Targets::from_env() else {
        eprintln!("claude-usage-widget: cannot find your home folder (HOME is not set)");
        return 1;
    };
    match action {
        MenuAction::Install { autostart } => {
            let launcher = match std::env::current_exe() {
                Ok(p) => p.canonicalize().unwrap_or(p),
                Err(e) => {
                    eprintln!("claude-usage-widget: cannot find this program's own path: {e}");
                    return 1;
                }
            };
            match install(&targets, &launcher, autostart) {
                Ok(done) => {
                    println!("Added Claude Usage Widget to the application menu: {}", done.menu_entry.display());
                    match done.autostart {
                        Some(true) => println!("It will start when you log in."),
                        Some(false) => println!("It will not start when you log in."),
                        None => {}
                    }
                    0
                }
                Err(e) => {
                    eprintln!("claude-usage-widget: {e}");
                    1
                }
            }
        }
        MenuAction::Uninstall => match uninstall(&targets) {
            Ok(removed) => {
                println!("Removed {} file(s) for the application menu and autostart.", removed.len());
                0
            }
            Err(e) => {
                eprintln!("claude-usage-widget: {e}");
                1
            }
        },
    }
}

/// What to tell the user when `--sign-out` could not remove everything.
#[cfg(target_os = "linux")]
fn sign_out_failure(e: &claude_usage_widget_linux::store::SecretError) -> String {
    use claude_usage_widget_linux::store::SecretError;
    match e {
        SecretError::Denied => "Signed out here, but the keyring is locked — unlock it and run --sign-out again to remove the saved key.".into(),
        e => format!("Signed out here, but the saved key could not be removed ({e}) — run --sign-out again once that is fixed."),
    }
}

/// Hand over to the desktop binary. From a terminal with `--gui` it starts in its own
/// session with no stdio and the launcher exits, so closing the terminal doesn't kill it;
/// otherwise the launcher becomes the desktop binary (`exec`).
#[cfg(target_os = "linux")]
fn launch_desktop(gui: std::path::PathBuf, argv: &[String], detach: bool) -> ! {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new(gui);
    cmd.args(claude_usage_widget_linux::face::gui_args(argv, cfg!(debug_assertions)));
    if detach {
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // SAFETY: setsid is async-signal-safe and touches no Rust state.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        match cmd.spawn() {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("claude-usage-widget: cannot start the desktop face: {e}");
                std::process::exit(1);
            }
        }
    }
    let e = cmd.exec();
    eprintln!("claude-usage-widget: cannot start the desktop face: {e}");
    std::process::exit(1);
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use claude_usage_widget_linux::store::SecretError;

    #[test]
    fn a_locked_keyring_is_not_reported_as_signed_out() {
        let m = sign_out_failure(&SecretError::Denied);
        assert!(m.contains("keyring is locked") && m.contains("run --sign-out again"), "{m}");
        let m = sign_out_failure(&SecretError::Other("boom".into()));
        assert!(m.contains("boom") && m.contains("could not be removed"), "{m}");
    }
}
