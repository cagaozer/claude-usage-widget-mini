// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop application: owns the shared `Controller`, the widget window and its
//! timers, and connects GTK events to the controller.
//!
//! All state lives in a main-thread `thread_local`. Handlers borrow it only briefly and
//! never across anything that can run a nested loop (the context menu, window dragging),
//! because GTK can call back into this module from inside those loops.

use std::cell::RefCell;
#[cfg(debug_assertions)]
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk::glib::{self, ControlFlow};
use gtk::prelude::*;
use gtk::cairo;
use usage_core::controller::{Controller, Effect, Sink};
use usage_core::fetcher::Event;
use usage_core::geometry::{clamp_to_work_areas, default_position};
use usage_core::layout::{content_height, W};
use usage_core::menu::{build_menu, menu_action, Action, MenuSnapshot};
use usage_core::session::{Session, SessionStore};
use usage_core::settings::Settings;
use usage_core::view::AppState;

use crate::{draw, window};

pub enum StartMode {
    NeedSignIn,
    Session(Session),
    #[cfg(debug_assertions)]
    Demo,
}

/// What `main` hands over besides the start mode.
pub struct RunOpts {
    /// The private config directory (settings.json lives here).
    pub dir: PathBuf,
    /// Debug builds only (`--quit-after`): quit through the normal path after this many seconds.
    #[cfg(debug_assertions)]
    pub quit_after: Option<f64>,
}

/// How long a moved window must stay put before its position is written to disk.
const SAVE_DELAY: Duration = Duration::from_millis(500);

struct App {
    ctl: Controller,
    window: gtk::Window,
    area: gtk::DrawingArea,
    /// Org list as shown in the last context menu (see `MenuSnapshot`).
    menu_snapshot: MenuSnapshot,
    /// The open popup menu, kept alive while it is shown.
    menu: Option<gtk::Menu>,
    /// Where the window is now (from `configure-event`) and where it was last saved.
    pos: Option<(i32, i32)>,
    saved_pos: Option<(i32, i32)>,
    /// Bumped on every move; a save timer only acts if no newer move happened (debounce).
    move_gen: u64,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` with the app state, unless it doesn't exist or is already borrowed further up
/// the stack (a re-entrant GTK callback), in which case nothing happens.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}

/// Demo mode (debug builds): remembers nothing, so signing out of the demo can never
/// reach the user's real session.
#[cfg(debug_assertions)]
struct DemoStore;

#[cfg(debug_assertions)]
impl SessionStore for DemoStore {
    fn load(&self) -> Option<Session> {
        None
    }
    fn save(&self, _: &Session) -> io::Result<()> {
        Ok(())
    }
    fn clear(&self) {}
}

impl App {
    fn height(&self) -> i32 {
        content_height(&self.ctl.view(chrono::Utc::now()))
    }

    fn run_effects(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Relayout => self.relayout(),
                Effect::Opacity(pct) => self.window.set_opacity(pct as f64 / 100.0),
                // The sign-in web view uses a non-persistent data store: nothing to delete.
                Effect::SignInCleanup => {}
            }
        }
    }

    /// Resize to fit the content (the top-left corner stays put) and repaint.
    fn relayout(&self) {
        let h = self.height();
        self.window.set_size_request(W, h);
        self.area.set_size_request(W, h);
        self.window.resize(W, h);
        self.area.queue_draw();
    }

    /// Move the window fully onto a monitor if it isn't. The saved position is kept, so
    /// the widget goes back there at the next start if that monitor returns.
    fn keep_on_screen(&self) {
        let (x, y) = self.window.position();
        let (areas, primary) = window::work_areas();
        let p = clamp_to_work_areas((x, y), (W, self.height()), &areas, primary);
        if p != (x, y) {
            self.window.move_(p.0, p.1);
        }
    }
}

/// Create the widget and run the GTK main loop. Returns when the widget quits.
pub fn run(start: StartMode, opts: RunOpts) -> ExitCode {
    let settings = Settings::load(&opts.dir);
    let store: Box<dyn SessionStore> = match start {
        #[cfg(debug_assertions)]
        StartMode::Demo => Box::new(DemoStore),
        // The desktop face never writes the key to a file: keyring only.
        _ => Box::new(claude_usage_widget_linux::store::LinuxStore::new_keyring_only()),
    };
    // Fetch events arrive on the fetch thread; hop to the main loop to apply them.
    let sink: Sink = Arc::new(|gen, ev| {
        glib::MainContext::default().invoke(move || on_posted(gen, ev));
    });
    let ctl = Controller::new(opts.dir.clone(), settings, store, sink);

    let height = content_height(&ctl.view(chrono::Utc::now()));
    let widgets = window::create(height, ctl.settings.opacity_pct);

    // Restore the saved position if it's still on a monitor, else top-right of the main one.
    let (areas, primary) = window::work_areas();
    let size = (W, height);
    let (x, y) = match ctl.settings.pos {
        Some(p) => clamp_to_work_areas(p, size, &areas, primary),
        None => default_position(size, primary),
    };
    widgets.window.move_(x, y);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            ctl,
            window: widgets.window.clone(),
            area: widgets.area.clone(),
            menu_snapshot: MenuSnapshot::default(),
            menu: None,
            pos: Some((x, y)),
            saved_pos: Some((x, y)),
            move_gen: 0,
        })
    });

    with_app(|a| {
        let fx = match start {
            StartMode::Session(s) => a.ctl.start_with_session(s),
            StartMode::NeedSignIn => a.ctl.set_state(AppState::SignedOut),
            #[cfg(debug_assertions)]
            StartMode::Demo => {
                let mut fx = a.ctl.set_state(AppState::Loading);
                fx.extend(a.ctl.start(Box::new(usage_core::demo::DemoSource::default()), None));
                fx
            }
        };
        a.run_effects(fx);
    });
    // Outside the borrow: showing may emit signals that read the state.
    widgets.window.show_all();

    // Redraw once a minute so countdowns stay current between fetches.
    glib::timeout_add_seconds_local(60, || {
        with_app(|a| a.area.queue_draw());
        ControlFlow::Continue
    });
    // SIGINT and SIGTERM only set a flag; a short timer notices it and leaves through the
    // normal quit path (a signal handler itself can't touch GTK).
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        if let Err(e) = signal_hook::flag::register(sig, stop.clone()) {
            eprintln!("claude-usage-widget-gui: cannot watch signal {sig}: {e}");
        }
    }
    glib::timeout_add_local(Duration::from_millis(100), move || {
        if stop.load(Ordering::Relaxed) {
            quit();
            return ControlFlow::Break;
        }
        ControlFlow::Continue
    });
    #[cfg(debug_assertions)]
    if let Some(secs) = opts.quit_after {
        glib::timeout_add_local_once(Duration::from_secs_f64(secs.max(0.0)), quit);
    }

    gtk::main();
    ExitCode::SUCCESS
}

/// Apply a fetcher event on the main thread.
fn on_posted(gen: u64, ev: Event) {
    with_app(|a| {
        let fx = a.ctl.handle_posted(gen, ev);
        a.run_effects(fx);
    });
}

/// From the drawing area's `draw` signal.
pub fn paint(cr: &cairo::Context) {
    APP.with(|cell| {
        // Read-only borrow; if the state is mutably borrowed, skip this frame (a repaint
        // is always requested again after the change).
        if let Ok(slot) = cell.try_borrow() {
            if let Some(a) = slot.as_ref() {
                let view = a.ctl.view(chrono::Utc::now());
                draw::paint(cr, &view, content_height(&view) as f64);
            }
        }
    });
}

/// While signed out (or signing in) a click anywhere means "sign in", so it must not start
/// a drag.
fn click_is_sign_in() -> bool {
    with_app(|a| matches!(a.ctl.state, AppState::SignedOut | AppState::SigningIn)).unwrap_or(false)
}

/// Mouse press. Left outside the ✕ starts a window drag (unless signed out); right opens the menu.
pub fn on_press(button: u32, x: f64, y: f64, root_x: i32, root_y: i32, time: u32) {
    match button {
        1 if !draw::on_close(x, y) && !click_is_sign_in() => {
            // Hand the drag to the window manager. The new position is saved from the
            // configure events it causes. No borrow is held here.
            if let Some(w) = with_app(|a| a.window.clone()) {
                w.begin_move_drag(1, root_x, root_y, time);
            }
        }
        3 => show_menu(),
        _ => {}
    }
}

/// Mouse release. On the ✕ quits; anywhere while signed out opens sign-in.
pub fn on_release(button: u32, x: f64, y: f64) {
    if button != 1 {
        return;
    }
    if draw::on_close(x, y) {
        quit();
    } else if click_is_sign_in() {
        begin_sign_in();
    }
}

/// Build the popup from the shared menu model and show it at the pointer.
fn show_menu() {
    let Some(menu) = with_app(|a| {
        let (entries, snap) = build_menu(&a.ctl);
        a.menu_snapshot = snap;
        let menu = window::build_menu(&entries);
        a.menu = Some(menu.clone());
        menu
    }) else {
        return;
    };
    // Returns at once; the chosen item calls `on_menu_command` from the main loop.
    menu.popup_at_pointer(gtk::current_event().as_ref());
}

pub fn on_menu_command(id: usize) {
    let Some(action) = with_app(|a| menu_action(id, &a.menu_snapshot)) else { return };
    // Deferred to the main loop so nothing runs inside the menu's own signal handling.
    glib::idle_add_local_once(move || match action {
        Action::SignIn => begin_sign_in(),
        Action::Quit => quit(),
        action => {
            with_app(|a| {
                let fx = a.ctl.apply(action);
                a.run_effects(fx);
            });
        }
    });
}

/// Open the sign-in window. (Added with the sign-in task; until then a click does nothing.)
fn begin_sign_in() {}

/// The window moved or was resized (`configure-event`). Remember where, and write it to
/// disk once it has been still for a moment.
pub fn on_configure(pos: (i32, i32)) {
    let Some(gen) = with_app(|a| {
        if a.ctl.quitting || a.pos == Some(pos) {
            return None;
        }
        a.pos = Some(pos);
        a.move_gen += 1;
        Some(a.move_gen)
    })
    .flatten() else {
        return;
    };
    glib::timeout_add_local_once(SAVE_DELAY, move || {
        with_app(|a| {
            if a.move_gen == gen {
                a.save_position();
            }
        });
    });
}

impl App {
    fn save_position(&mut self) {
        if self.pos.is_some() && self.pos != self.saved_pos {
            self.ctl.settings.pos = self.pos;
            self.ctl.save_settings();
            self.saved_pos = self.pos;
        }
    }
}

/// Monitors changed: don't stay stranded where no screen is.
pub fn keep_on_screen() {
    with_app(|a| a.keep_on_screen());
}

/// Quit: hide, stop the fetch thread, save position and settings, leave the main loop.
/// Safe to call more than once.
pub fn quit() {
    let proceed = with_app(|a| {
        if a.ctl.quitting {
            return false;
        }
        a.save_position();
        a.window.hide();
        a.ctl.prepare_quit() // stops the fetch thread (without waiting), saves settings
    })
    .unwrap_or(false);
    if proceed {
        gtk::main_quit();
    }
}
