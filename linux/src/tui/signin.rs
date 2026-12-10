// SPDX-License-Identifier: GPL-3.0-or-later
//! Console sign-in: the user pastes the `sessionKey` cookie from a browser where they are
//! signed in. The key is never echoed (bullets only) and never logged; it is checked by
//! listing the organizations once before it is accepted.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use crossterm::execute;
use ratatui::backend::Backend;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use usage_core::session::{Session, SessionStore};
use usage_core::source::{FetchError, HttpSource, UsageSource};

use super::render::Glyphs;

const WRONG_KEY: &str = "That key wasn't accepted — copy it again";
const NO_CONNECTION: &str = "Couldn't reach claude.ai — check your connection";
const CHECKING: &str = "Checking…";
/// Shown (and waited on) when a checked key could not be stored.
const NOT_SAVED: &str = "Signed in for this session only — the key couldn't be saved (is the keyring locked?).";

/// How long to wait for input before looking at signals and the running check.
const TICK: Duration = Duration::from_millis(100);

/// The bare cookie value from whatever was pasted: the value alone, `sessionKey=value`,
/// a quoted value, or a whole `Cookie:` header line. `None` if nothing usable is there
/// (empty, or containing whitespace or control characters, which no key does).
pub fn normalize(input: &str) -> Option<String> {
    let mut s = input.trim();
    let mut header = false;
    if s.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("cookie:")) {
        s = s[7..].trim();
        header = true;
    }
    // Cookies: the first one named exactly `sessionKey` (not `xsessionKey`).
    let named = s.split(';').find_map(|piece| {
        let (name, value) = piece.split_once('=')?;
        (name.trim() == "sessionKey").then_some(value)
    });
    let value = match named {
        Some(v) => v,
        // A bare key, perhaps with a stray `;` after it.
        None if !s.contains('=') => s.split(';').next().unwrap_or(""),
        // A bare key may end in base64 `=` padding; only a cookie list without
        // `sessionKey` is rejected.
        None if !header && !s.contains(';') => s,
        None => return None,
    };
    let v = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if v.is_empty() || v.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some(v.to_string())
}

/// Ask claude.ai (through `src`) whether the key works, with the message to show if not.
pub fn check(_key: &str, src: &mut dyn UsageSource) -> Result<(), String> {
    match src.list_orgs() {
        Ok(_) => Ok(()),
        Err(FetchError::Auth) => Err(WRONG_KEY.into()),
        Err(FetchError::Network(_) | FetchError::Blocked(_)) => Err(NO_CONNECTION.into()),
        // The answer was not what we know; the key may be fine, but nothing was confirmed.
        Err(FetchError::Format(_)) => Err(NO_CONNECTION.into()),
    }
}

/// What a key press or paste asks of the loop.
#[derive(PartialEq)]
enum Step {
    Stay,
    Cancel,
    /// Quit the whole program (Ctrl+C).
    Quit,
    Submit(String),
    /// Enter on the "not saved" notice: carry on with the key for this run.
    Continue,
}

/// Never prints the key (a failing assert must not either).
impl std::fmt::Debug for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Step::Stay => f.write_str("Stay"),
            Step::Cancel => f.write_str("Cancel"),
            Step::Quit => f.write_str("Quit"),
            Step::Submit(_) => f.write_str("Submit(<redacted>)"),
            Step::Continue => f.write_str("Continue"),
        }
    }
}

/// The screen's state: what was typed (kept out of every output but as bullets) and the
/// line below it.
#[derive(Default)]
struct Screen {
    input: String,
    message: Option<String>,
    checking: bool,
    /// The key was accepted but could not be stored; the notice waits for Enter.
    unsaved: bool,
}

impl Screen {
    fn on_key(&mut self, k: KeyEvent) -> Step {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            return Step::Quit;
        }
        if self.checking {
            return Step::Stay; // Esc during the check simply waits
        }
        if self.unsaved {
            return if k.code == KeyCode::Enter { Step::Continue } else { Step::Stay };
        }
        match k.code {
            KeyCode::Esc => Step::Cancel,
            KeyCode::Enter => match normalize(&self.input) {
                Some(key) => {
                    self.input.clear();
                    self.message = None;
                    self.checking = true;
                    Step::Submit(key)
                }
                None => {
                    self.input.clear();
                    self.message = Some(WRONG_KEY.into());
                    Step::Stay
                }
            },
            KeyCode::Backspace => {
                self.input.pop();
                Step::Stay
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.input.push(c);
                Step::Stay
            }
            _ => Step::Stay,
        }
    }

    fn on_paste(&mut self, text: &str) {
        if !self.checking && !self.unsaved {
            self.input.push_str(text);
        }
    }

    /// The check came back: on failure show why and start over.
    fn checked(&mut self, result: Result<(), String>) -> bool {
        self.checking = false;
        match result {
            Ok(()) => true,
            Err(m) => {
                self.message = Some(m);
                false
            }
        }
    }

    fn draw(&self, f: &mut Frame, glyphs: Glyphs) {
        let bullet = if glyphs.unicode { '•' } else { '*' };
        let width = f.area().width as usize;
        // Bullets only, as many as fit on the line (a key is long; one bullet per character).
        let shown = self.input.chars().count().min(width.saturating_sub(6).max(1));
        let dim = Style::default().add_modifier(Modifier::DIM);
        if self.unsaved {
            let lines = vec![
                Line::styled("Sign in to Claude", Style::default().add_modifier(Modifier::BOLD)),
                Line::raw(glyphs.text(NOT_SAVED)),
                Line::styled("Enter to continue", dim),
            ];
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), f.area());
            return;
        }
        let mut lines = vec![
            Line::styled("Sign in to Claude", Style::default().add_modifier(Modifier::BOLD)),
            Line::raw("1. In a browser where you're signed in, open claude.ai"),
            Line::raw("2. Open Developer tools → Application (Chrome) or Storage (Firefox) → Cookies → https://claude.ai"),
            Line::raw("3. Copy the value of \"sessionKey\" and paste it here, then press Enter."),
            Line::from(vec![Span::raw("Key: "), Span::raw(bullet.to_string().repeat(shown))]),
        ];
        if self.checking {
            lines.push(Line::raw(CHECKING));
        } else if let Some(m) = &self.message {
            lines.push(Line::styled(m.clone(), Style::default().fg(Color::Red)));
        }
        lines.push(Line::styled("Esc to cancel", dim));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), f.area());
    }
}

/// Bracketed paste on while the screen is up, off again however it ends. (`term::restore`
/// also switches it off, for panics and signals.)
struct PasteMode;

impl PasteMode {
    fn on() -> PasteMode {
        let _ = execute!(io::stdout(), EnableBracketedPaste);
        PasteMode
    }
}

impl Drop for PasteMode {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableBracketedPaste);
        let _ = io::stdout().flush();
    }
}

/// Store a checked key. If that fails the key is still good for this run, so the screen
/// shows a notice and waits for Enter (and the caller keeps the session). True if stored.
fn save_checked(store: &dyn SessionStore, session: &Session, screen: &mut Screen) -> bool {
    if store.save(session).is_ok() {
        return true;
    }
    screen.unsaved = true;
    false
}

/// Run the paste screen on the (already prepared) terminal. `Some(session)` once a key was
/// checked, accepted and saved to `store` (or, if saving failed, after the notice was
/// acknowledged: the key then lives for this run only); `None` on Esc, or when `stop` was
/// raised (a signal or Ctrl+C), in which case the caller's loop notices `stop` and leaves.
pub fn run_screen<B: Backend>(term: &mut Terminal<B>, stop: &AtomicBool, store: &dyn SessionStore) -> Option<Session> {
    run_screen_with(term, stop, store, &|s| Box::new(HttpSource::new(s)))
}

fn run_screen_with<B: Backend>(
    term: &mut Terminal<B>,
    stop: &AtomicBool,
    store: &dyn SessionStore,
    make_source: &dyn Fn(Session) -> Box<dyn UsageSource>,
) -> Option<Session> {
    let _paste = PasteMode::on();
    let glyphs = Glyphs::detect();
    let mut screen = Screen::default();
    let mut pending: Option<(mpsc::Receiver<Result<(), String>>, String)> = None;
    let mut held: Option<Session> = None;
    let mut dirty = true;
    let _ = term.clear();
    loop {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if dirty {
            term.draw(|f| screen.draw(f, glyphs)).ok()?;
            dirty = false;
        }
        if let Some((rx, key)) = &pending {
            match rx.try_recv() {
                Ok(result) => {
                    let key = key.clone();
                    pending = None;
                    dirty = true;
                    if screen.checked(result) {
                        let session = Session { session_key: key, last_active_org: None };
                        if save_checked(store, &session, &mut screen) {
                            return Some(session);
                        }
                        held = Some(session);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    pending = None;
                    dirty = true;
                    screen.checked(Err(NO_CONNECTION.into()));
                }
            }
        }
        match event::poll(TICK) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(_) => {
                stop.store(true, Ordering::Relaxed); // the terminal is unusable
                return None;
            }
        }
        let Ok(ev) = event::read() else { return None };
        match ev {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                dirty = true;
                match screen.on_key(k) {
                    Step::Stay => {}
                    Step::Cancel => return None,
                    Step::Continue => return held.take(),
                    Step::Quit => {
                        stop.store(true, Ordering::Relaxed);
                        return None;
                    }
                    Step::Submit(key) => {
                        let session = Session { session_key: key.clone(), last_active_org: None };
                        let mut src = make_source(session);
                        let (tx, rx) = mpsc::channel();
                        // Off the screen's thread so a signal still gets through a slow network.
                        let probe = key.clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(check(&probe, &mut *src));
                        });
                        pending = Some((rx, key));
                    }
                }
            }
            Event::Paste(text) => {
                screen.on_paste(&text);
                dirty = true;
            }
            Event::Resize(..) => dirty = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use usage_core::usage::{Org, UsageState};

    #[test]
    fn normalize_cases() {
        let bare = Some("sk-ant-sid01-abc".to_string());
        assert_eq!(normalize("  sk-ant-sid01-abc\n"), bare);
        assert_eq!(normalize("\"sk-ant-sid01-abc\""), bare);
        assert_eq!(normalize("sessionKey=sk-ant-sid01-abc"), bare);
        assert_eq!(normalize("Cookie: a=1; sessionKey=sk-ant-sid01-abc; b=2"), bare);
        assert_eq!(normalize("sessionKey=\"sk-ant-sid01-abc\";"), bare);
        assert_eq!(normalize("xsessionKey=bad; sessionKey=good"), Some("good".into()));
        assert_eq!(normalize("a_sessionKey=x; sessionKey=y"), Some("y".into()));
        assert_eq!(normalize("Cookie: foo_sessionKey=zzz; sessionKey=real"), Some("real".into()));
        assert_eq!(normalize("cookie:\tsessionKey=v"), Some("v".into()));
        assert_eq!(normalize("sessionKey=v\r\n"), Some("v".into()));
        assert_eq!(normalize("Cookie: a=1; xsessionKey=2"), None);
        assert_eq!(normalize("a=1; b=2"), None);
        // Base64 padding in a bare key is kept, not mistaken for a cookie.
        assert_eq!(normalize("sk-ant-sid01-abc=="), Some("sk-ant-sid01-abc==".into()));
        assert_eq!(normalize("\"sk-ant-sid01-abc=\""), Some("sk-ant-sid01-abc=".into()));
        assert_eq!(normalize("sk-ant-sid01-abc;"), bare);
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("   "), None);
        assert_eq!(normalize("sessionKey="), None);
        // Whitespace or control characters inside would end up in a request header.
        assert_eq!(normalize("sk-ant\r\nX-Evil: 1"), None);
        assert_eq!(normalize("two words"), None);
    }

    struct Fake(Result<Vec<Org>, FetchError>);
    impl UsageSource for Fake {
        fn list_orgs(&mut self) -> Result<Vec<Org>, FetchError> {
            self.0.clone()
        }
        fn fetch_usage(&mut self, _: &str) -> Result<UsageState, FetchError> {
            unreachable!("sign-in only lists organizations")
        }
    }

    #[test]
    fn check_maps_errors() {
        let org = Org { uuid: "o".into(), name: "n".into() };
        assert_eq!(check("k", &mut Fake(Ok(vec![org]))), Ok(()));
        assert_eq!(check("k", &mut Fake(Err(FetchError::Auth))), Err("That key wasn't accepted — copy it again".into()));
        let conn = Err("Couldn't reach claude.ai — check your connection".to_string());
        assert_eq!(check("k", &mut Fake(Err(FetchError::Network("x".into())))), conn);
        assert_eq!(check("k", &mut Fake(Err(FetchError::Blocked(403)))), conn);
    }

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn rendered(s: &Screen, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| s.draw(f, Glyphs { unicode: true, colors: crate::tui::color::ColorMode::True, pal: &usage_core::layout::DARK })).unwrap();
        let b = t.backend().buffer();
        (0..h).map(|y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn screen_text_and_hidden_input() {
        let mut s = Screen::default();
        let out = rendered(&s, 110, 10);
        assert!(out.starts_with("Sign in to Claude\n1. In a browser where you're signed in, open claude.ai\n"));
        assert!(out.contains("2. Open Developer tools → Application (Chrome) or Storage (Firefox) → Cookies → https://claude.ai"));
        assert!(out.contains("3. Copy the value of \"sessionKey\" and paste it here, then press Enter."));
        assert!(out.contains("Key:\nEsc to cancel"));
        s.on_paste("sk-ant-SECRET");
        s.on_key(key(KeyCode::Char('x')));
        s.on_key(key(KeyCode::Backspace));
        s.on_key(key(KeyCode::Char('y')));
        let out = rendered(&s, 110, 10);
        assert!(out.contains("Key: ••••••••••••••\n"), "{out}");
        assert!(!out.contains("SECRET") && !out.contains("sk-ant"));
    }

    #[test]
    fn ascii_terminals_get_asterisks() {
        let mut s = Screen::default();
        s.on_paste("abc");
        let mut t = Terminal::new(TestBackend::new(110, 8)).unwrap();
        t.draw(|f| s.draw(f, Glyphs { unicode: false, colors: crate::tui::color::ColorMode::True, pal: &usage_core::layout::DARK })).unwrap();
        let b = t.backend().buffer();
        let row: String = (0..110).map(|x| b[(x, 4)].symbol()).collect();
        assert!(row.starts_with("Key: ***") && !row.contains('•'), "{row}");
    }

    #[test]
    fn enter_submits_esc_cancels_and_bad_input_asks_again() {
        let mut s = Screen::default();
        s.on_paste("  sessionKey=abc \n");
        assert_eq!(s.on_key(key(KeyCode::Enter)), Step::Submit("abc".into()));
        assert!(s.checking && s.input.is_empty());
        assert!(rendered(&s, 80, 10).contains(CHECKING));
        assert_eq!(s.on_key(key(KeyCode::Esc)), Step::Stay); // waits for the check
        assert!(!s.checked(Err(WRONG_KEY.into())));
        assert!(rendered(&s, 80, 10).contains(WRONG_KEY));
        assert_eq!(s.on_key(key(KeyCode::Enter)), Step::Stay); // nothing typed
        assert_eq!(s.on_key(key(KeyCode::Esc)), Step::Cancel);
        assert_eq!(s.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)), Step::Quit);
        assert!(s.checked(Ok(())));
    }

    struct SaveResult(Result<(), ()>);
    impl SessionStore for SaveResult {
        fn load(&self) -> Option<Session> {
            None
        }
        fn save(&self, _: &Session) -> io::Result<()> {
            self.0.map_err(|()| io::Error::other("locked"))
        }
        fn clear(&self) {}
    }

    fn session() -> Session {
        Session { session_key: "sk-ant-SECRET".into(), last_active_org: None }
    }

    #[test]
    fn a_saved_key_goes_straight_through() {
        let mut s = Screen::default();
        assert!(save_checked(&SaveResult(Ok(())), &session(), &mut s));
        assert!(!s.unsaved);
    }

    #[test]
    fn a_key_that_could_not_be_saved_is_said_so_and_continues_on_enter() {
        let mut s = Screen::default();
        s.on_paste("abc");
        assert!(!save_checked(&SaveResult(Err(())), &session(), &mut s));
        assert!(s.unsaved);
        let out = rendered(&s, 110, 10);
        assert!(out.contains("Signed in for this session only — the key couldn't be saved (is the keyring locked?)."), "{out}");
        assert!(out.contains("Enter to continue") && !out.contains("SECRET"));
        // Typing and Esc do nothing; Enter continues; Ctrl+C still quits.
        assert_eq!(s.on_key(key(KeyCode::Char('x'))), Step::Stay);
        assert_eq!(s.on_key(key(KeyCode::Esc)), Step::Stay);
        s.on_paste("more");
        assert_eq!(s.input, "abc");
        assert_eq!(s.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)), Step::Quit);
        assert_eq!(s.on_key(key(KeyCode::Enter)), Step::Continue);
    }
}
