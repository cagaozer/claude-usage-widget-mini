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
use gtk::{cairo, gdk};
use claude_usage_widget_linux::store::LoadState;
use usage_core::controller::{Controller, Effect, Sink};
use usage_core::fetcher::Event;
use usage_core::geometry::{clamp_to_work_areas, default_position};
use usage_core::layout::{self, content_height, W};
use usage_core::menu::MenuSnapshot;
use usage_core::session::{Session, SessionStore};
use usage_core::settings::Settings;
use usage_core::view::AppState;

use crate::{aboutbox, draw, menu, signin, theme, window};

pub enum StartMode {
    /// The keyring answered and holds no session: a first launch, so sign-in opens at once.
    NeedSignIn,
    /// No session and no way to tell whether one exists (keyring locked or missing): the
    /// signed-out panel, and sign-in only when the user asks.
    SignedOut,
    Session(Session),
    #[cfg(debug_assertions)]
    Demo,
    /// Debug builds only: open the sign-in window at once; whatever it returns is dropped
    /// and nothing is stored.
    #[cfg(debug_assertions)]
    SigninSmoke,
    /// Debug builds only: a first launch with nothing stored (sign-in opens by itself).
    #[cfg(debug_assertions)]
    FirstLaunchSmoke,
    /// Debug builds only: demo data, with the About window opened at once (never checks).
    #[cfg(debug_assertions)]
    AboutSmoke,
    /// Debug builds only: every request hangs for 10 s (tests that quitting never waits for one).
    #[cfg(debug_assertions)]
    Stalled,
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
/// How long a press may go without the window moving before it no longer counts as a drag.
const PRESS_GRACE: Duration = Duration::from_secs(3);

pub struct App {
    pub ctl: Controller,
    window: gtk::Window,
    area: gtk::DrawingArea,
    /// Org list as shown in the last context menu (see `MenuSnapshot`).
    pub menu_snapshot: MenuSnapshot,
    /// The open popup menu, kept alive while it is shown.
    pub menu: Option<gtk::Menu>,
    /// Whether the desktop prefers dark (what "Match system" follows).
    system_dark: bool,
    /// GNOME's interface settings, kept alive for their change signal.
    desktop_settings: Option<gtk::gio::Settings>,
    /// Where the window is, where the user put it, and what is on disk.
    track: PosTracker,
    /// Debug builds only: running `--signin-smoke` (nothing is ever stored).
    #[cfg(debug_assertions)]
    smoke: bool,
}

/// Decides when the window's position is written to disk. Only positions the user dragged
/// the panel to are saved. Any other move (the app pulling the panel back onto a screen
/// after a monitor change, the window manager placing or adjusting it, a resize) only
/// updates where the window is now, so the saved spot survives and the panel returns there
/// when the monitor does.
#[derive(Debug)]
struct PosTracker {
    /// Where the window is now.
    live: Option<(i32, i32)>,
    /// Where the current (or last) drag put it.
    wanted: Option<(i32, i32)>,
    /// What the settings file holds (or will keep holding).
    saved: Option<(i32, i32)>,
    /// The user pressed the panel to drag it and the drag has not settled yet.
    dragging: bool,
    /// Bumped on every press and drag step; a timer only acts if nothing newer happened.
    gen: u64,
    /// Timer rounds in a row that found the button still held (reset by any new step).
    holds: u32,
}

/// Give up waiting for a held button after this many timer rounds (about a minute), so a
/// button the pointer query wrongly reports as held can't keep a drag open forever.
const MAX_HOLDS: u32 = 120;

/// What a timer found.
#[derive(Debug, PartialEq)]
enum Due {
    /// Something newer happened since; this timer is obsolete.
    Stale,
    /// The button is still down (a pause mid-drag): keep the drag open, check again later.
    Held,
    /// The drag is over. The dragged-to position to write, if it differs from what is saved.
    Settled { save: Option<(i32, i32)> },
}

impl PosTracker {
    fn new(at: (i32, i32)) -> Self {
        Self { live: Some(at), wanted: Some(at), saved: Some(at), dragging: false, gen: 0, holds: 0 }
    }

    /// The user pressed the panel and a window-manager drag starts. Returns the generation
    /// to arm a timer with, which ends the drag if it never moves.
    fn press(&mut self) -> u64 {
        self.dragging = true;
        self.gen += 1;
        self.holds = 0;
        self.gen
    }

    /// Whether the app may move the window itself (not while the user is dragging it).
    fn may_clamp(&self) -> bool {
        !self.dragging
    }

    /// The window reports position `p`. Returns the generation to arm the settle timer
    /// with if this is a step of a drag.
    fn configured(&mut self, p: (i32, i32)) -> Option<u64> {
        self.live = Some(p);
        if !self.dragging {
            return None;
        }
        self.wanted = Some(p);
        self.gen += 1;
        self.holds = 0;
        Some(self.gen)
    }

    /// The timer for `gen` fired; `button_held` is whether the pointer button is still down.
    /// A pause in the middle of a drag keeps it open, so the final drop spot is still saved.
    fn due(&mut self, gen: u64, button_held: bool) -> Due {
        if gen != self.gen {
            return Due::Stale;
        }
        if button_held && self.dragging && self.holds < MAX_HOLDS {
            self.holds += 1;
            return Due::Held;
        }
        self.dragging = false;
        Due::Settled { save: self.flush() }
    }

    /// The position to write now (when the drag settles, or at quit), if it changed.
    fn flush(&mut self) -> Option<(i32, i32)> {
        if self.wanted != self.saved {
            self.saved = self.wanted;
            self.wanted
        } else {
            None
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` with the app state, unless it doesn't exist or is already borrowed further up
/// the stack (a re-entrant GTK callback), in which case nothing happens.
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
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

/// A source whose requests take 10 s (debug builds; see `StartMode::Stalled`).
#[cfg(debug_assertions)]
struct StallSource;

#[cfg(debug_assertions)]
impl usage_core::source::UsageSource for StallSource {
    fn list_orgs(&mut self) -> Result<Vec<usage_core::usage::Org>, usage_core::source::FetchError> {
        std::thread::sleep(Duration::from_secs(10));
        Err(usage_core::source::FetchError::Network("stalled".into()))
    }
    fn fetch_usage(&mut self, _: &str) -> Result<usage_core::usage::UsageState, usage_core::source::FetchError> {
        std::thread::sleep(Duration::from_secs(10));
        Err(usage_core::source::FetchError::Network("stalled".into()))
    }
}

impl App {
    fn height(&self) -> i32 {
        content_height(&self.ctl.view(chrono::Utc::now()))
    }

    pub fn run_effects(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Relayout => self.relayout(),
                Effect::Opacity(pct) => self.window.set_opacity(pct as f64 / 100.0),
                // The sign-in web view uses a non-persistent data store: nothing to delete.
                Effect::SignInCleanup => {}
            }
        }
    }

    /// Store a fresh session. Debug smoke mode stores nothing and keeps nothing.
    fn can_keep_session(&mut self, s: &Session) -> bool {
        #[cfg(debug_assertions)]
        if self.smoke {
            return false;
        }
        claude_usage_widget_linux::store::LinuxStore::new_desktop().save(s).is_ok()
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
    fn keep_on_screen(&mut self) {
        if !self.track.may_clamp() {
            return; // mid-drag: the user is placing it; checked again when the drag settles
        }
        let (x, y) = self.window.position();
        let (areas, primary) = window::work_areas();
        let p = clamp_to_work_areas((x, y), (W, self.height()), &areas, primary);
        if p != (x, y) {
            self.window.move_(p.0, p.1);
        }
    }
}

/// What to start with, given what the store found. Sign-in opens by itself only when the
/// keyring was reachable and empty; a locked or missing keyring may still hold a session.
pub fn start_for(found: LoadState) -> StartMode {
    match found {
        LoadState::Session(s) => StartMode::Session(s),
        LoadState::Empty => StartMode::NeedSignIn,
        LoadState::Locked | LoadState::Unavailable => StartMode::SignedOut,
    }
}

/// Create the widget and run the GTK main loop. Returns when the widget quits.
pub fn run(start: StartMode, opts: RunOpts) -> ExitCode {
    let settings = Settings::load(&opts.dir);
    #[cfg(debug_assertions)]
    let smoke = matches!(start, StartMode::SigninSmoke);
    #[cfg(debug_assertions)]
    let about_smoke = matches!(start, StartMode::AboutSmoke);
    // A first launch (nothing stored) asks the user to sign in without waiting for a click.
    #[cfg(debug_assertions)]
    let first_launch = matches!(start, StartMode::NeedSignIn | StartMode::FirstLaunchSmoke);
    #[cfg(not(debug_assertions))]
    let first_launch = matches!(start, StartMode::NeedSignIn);
    let store: Box<dyn SessionStore> = match start {
        #[cfg(debug_assertions)]
        StartMode::Demo | StartMode::Stalled | StartMode::SigninSmoke | StartMode::AboutSmoke | StartMode::FirstLaunchSmoke => Box::new(DemoStore),
        // The desktop face never writes the key to a file (it only reads the console's).
        _ => Box::new(claude_usage_widget_linux::store::LinuxStore::new_desktop()),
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

    let desktop_settings = theme::desktop_settings();
    let system_dark = theme::system_dark(desktop_settings.as_ref());
    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            ctl,
            window: widgets.window.clone(),
            area: widgets.area.clone(),
            menu_snapshot: MenuSnapshot::default(),
            menu: None,
            system_dark,
            desktop_settings,
            track: PosTracker::new((x, y)),
            #[cfg(debug_assertions)]
            smoke,
        })
    });

    with_app(|a| {
        let fx = match start {
            StartMode::Session(s) => a.ctl.start_with_session(s),
            StartMode::NeedSignIn | StartMode::SignedOut => a.ctl.set_state(AppState::SignedOut),
            #[cfg(debug_assertions)]
            StartMode::FirstLaunchSmoke => a.ctl.set_state(AppState::SignedOut),
            #[cfg(debug_assertions)]
            StartMode::Demo | StartMode::AboutSmoke => {
                let mut fx = a.ctl.set_state(AppState::Loading);
                fx.extend(a.ctl.start(Box::new(usage_core::demo::DemoSource::default()), None));
                fx
            }
            #[cfg(debug_assertions)]
            StartMode::SigninSmoke => a.ctl.set_state(AppState::SignedOut),
            #[cfg(debug_assertions)]
            StartMode::Stalled => {
                let mut fx = a.ctl.set_state(AppState::Loading);
                fx.extend(a.ctl.start(Box::new(StallSource), None));
                fx
            }
        };
        a.run_effects(fx);
    });
    // Outside the borrow: showing may emit signals that read the state.
    widgets.window.show_all();
    #[cfg(debug_assertions)]
    if smoke {
        begin_sign_in();
    }
    #[cfg(debug_assertions)]
    if about_smoke {
        show_about();
    }
    // Once the main loop runs, so the signed-out panel is already up behind the window.
    if first_launch {
        glib::idle_add_local_once(begin_sign_in);
    }
    // Follow the desktop's light/dark choice while running.
    let desktop = with_app(|a| a.desktop_settings.clone()).flatten();
    theme::watch(desktop.as_ref(), on_system_theme_changed);

    // Redraw once a minute so countdowns stay current between fetches.
    glib::timeout_add_seconds_local(60, || {
        with_app(|a| a.area.queue_draw());
        ControlFlow::Continue
    });
    // SIGINT and SIGTERM only set a flag; a short timer notices it and leaves through the
    // normal quit path (a signal handler itself can't touch GTK).
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        // Registered first, so it only fires on the second signal (the flag is already set):
        // a hung loop can still be killed with another Ctrl+C or `kill`.
        if let Err(e) = signal_hook::flag::register_conditional_shutdown(sig, 1, stop.clone()) {
            eprintln!("claude-usage-widget-gui: cannot watch signal {sig}: {e}");
        }
        if let Err(e) = signal_hook::flag::register(sig, stop.clone()) {
            eprintln!("claude-usage-widget-gui: cannot watch signal {sig}: {e}");
        }
    }
    glib::timeout_add_local(Duration::from_millis(100), move || {
        if stop.load(Ordering::Relaxed) {
            quit();
            // Keep trying until the quit has really started (it can be deferred).
            if with_app(|a| a.ctl.quitting) == Some(true) {
                return ControlFlow::Break;
            }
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
                let look = draw::Look {
                    palette: layout::palette(a.ctl.settings.theme, a.system_dark),
                    attention: usage_core::view::attention(&a.ctl.state),
                    rounded: WidgetExt::screen(&a.window).is_some_and(|s| s.is_composited()),
                };
                draw::paint(cr, &view, content_height(&view) as f64, look);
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
pub fn on_press(ev: &gdk::EventButton) {
    let (x, y) = ev.position();
    let (rx, ry) = ev.root();
    let (root_x, root_y, time) = (rx as i32, ry as i32, ev.time());
    match ev.button() {
        1 if !draw::on_close(x, y) && !click_is_sign_in() => {
            // Hand the drag to the window manager. The new position is saved from the
            // configure events it causes. No borrow is held here.
            let started = with_app(|a| (a.window.clone(), a.track.press()));
            if let Some((w, gen)) = started {
                settle_after(gen, PRESS_GRACE);
                w.begin_move_drag(1, root_x, root_y, time);
            }
        }
        3 => menu::popup(ev),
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

/// Open the sign-in window, or bring it to the front if it is already open.
pub fn begin_sign_in() {
    // Nothing new once the app is leaving (a menu click or idle callback can arrive late).
    if with_app(|a| a.ctl.quitting).unwrap_or(true) {
        return;
    }
    if signin::is_open() {
        signin::present();
        return;
    }
    let fx = with_app(|a| a.ctl.set_state(AppState::SigningIn));
    if let Some(fx) = fx {
        with_app(|a| a.run_effects(fx));
    }
    signin::open(Box::new(sign_in_done));
}

/// The desktop's light/dark choice may have changed: read it again and redraw. If a handler
/// further up the stack holds the app state, try again from the main loop.
fn on_system_theme_changed() {
    let done = with_app(|a| {
        a.system_dark = theme::system_dark(a.desktop_settings.as_ref());
        a.area.queue_draw();
    });
    if done.is_none() {
        glib::idle_add_local_once(on_system_theme_changed);
    }
}

/// Open the About window (or bring the open one to the front).
pub fn show_about() {
    if let Some(w) = with_app(|a| a.window.clone()) {
        aboutbox::open(&w);
    }
}

/// The sign-in window is over: a session, or None if the user closed it.
fn sign_in_done(result: Option<Session>) {
    with_app(|a| {
        let fx = match result {
            // The desktop face never writes the key to a file, so it is stored through the
            // keyring only. If that fails (locked, dismissed, no Secret Service) nothing is
            // kept anywhere and the widget shows Signed out.
            Some(s) if a.can_keep_session(&s) => a.ctl.start_with_session(s),
            _ => a.ctl.set_state(AppState::SignedOut),
        };
        a.run_effects(fx);
    });
}

/// The window moved or was resized (`configure-event`). Remember where, and write it to
/// disk once it has been still for a moment.
pub fn on_configure(pos: (i32, i32)) {
    let Some(gen) = with_app(|a| if a.ctl.quitting { None } else { a.track.configured(pos) }).flatten() else {
        return;
    };
    settle_after(gen, SAVE_DELAY);
}

/// After `delay` without anything newer: if the button is still down, wait some more;
/// otherwise end the drag and write its position.
fn settle_after(gen: u64, delay: Duration) {
    glib::timeout_add_local_once(delay, move || {
        let held = button_held();
        let due = with_app(|a| {
            let d = a.track.due(gen, held);
            if let Due::Settled { save: Some(p) } = d {
                a.write_position(p);
            }
            d
        });
        match due {
            Some(Due::Held) => settle_after(gen, SAVE_DELAY),
            Some(Due::Settled { .. }) => keep_on_screen(), // a monitor change during the drag was put off
            _ => {}
        }
    });
}

/// Whether the left pointer button is down right now.
fn button_held() -> bool {
    let Some(window) = with_app(|a| a.window.clone()) else { return false };
    let pointer = gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.pointer());
    match (WidgetExt::window(&window), pointer) {
        (Some(w), Some(p)) => w.device_position(&p).3.contains(gdk::ModifierType::BUTTON1_MASK),
        _ => false,
    }
}

impl App {
    fn write_position(&mut self, p: (i32, i32)) {
        self.ctl.settings.pos = Some(p);
        self.ctl.save_settings();
    }

    /// Write the user's spot now, if it changed (at quit).
    fn save_position(&mut self) {
        if let Some(p) = self.track.flush() {
            self.write_position(p);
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
    // A failed borrow means a handler further up the stack is running (re-entrant call):
    // try again from the main loop instead of dropping the request.
    let Ok(proceed) = APP.with(|cell| {
        let mut slot = cell.try_borrow_mut().map_err(|_| ())?;
        Ok::<bool, ()>(match slot.as_mut() {
            Some(a) if !a.ctl.quitting => {
                a.save_position();
                signin::close_now();
                aboutbox::close_now();
                a.window.hide();
                a.ctl.prepare_quit() // stops the fetch thread (without waiting), saves settings
            }
            _ => false,
        })
    }) else {
        glib::idle_add_local_once(quit);
        return;
    };
    if proceed {
        gtk::main_quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_reachable_keyring_opens_sign_in_by_itself() {
        let s = Session { session_key: "k".into(), last_active_org: None };
        assert!(matches!(start_for(LoadState::Session(s)), StartMode::Session(_)));
        assert!(matches!(start_for(LoadState::Empty), StartMode::NeedSignIn));
        assert!(matches!(start_for(LoadState::Locked), StartMode::SignedOut));
        assert!(matches!(start_for(LoadState::Unavailable), StartMode::SignedOut));
    }

    /// A press, then the window manager reports each step of the drag.
    fn drag(t: &mut PosTracker, steps: &[(i32, i32)]) -> u64 {
        t.press();
        steps.iter().fold(0, |_, &p| t.configured(p).expect("a drag step arms the timer"))
    }

    #[test]
    fn a_drag_is_saved_once_it_settles() {
        let mut t = PosTracker::new((10, 10));
        t.press();
        let g1 = t.configured((20, 20)).unwrap();
        let g2 = t.configured((30, 30)).unwrap();
        assert_eq!(t.due(g1, false), Due::Stale, "an older timer must not save mid-drag");
        assert_eq!(t.due(g2, false), Due::Settled { save: Some((30, 30)) });
        assert!(t.may_clamp());
        assert_eq!(t.flush(), None, "nothing new to write");
    }

    #[test]
    fn moves_without_a_drag_are_never_saved() {
        let mut t = PosTracker::new((1000, 100));
        // The monitor went away: we clamp to (548,100), the window manager lands at (551,97).
        assert_eq!(t.configured((548, 100)), None);
        assert_eq!(t.configured((551, 97)), None);
        assert_eq!(t.flush(), None, "not at quit either");
        assert_eq!(t.saved, Some((1000, 100)));
    }

    #[test]
    fn two_re_clamps_in_a_row_are_not_saved() {
        let mut t = PosTracker::new((1000, 100));
        t.configured((548, 100)); // monitors-changed
        t.configured((500, 100)); // size-changed right after
        assert_eq!(t.flush(), None);
    }

    #[test]
    fn the_app_does_not_move_the_window_during_a_drag() {
        let mut t = PosTracker::new((10, 10));
        let g = drag(&mut t, &[(1000, 100)]);
        assert!(!t.may_clamp(), "a re-clamp mid-drag would replace the spot the user chose");
        assert_eq!(t.due(g, false), Due::Settled { save: Some((1000, 100)) });
        assert!(t.may_clamp(), "and is allowed again once it settles");
    }

    #[test]
    fn a_drag_after_a_re_clamp_is_saved() {
        let mut t = PosTracker::new((1000, 100));
        t.configured((548, 100));
        let g = drag(&mut t, &[(300, 200)]);
        assert_eq!(t.due(g, false), Due::Settled { save: Some((300, 200)) });
    }

    #[test]
    fn a_press_without_movement_saves_nothing() {
        let mut t = PosTracker::new((10, 10));
        let g = t.press();
        assert_eq!(t.due(g, false), Due::Settled { save: None });
        assert!(t.may_clamp(), "the press no longer counts as a drag");
        assert_eq!(t.configured((5, 5)), None, "a later move is not a drag");
        assert_eq!(t.flush(), None);
    }

    #[test]
    fn a_drag_cut_short_by_quit_is_saved() {
        let mut t = PosTracker::new((10, 10));
        drag(&mut t, &[(40, 40)]);
        assert_eq!(t.flush(), Some((40, 40)));
    }

    #[test]
    fn a_pause_with_the_button_held_keeps_the_drag_open() {
        let mut t = PosTracker::new((10, 10));
        let g = drag(&mut t, &[(100, 100)]);
        assert_eq!(t.due(g, true), Due::Held, "paused, but the button is down");
        assert!(!t.may_clamp());
        // The drag goes on after the pause: the drop spot is what gets saved.
        let g2 = t.configured((300, 250)).expect("still a drag step");
        assert_eq!(t.due(g, true), Due::Stale);
        assert_eq!(t.due(g2, false), Due::Settled { save: Some((300, 250)) });
    }

    #[test]
    fn a_press_held_past_the_grace_then_dragged_is_saved() {
        let mut t = PosTracker::new((10, 10));
        let g = t.press();
        assert_eq!(t.due(g, true), Due::Held);
        let g2 = t.configured((70, 80)).unwrap();
        assert_eq!(t.due(g2, false), Due::Settled { save: Some((70, 80)) });
    }

    #[test]
    fn release_after_a_pause_settles_and_saves() {
        let mut t = PosTracker::new((10, 10));
        let g = drag(&mut t, &[(100, 100)]);
        assert_eq!(t.due(g, true), Due::Held);
        assert_eq!(t.due(g, false), Due::Settled { save: Some((100, 100)) });
        assert!(t.may_clamp());
    }

    #[test]
    fn a_stuck_button_cannot_hold_a_drag_open_forever() {
        let mut t = PosTracker::new((10, 10));
        let g = drag(&mut t, &[(100, 100)]);
        for _ in 0..MAX_HOLDS {
            assert_eq!(t.due(g, true), Due::Held);
        }
        assert_eq!(t.due(g, true), Due::Settled { save: Some((100, 100)) });
    }
}
