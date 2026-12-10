// SPDX-License-Identifier: GPL-3.0-or-later
//! The console face: one thread, one loop. Terminal events, fetcher events (through an
//! `mpsc` channel fed by the core sink) and signals all turn into controller calls and a
//! redraw. The terminal is handed back by `TerminalGuard` however the loop ends.

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use crossterm::event::{
    self, Event as Term, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{backend::CrosstermBackend, layout::Rect, Terminal};
use usage_core::controller::{Controller, Sink};
use usage_core::fetcher::Event;
use usage_core::menu::{build_menu, Action};
use usage_core::session::{Session, SessionStore};
use usage_core::settings::Settings;
use usage_core::layout::palette;
use usage_core::view::{attention, AppState};

use super::about::AboutBox;
use super::menu::ConsoleMenu;
use super::place::{fills, from_stored, nudge, place, to_stored, Spot};
use super::signin;
use super::render::{box_height, close_cell, draw, Glyphs, BOX_W};
use super::theme::system_dark;
use super::term::{install_panic_hook, spawn_watchdog, TerminalGuard};

/// How long to wait for input before checking signals, fetcher events and the clock.
const TICK: Duration = Duration::from_millis(250);

/// Command-line choices that reach the loop. `demo`, `quit_after` and `panic_after` only
/// ever get set in debug builds.
#[derive(Debug, Clone, Copy, Default)]
pub struct RunOpts {
    pub demo: bool,
    /// Open the paste sign-in screen right away (`--sign-in`).
    pub sign_in: bool,
    pub quit_after: Option<f64>,
    pub panic_after: Option<f64>,
}

/// An in-progress move of the box by its top border.
struct Drag {
    /// Columns between the box's left edge and where it was grabbed.
    grab: u16,
    moved: bool,
}

struct App {
    ctl: Controller,
    /// The loop's own handle on the session store (see `run`).
    store: Box<dyn SessionStore>,
    glyphs: Glyphs,
    menu: Option<ConsoleMenu>,
    /// The About overlay, while it is open.
    about: Option<AboutBox>,
    drag: Option<Drag>,
    /// Where the box and the menu were last drawn, for mouse hits.
    box_rect: Rect,
    menu_rect: Rect,
    term: (u16, u16),
    /// Whether `COLORFGBG` says the terminal is dark (for "Match system").
    system_dark: bool,
    quit: bool,
    /// Set by the `s` key or the menu; the loop opens the screen (it owns the terminal).
    want_sign_in: bool,
}

/// Run the console face. `make_store` hands out a handle to the session store; the
/// controller gets one and the loop keeps another (it saves a fresh sign-in itself, to
/// find out whether that worked, and looks for a session the desktop may have saved).
pub fn run(make_store: &dyn Fn() -> Box<dyn SessionStore>, opts: RunOpts) -> ExitCode {
    if !io::stdout().is_terminal() {
        eprintln!("claude-usage-widget: the console face needs a terminal (stdout is not one)");
        return ExitCode::FAILURE;
    }
    // No usable config directory (no HOME, read-only config home): defaults, not saved.
    let dir = crate::paths::tui_dir_or_default();

    let (tx, rx) = mpsc::channel::<(u64, Event)>();
    let tx = Mutex::new(tx);
    let sink: Sink = Arc::new(move |gen, ev| {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send((gen, ev));
        }
    });

    // The stored session is read first, before the terminal is taken over and before the
    // signal flags exist: a keyring that wants to ask something and never gets an answer
    // can still be ended with Ctrl+C (the default action), which is safe because the
    // terminal has not been touched yet.
    let (ctl, store) = if opts.demo {
        (start_controller(dir, Box::new(DemoStore), sink, true), Box::new(DemoStore) as Box<dyn SessionStore>)
    } else {
        (start_controller(dir, make_store(), sink, false), make_store())
    };

    // SIGTERM/SIGINT/SIGHUP only set a flag; the loop notices within one tick and leaves
    // through the normal path, so the guard restores the terminal.
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT, signal_hook::consts::SIGHUP] {
        if let Err(e) = signal_hook::flag::register(sig, stop.clone()) {
            eprintln!("claude-usage-widget: cannot watch signal {sig}: {e}");
        }
    }

    install_panic_hook();
    let guard = match TerminalGuard::enter() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("claude-usage-widget: cannot use the terminal: {e}");
            return ExitCode::FAILURE;
        }
    };
    spawn_watchdog();
    let result = event_loop(ctl, store, &rx, &stop, opts);
    drop(guard);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("claude-usage-widget: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Session store for demo mode: remembers nothing, so signing out of the demo can never
/// reach the user's real session.
struct DemoStore;

impl SessionStore for DemoStore {
    fn load(&self) -> Option<Session> {
        None
    }
    fn save(&self, _: &Session) -> io::Result<()> {
        Ok(())
    }
    fn clear(&self) {}
}

/// The controller, started the way the platform apps start: with the stored session if
/// there is one, signed out otherwise. Reads the store before the terminal is taken over
/// (a keyring may want to ask something). Demo mode (debug builds) swaps in `DemoStore`
/// and never touches `store`.
fn start_controller(dir: std::path::PathBuf, store: Box<dyn SessionStore>, sink: Sink, demo: bool) -> Controller {
    let (store, session): (Box<dyn SessionStore>, _) =
        if demo { (Box::new(DemoStore), None) } else { let s = store.load(); (store, s) };
    let mut ctl = Controller::new(dir.clone(), Settings::load(&dir), store, sink);
    match session {
        Some(s) => {
            ctl.start_with_session(s);
        }
        #[cfg(debug_assertions)]
        None if demo => {
            ctl.set_state(AppState::Loading);
            ctl.start(Box::new(usage_core::demo::DemoSource::default()), None);
        }
        None => {
            ctl.set_state(AppState::SignedOut);
        }
    }
    ctl
}

fn after(secs: Option<f64>, start: Instant) -> Option<Instant> {
    secs.filter(|s| s.is_finite() && *s >= 0.0).map(|s| start + Duration::from_secs_f64(s))
}

fn event_loop(
    ctl: Controller,
    store: Box<dyn SessionStore>,
    rx: &mpsc::Receiver<(u64, Event)>,
    stop: &AtomicBool,
    opts: RunOpts,
) -> io::Result<()> {
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = App {
        ctl,
        store,
        glyphs: Glyphs::detect(),
        menu: None,
        about: None,
        drag: None,
        box_rect: Rect::default(),
        menu_rect: Rect::default(),
        term: (0, 0),
        system_dark: system_dark(),
        quit: false,
        want_sign_in: opts.sign_in,
    };
    let started = Instant::now();
    let quit_at = after(opts.quit_after, started);
    #[cfg(debug_assertions)]
    let panic_at = after(opts.panic_after, started);
    let mut minute = Utc::now().timestamp() / 60;
    let mut dirty = true;

    while !app.quit {
        if stop.load(Ordering::Relaxed) || quit_at.is_some_and(|t| Instant::now() >= t) {
            app.request_quit();
            break;
        }
        #[cfg(debug_assertions)]
        if panic_at.is_some_and(|t| Instant::now() >= t) {
            panic!("--panic-after: deliberate panic to test terminal restore");
        }
        if std::mem::take(&mut app.want_sign_in) {
            // The screen saves a checked key itself (and says so if it can't); the session
            // is used for this run either way.
            if let Some(session) = signin::run_screen(&mut terminal, stop, &*app.store) {
                app.ctl.start_with_session(session);
            }
            terminal.clear()?; // the box is drawn over a clean screen again
            dirty = true;
            continue;
        }
        if dirty {
            terminal.draw(|f| app.draw(f))?;
            dirty = false;
        }
        if event::poll(TICK)? {
            // Take everything that is waiting, then draw once.
            loop {
                dirty |= app.on_terminal(event::read()?);
                if app.quit || app.want_sign_in || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        while let Ok((gen, ev)) = rx.try_recv() {
            // `Effect`s are for repainting and opacity; the console redraws anyway and has
            // no window opacity, so they carry nothing more.
            let _ = app.ctl.handle_posted(gen, ev);
            dirty = true;
        }
        if let Some(about) = app.about.as_mut() {
            dirty |= about.poll();
        }
        let now_minute = Utc::now().timestamp() / 60;
        if now_minute != minute {
            minute = now_minute;
            dirty = true; // countdowns change on the minute
        }
    }
    Ok(())
}

impl App {
    fn request_quit(&mut self) {
        self.ctl.prepare_quit();
        self.quit = true;
    }

    fn box_size(&self, now: chrono::DateTime<Utc>) -> (u16, u16) {
        (BOX_W.min(self.term.0), box_height(&self.ctl.view(now)))
    }

    fn draw(&mut self, f: &mut ratatui::Frame) {
        let now = Utc::now();
        let view = self.ctl.view(now);
        self.term = (f.area().width, f.area().height);
        let size = (BOX_W.min(self.term.0), box_height(&view));
        let rect = place(self.term, size, self.saved_spot(size));
        self.box_rect = rect;
        // The theme is read at each draw: a change in the menu shows at once, and a
        // terminal's COLORFGBG is only a hint taken from the environment at start.
        let g = Glyphs { pal: palette(self.ctl.settings.theme, self.system_dark), ..self.glyphs };
        draw(f, rect, &view, g, attention(&self.ctl.state));
        self.menu_rect = Rect::default();
        if let Some(menu) = &self.menu {
            self.menu_rect = menu.rect(f.area(), rect, g);
            menu.draw(f, self.menu_rect, g);
        }
        if let Some(about) = &self.about {
            about.draw(f, g);
        }
    }

    /// The remembered spot for the current terminal and box size.
    fn saved_spot(&self, size: (u16, u16)) -> Option<Spot> {
        self.ctl.settings.pos.map(|p| from_stored(p, self.term, size))
    }

    /// Remember `s` as nearest corner + offset (see `place::to_stored`).
    fn set_spot(&mut self, s: Spot, size: (u16, u16)) {
        self.ctl.settings.pos = Some(to_stored(s, self.term, size));
    }

    /// The box has a spot of its own (the pane is bigger than the box, not filled by it).
    fn movable(&self) -> bool {
        !fills(self.term, self.box_size(Utc::now()))
    }

    /// Handle one terminal event; true if what is shown may have changed.
    fn on_terminal(&mut self, ev: Term) -> bool {
        match ev {
            Term::Key(k) if k.kind != KeyEventKind::Release => {
                self.on_key(k);
                true
            }
            Term::Mouse(m) => self.on_mouse(m),
            Term::Resize(..) => true, // the redraw re-places the box
            _ => false,
        }
    }

    fn on_key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            return self.request_quit(); // raw mode turns Ctrl+C into a key, not SIGINT
        }
        if self.about.is_some() {
            return self.on_about_key(k.code);
        }
        if self.menu.is_some() {
            return self.on_menu_key(k.code);
        }
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.request_quit(),
            KeyCode::Char('r') => {
                self.ctl.apply(Action::Refresh);
            }
            KeyCode::Char('s') => self.begin_sign_in(),
            KeyCode::Char('m') => self.open_menu(),
            KeyCode::Char('a') => self.open_about(),
            KeyCode::Left | KeyCode::Char('h') => self.move_box((-1, 0)),
            KeyCode::Right | KeyCode::Char('l') => self.move_box((1, 0)),
            KeyCode::Up | KeyCode::Char('k') => self.move_box((0, -1)),
            KeyCode::Down | KeyCode::Char('j') => self.move_box((0, 1)),
            _ => {}
        }
    }

    fn on_menu_key(&mut self, code: KeyCode) {
        let Some(menu) = self.menu.as_mut() else { return };
        match code {
            KeyCode::Esc | KeyCode::Char('m') => self.menu = None,
            KeyCode::Up | KeyCode::Char('k') => menu.up(),
            KeyCode::Down | KeyCode::Char('j') => menu.down(),
            KeyCode::Enter => self.choose(),
            _ => {}
        }
    }

    fn open_about(&mut self) {
        self.drag = None; // a half-done move must not carry on under the overlay
        self.about = Some(AboutBox::new());
    }

    /// Esc closes (dropping a check still running); `u` checks for updates.
    fn on_about_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.about = None,
            KeyCode::Char('u') => {
                if let Some(about) = self.about.as_mut() {
                    about.start_check(usage_core::update::check);
                }
            }
            _ => {}
        }
    }

    fn open_menu(&mut self) {
        let (entries, snap) = build_menu(&self.ctl);
        self.menu = Some(ConsoleMenu::from_core(entries, snap));
    }

    /// Apply the highlighted menu line and close the menu.
    fn choose(&mut self) {
        let Some(menu) = self.menu.take() else { return };
        match menu.chosen() {
            Action::Quit => self.request_quit(),
            Action::SignIn => self.begin_sign_in(),
            Action::About => self.open_about(),
            action => {
                self.ctl.apply(action);
            }
        }
    }

    /// `s` or the menu's sign-in line. When signed out, first look in the store: the
    /// desktop widget may have signed in since this one started. Otherwise ask for a key.
    fn begin_sign_in(&mut self) {
        match self.session_to_pick_up() {
            Some(session) => {
                self.ctl.start_with_session(session);
            }
            None => self.want_sign_in = true,
        }
    }

    /// A stored session this run is not using yet. Only when signed out: signed in, `s`
    /// means "use a different key", and the stored one is the one already in use.
    fn session_to_pick_up(&self) -> Option<Session> {
        if self.ctl.session.is_some() {
            return None;
        }
        self.store.load()
    }

    fn move_box(&mut self, (dx, dy): (i16, i16)) {
        if !self.movable() {
            return;
        }
        let size = self.box_size(Utc::now());
        let r = self.box_rect;
        let spot = nudge(Spot { x: r.x, y: r.y }, dx, dy, self.term, size);
        if (spot.x, spot.y) != (r.x, r.y) {
            self.set_spot(spot, size);
            // Keys can arrive several to a redraw; the next one starts from here.
            self.box_rect = Rect::new(spot.x, spot.y, r.width, r.height);
            self.ctl.save_settings();
        }
    }

    /// Handle a mouse event; true only if something visible changed (plain pointer motion
    /// arrives constantly and must not cause redraws).
    fn on_mouse(&mut self, m: MouseEvent) -> bool {
        let (x, y) = (m.column, m.row);
        if self.about.is_some() {
            return false; // the overlay is keyboard-only
        }
        if let Some(menu) = self.menu.as_mut() {
            if let MouseEventKind::Down(MouseButton::Left | MouseButton::Right) = m.kind {
                match menu.line_at(self.menu_rect, x, y) {
                    Some(i) if menu.select(i) => self.choose(),
                    Some(_) => return false, // a header or a disabled line
                    None => self.menu = None,
                }
                return true;
            }
            return false;
        }
        let r = self.box_rect;
        let on_top_border = y == r.y && x >= r.x && x < r.right();
        match m.kind {
            MouseEventKind::Down(MouseButton::Right) if inside(r, x, y) => {
                self.open_menu();
                true
            }
            MouseEventKind::Down(MouseButton::Left) if on_top_border && (x, y) != close_cell(r) && self.movable() => {
                self.drag = Some(Drag { grab: x - r.x, moved: false });
                false
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let Some(grab) = self.drag.as_ref().map(|d| d.grab) else { return false };
                let size = self.box_size(Utc::now());
                let spot = nudge(Spot { x: x.saturating_sub(grab), y }, 0, 0, self.term, size);
                if (spot.x, spot.y) == (r.x, r.y) {
                    return false;
                }
                if let Some(d) = self.drag.as_mut() {
                    d.moved = true;
                }
                self.set_spot(spot, size);
                self.box_rect = Rect::new(spot.x, spot.y, r.width, r.height);
                true
            }
            MouseEventKind::Up(MouseButton::Left) => match self.drag.take() {
                Some(d) if d.moved => {
                    self.ctl.save_settings();
                    false
                }
                _ if (x, y) == close_cell(r) => {
                    self.request_quit();
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }
}

fn inside(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use usage_core::session::Session;

    struct NoStore;
    impl SessionStore for NoStore {
        fn load(&self) -> Option<Session> {
            None
        }
        fn save(&self, _: &Session) -> io::Result<()> {
            Ok(())
        }
        fn clear(&self) {}
    }

    fn app(dir: &std::path::Path) -> App {
        let ctl = Controller::new(dir.to_path_buf(), Settings::default(), Box::new(NoStore), Arc::new(|_, _| {}));
        let mut a = App {
            ctl,
            store: Box::new(NoStore),
            glyphs: Glyphs { unicode: true, colors: crate::tui::color::ColorMode::True, pal: &usage_core::layout::DARK },
            menu: None,
            about: None,
            drag: None,
            box_rect: Rect::default(),
            menu_rect: Rect::default(),
            term: (100, 30),
            system_dark: true,
            quit: false,
            want_sign_in: false,
        };
        // Draw once so the box has a place, as the loop does before reading input.
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        t.draw(|f| a.draw(f)).unwrap();
        a
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> Term {
        Term::Mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE })
    }

    fn key(c: KeyCode) -> Term {
        Term::Key(KeyEvent::new(c, KeyModifiers::NONE))
    }

    #[test]
    fn dragging_the_top_border_moves_and_saves_the_box() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        let r = a.box_rect;
        assert_eq!((r.x, r.y), (56, 0));
        a.on_terminal(mouse(MouseEventKind::Down(MouseButton::Left), r.x + 5, 0));
        a.on_terminal(mouse(MouseEventKind::Drag(MouseButton::Left), 25, 7));
        a.on_terminal(mouse(MouseEventKind::Up(MouseButton::Left), 25, 7));
        assert_eq!(a.ctl.settings.pos, Some((20, 7)));
        assert!(!a.quit);
        assert_eq!(Settings::load(dir.path()).pos, Some((20, 7)));
    }

    #[test]
    fn release_on_the_close_mark_quits() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        let (cx, cy) = close_cell(a.box_rect);
        a.on_terminal(mouse(MouseEventKind::Down(MouseButton::Left), cx, cy));
        a.on_terminal(mouse(MouseEventKind::Up(MouseButton::Left), cx, cy));
        assert!(a.quit);
    }

    #[test]
    fn right_click_opens_the_menu_and_escape_closes_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(mouse(MouseEventKind::Down(MouseButton::Right), 60, 1));
        assert!(a.menu.is_some());
        a.on_terminal(key(KeyCode::Esc));
        assert!(a.menu.is_none() && !a.quit);
    }

    #[test]
    fn several_arrow_keys_between_redraws_all_count() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        for c in [KeyCode::Left, KeyCode::Left, KeyCode::Char('h'), KeyCode::Down, KeyCode::Char('j')] {
            a.on_terminal(key(c));
        }
        assert_eq!(a.ctl.settings.pos, Some((-4, 2)));
    }

    #[test]
    fn menu_enter_applies_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(key(KeyCode::Char('m')));
        // Signed out: first live line is "30 s", then "60 s", "2 min".
        a.on_terminal(key(KeyCode::Down));
        a.on_terminal(key(KeyCode::Down));
        a.on_terminal(key(KeyCode::Enter));
        assert!(a.menu.is_none());
        assert_eq!(a.ctl.settings.interval_secs, 120);
    }

    #[test]
    fn s_key_and_the_menu_entry_open_the_sign_in_screen() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(key(KeyCode::Char('s')));
        assert!(std::mem::take(&mut a.want_sign_in) && !a.quit);
        a.on_terminal(key(KeyCode::Char('m')));
        for _ in 0..30 {
            if matches!(a.menu.as_ref().unwrap().chosen(), Action::SignIn) {
                break;
            }
            a.on_terminal(key(KeyCode::Down));
        }
        a.on_terminal(key(KeyCode::Enter));
        assert!(a.menu.is_none() && a.want_sign_in);
    }

    #[test]
    fn ctrl_c_and_q_quit() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(Term::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)));
        assert!(a.quit);
        let mut b = app(dir.path());
        b.on_terminal(key(KeyCode::Char('q')));
        assert!(b.quit);
    }

    #[test]
    fn a_pane_the_size_of_the_box_cannot_move_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.term = (46, 5);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(46, 5)).unwrap();
        t.draw(|f| a.draw(f)).unwrap();
        a.on_terminal(key(KeyCode::Left));
        a.on_terminal(key(KeyCode::Down));
        assert_eq!(a.ctl.settings.pos, None);
        assert!(!dir.path().join("settings.json").exists());
    }

    #[test]
    fn plain_pointer_motion_does_not_ask_for_a_redraw() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        assert!(!a.on_terminal(mouse(MouseEventKind::Moved, 5, 5)));
        assert!(a.on_terminal(key(KeyCode::Down)));
    }

    #[test]
    fn spot_saved_in_a_small_pane_hugs_the_same_edge_in_a_big_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.term = (80, 24);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        t.draw(|f| a.draw(f)).unwrap();
        a.on_terminal(key(KeyCode::Left)); // top-right default at 36 -> 35, one column off the edge
        t.draw(|f| a.draw(f)).unwrap();
        assert_eq!(a.box_rect.x, 35);
        let mut b = app(dir.path()); // fresh app, reads the saved file? settings are loaded by start_controller
        b.ctl.settings = Settings::load(dir.path());
        b.term = (120, 40);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
        t.draw(|f| b.draw(f)).unwrap();
        assert_eq!(b.box_rect.x, 75);
        // And a pane smaller than the box still draws.
        b.term = (20, 3);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(20, 3)).unwrap();
        t.draw(|f| b.draw(f)).unwrap();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn demo_never_touches_the_real_session_store() {
        use std::sync::atomic::AtomicUsize;
        #[derive(Clone, Default)]
        struct Counting(Arc<AtomicUsize>);
        impl SessionStore for Counting {
            fn load(&self) -> Option<Session> {
                self.0.fetch_add(1, Ordering::SeqCst);
                None
            }
            fn save(&self, _: &Session) -> io::Result<()> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            fn clear(&self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let real = Counting::default();
        let mut ctl = start_controller(dir.path().to_path_buf(), Box::new(real.clone()), Arc::new(|_, _| {}), true);
        assert!(ctl.is_fetching());
        ctl.apply(Action::SignOut);
        ctl.prepare_quit();
        assert_eq!(real.0.load(Ordering::SeqCst), 0, "demo reached the real store");

        // Control: a normal start does read it.
        let ctl = start_controller(dir.path().to_path_buf(), Box::new(real.clone()), Arc::new(|_, _| {}), false);
        assert_eq!(real.0.load(Ordering::SeqCst), 1);
        drop(ctl);
    }

    #[test]
    fn a_wide_but_short_pane_still_moves_the_box_sideways() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.term = (100, 3);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(100, 3)).unwrap();
        t.draw(|f| a.draw(f)).unwrap();
        let x = a.box_rect.x;
        a.on_terminal(key(KeyCode::Left));
        assert_eq!(a.box_rect.x, x - 1);
        assert!(a.ctl.settings.pos.is_some());
    }

    #[test]
    fn s_picks_up_a_stored_session_before_asking_for_a_key() {
        struct Stored(Session);
        impl SessionStore for Stored {
            fn load(&self) -> Option<Session> {
                Some(self.0.clone())
            }
            fn save(&self, _: &Session) -> io::Result<()> {
                Ok(())
            }
            fn clear(&self) {}
        }
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        assert!(a.session_to_pick_up().is_none(), "an empty store has nothing to pick up");
        a.store = Box::new(Stored(Session { session_key: "k".into(), last_active_org: None }));
        assert_eq!(a.session_to_pick_up().map(|s| s.session_key), Some("k".to_string()));
        // Already signed in: the stored session is the one in use; `s` asks for a new key.
        a.ctl.session = Some(Session { session_key: "k".into(), last_active_org: None });
        assert!(a.session_to_pick_up().is_none());
        a.on_terminal(key(KeyCode::Char('s')));
        assert!(a.want_sign_in);
    }

    fn render_app(a: &mut App, w: u16, h: u16) -> ratatui::buffer::Buffer {
        a.term = (w, h);
        let mut t = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| a.draw(f)).unwrap();
        t.backend().buffer().clone()
    }

    fn all_text(b: &ratatui::buffer::Buffer) -> String {
        (0..b.area.height).map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_opens_about_and_esc_closes_it_before_quitting() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        assert!(a.on_terminal(key(KeyCode::Char('a'))));
        assert!(a.about.is_some());
        assert!(all_text(&render_app(&mut a, 100, 30)).contains("About"));
        // Other keys do nothing while it is open (not even q), Esc closes it.
        a.on_terminal(key(KeyCode::Char('q')));
        a.on_terminal(key(KeyCode::Char('s')));
        assert!(a.about.is_some() && !a.quit && !a.want_sign_in);
        a.on_terminal(key(KeyCode::Esc));
        assert!(a.about.is_none() && !a.quit);
        assert!(!all_text(&render_app(&mut a, 100, 30)).contains("About"));
        a.on_terminal(key(KeyCode::Esc));
        assert!(a.quit);
    }

    #[test]
    fn the_menu_has_about_and_theme_and_choosing_them_works() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(key(KeyCode::Char('m')));
        let labels: Vec<_> = a.menu.as_ref().unwrap().entries.iter().map(|e| e.label.clone()).collect();
        for want in ["Theme", "Match system", "Dark", "Light", "About…"] {
            assert!(labels.iter().any(|l| l == want), "{want} in {labels:?}");
        }
        a.on_terminal(key(KeyCode::Esc));
        let pick = |a: &mut App, label: &str| {
            a.on_terminal(key(KeyCode::Char('m')));
            for _ in 0..40 {
                let m = a.menu.as_ref().unwrap();
                if m.entries[m.selected].label == label {
                    break;
                }
                a.on_terminal(key(KeyCode::Down));
            }
            a.on_terminal(key(KeyCode::Enter));
        };
        pick(&mut a, "Light");
        assert_eq!(a.ctl.settings.theme, usage_core::settings::Theme::Light);
        assert_eq!(Settings::load(dir.path()).theme, usage_core::settings::Theme::Light);
        // The next draw is light: the box background is the light palette's.
        let b = render_app(&mut a, 100, 30);
        let r = a.box_rect;
        assert_eq!(b[(r.x + 1, r.y + 1)].bg, a.glyphs.color(usage_core::layout::LIGHT.bg));
        pick(&mut a, "Dark");
        let b = render_app(&mut a, 100, 30);
        assert_eq!(b[(r.x + 1, r.y + 1)].bg, a.glyphs.color(usage_core::layout::DARK.bg));
        pick(&mut a, "About…");
        assert!(a.about.is_some() && a.menu.is_none());
    }

    #[test]
    fn match_system_follows_colorfgbg() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.system_dark = false;
        let b = render_app(&mut a, 100, 30);
        let r = a.box_rect;
        assert_eq!(b[(r.x + 1, r.y + 1)].bg, a.glyphs.color(usage_core::layout::LIGHT.bg));
        a.ctl.settings.theme = usage_core::settings::Theme::Dark; // explicit beats the hint
        let b = render_app(&mut a, 100, 30);
        assert_eq!(b[(r.x + 1, r.y + 1)].bg, a.glyphs.color(usage_core::layout::DARK.bg));
    }

    #[test]
    fn signed_out_box_has_the_accent_border_and_signed_in_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.ctl.set_state(AppState::SignedOut);
        let b = render_app(&mut a, 100, 30);
        let r = a.box_rect;
        assert_eq!(b[(r.x, r.y + 1)].fg, a.glyphs.color(usage_core::layout::ACCENT));
        a.ctl.set_state(AppState::Loading);
        let b = render_app(&mut a, 100, 30);
        assert_ne!(b[(r.x, r.y + 1)].fg, a.glyphs.color(usage_core::layout::ACCENT));
    }

    #[test]
    fn opening_about_cancels_a_drag_in_progress() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        let r = a.box_rect;
        a.on_terminal(mouse(MouseEventKind::Down(MouseButton::Left), r.x + 5, 0));
        assert!(a.drag.is_some());
        a.on_terminal(key(KeyCode::Char('a')));
        assert!(a.drag.is_none() && a.about.is_some());
        // The late drag and release do nothing: the box does not move or save.
        a.on_terminal(mouse(MouseEventKind::Drag(MouseButton::Left), 25, 7));
        a.on_terminal(mouse(MouseEventKind::Up(MouseButton::Left), 25, 7));
        assert_eq!(a.ctl.settings.pos, None);
    }

    #[test]
    fn about_survives_every_small_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(dir.path());
        a.on_terminal(key(KeyCode::Char('a')));
        for (w, h) in [(0, 0), (1, 1), (5, 3), (10, 4), (20, 3), (30, 8), (44, 5), (46, 12), (100, 3)] {
            render_app(&mut a, w, h);
        }
    }
}
