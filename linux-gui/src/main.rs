// SPDX-License-Identifier: GPL-3.0-or-later
//! Claude Usage Widget for Linux: the desktop face (a floating GTK panel).
//!
//! Linux-only. On other targets this crate builds an empty program so that
//! `cargo build --workspace` works on any OS.

#[cfg(target_os = "linux")]
mod aboutbox;
#[cfg(target_os = "linux")]
mod app;
#[cfg(target_os = "linux")]
mod draw;
#[cfg(target_os = "linux")]
mod menu;
#[cfg(target_os = "linux")]
mod signin;
#[cfg(target_os = "linux")]
mod theme;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    use app::{RunOpts, StartMode};
    use claude_usage_widget_linux::{face::parse_args, paths, store::LinuxStore};
    use std::process::ExitCode;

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

    // Without a usable config directory (no HOME, a read-only config home) the widget still
    // runs: settings are the defaults and are not saved.
    let dir = paths::config_dir_or_default();
    // One widget per user; a second launch exits quietly. The lock lives as long as `_lock`.
    // If the lock file can't be opened at all, run without one rather than not at all.
    let _lock = match paths::lock_instance(&dir) {
        paths::Instance::Held(f) => Some(f),
        paths::Instance::Other => return ExitCode::SUCCESS,
        paths::Instance::Unavailable => None,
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
    // The window class (WM_CLASS) and the program name are the app id, so the desktop
    // matches the windows to the menu entry.
    gtk::glib::set_prgname(Some(claude_usage_widget_linux::desktop::APP_ID));
    if let Err(e) = gtk::init() {
        eprintln!("claude-usage-widget-gui: cannot open the display: {e}");
        return ExitCode::FAILURE;
    }

    // The class is read when a window is created, so setting it right after init is early enough
    // (the binding refuses to run before init).
    gtk::gdk::set_program_class(claude_usage_widget_linux::desktop::APP_ID);
    // Every window (widget, Sign-in, About) gets the app icon; sizes that fail to decode are skipped.
    let icons: Vec<gtk::gdk_pixbuf::Pixbuf> = claude_usage_widget_linux::desktop::ICON_PNGS
        .iter()
        .filter_map(|(_, bytes)| gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(*bytes)).ok())
        .collect();
    gtk::Window::set_default_icon_list(&icons);

    // The stored session (keyring, or the console's file; the desktop never writes one).
    // Demo mode (debug builds) never reads it.
    #[cfg(debug_assertions)]
    if let Some(url) = args.signin_url.clone() {
        signin::set_url_override(url);
    }
    let start = if cfg!(debug_assertions) && (args.demo || args.stall_source || args.signin_smoke || args.about_smoke || args.first_launch_smoke) {
        #[cfg(debug_assertions)]
        {
            if args.first_launch_smoke {
                StartMode::FirstLaunchSmoke
            } else if args.about_smoke {
                StartMode::AboutSmoke
            } else if args.signin_smoke {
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
        app::start_for(LinuxStore::new_desktop().load_state())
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
