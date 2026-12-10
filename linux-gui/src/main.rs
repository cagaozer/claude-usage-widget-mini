// SPDX-License-Identifier: GPL-3.0-or-later
//! Claude Usage Widget for Linux: the desktop face (a floating GTK panel).
//!
//! Linux-only. On other targets this crate builds an empty program so that
//! `cargo build --workspace` works on any OS.

#[cfg(target_os = "linux")]
mod app;
#[cfg(target_os = "linux")]
mod draw;
#[cfg(target_os = "linux")]
mod menu;
#[cfg(target_os = "linux")]
mod signin;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use app::{RunOpts, StartMode};
    use claude_usage_widget_linux::{face::parse_args, paths, store::LinuxStore};
    use std::process::ExitCode;
    use usage_core::session::SessionStore;

    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("claude-usage-widget-gui: {e}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("Usage: claude-usage-widget-gui [--help] [--version]");
        return ExitCode::SUCCESS;
    }
    if args.version {
        println!("claude-usage-widget-gui {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let Some(dir) = paths::config_dir() else {
        eprintln!("claude-usage-widget-gui: cannot create the settings folder under ~/.config");
        return ExitCode::FAILURE;
    };
    // One widget per user; a second launch exits quietly. The lock lives as long as `_lock`.
    let Some(_lock) = usage_core::instance::lock_single_instance(&dir) else {
        return ExitCode::SUCCESS;
    };

    // Run through XWayland when there is one: only X11 windows can stay on top and keep
    // their position under GNOME's Wayland session.
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") {
        if set("DISPLAY") {
            gtk::gdk::set_allowed_backends("x11");
        } else {
            eprintln!("claude-usage-widget: Wayland without XWayland — the widget can't stay on top or keep its position");
        }
    }
    if let Err(e) = gtk::init() {
        eprintln!("claude-usage-widget-gui: cannot open the display: {e}");
        return ExitCode::FAILURE;
    }

    // The stored session, from the keyring only (the desktop face never uses a file).
    // Demo mode (debug builds) never reads it.
    let start = if cfg!(debug_assertions) && (args.demo || args.stall_source || args.signin_smoke) {
        #[cfg(debug_assertions)]
        {
            if let Some(url) = args.signin_url.clone() {
                signin::set_url_override(url);
            }
            if args.signin_smoke {
                StartMode::SigninSmoke
            } else if args.stall_source {
                StartMode::Stalled
            } else {
                StartMode::Demo
            }
        }
        #[cfg(not(debug_assertions))]
        {
            StartMode::NeedSignIn
        }
    } else {
        match LinuxStore::new_keyring_only().load() {
            Some(s) => StartMode::Session(s),
            None => StartMode::NeedSignIn,
        }
    };
    let opts = RunOpts {
        dir,
        #[cfg(debug_assertions)]
        quit_after: args.quit_after,
    };
    app::run(start, opts)
}

#[cfg(not(target_os = "linux"))]
fn main() {}
