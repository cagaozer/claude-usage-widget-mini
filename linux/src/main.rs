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
        return;
    }
    if args.version {
        println!("claude-usage-widget {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if args.sign_out {
        if args.sign_in {
            eprintln!("claude-usage-widget: --sign-in and --sign-out cannot be used together");
            std::process::exit(2);
        }
        use usage_core::session::SessionStore;
        claude_usage_widget_linux::store::LinuxStore::new_default().clear();
        println!("Signed out.");
        return;
    }

    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let env = Env {
        display: set("DISPLAY") || set("WAYLAND_DISPLAY"),
        gui_binary: gui_binary_available(),
        tty: std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
    };
    match choose(args.flags, env) {
        Face::NoDisplay => {
            eprintln!("claude-usage-widget: no terminal or display to show the widget in (try --tui in a terminal)");
            std::process::exit(2);
        }
        Face::Console => {
            use claude_usage_widget_linux::{store::LinuxStore, tui::app};
            let opts = app::RunOpts { demo: args.demo, sign_in: args.sign_in, quit_after: args.quit_after, panic_after: args.panic_after };
            std::process::exit(match app::run(Box::new(LinuxStore::new_default()), opts) {
                c if c == std::process::ExitCode::SUCCESS => 0,
                _ => 1,
            });
        }
        face => println!("{face:?}"),
    }
}

/// `claude-usage-widget-gui` next to this executable, or on `PATH`.
#[cfg(target_os = "linux")]
fn gui_binary_available() -> bool {
    const NAME: &str = "claude-usage-widget-gui";
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(NAME)))
        .is_some_and(|p| p.is_file());
    beside
        || std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(NAME).is_file()))
}

#[cfg(not(target_os = "linux"))]
fn main() {}
