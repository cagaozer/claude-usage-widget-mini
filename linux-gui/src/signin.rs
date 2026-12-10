// SPDX-License-Identifier: GPL-3.0-or-later
//! Desktop sign-in: claude.ai's real login page in a WebKitGTK window.
//!
//! - The web view uses an ephemeral context: cookies and cache live in memory only and
//!   vanish with the window (nothing to clean up on disk). It keeps WebKit's default
//!   user agent.
//! - Sign-in pop-ups (Google, Apple, SSO) open in one related pop-up window, so
//!   `window.opener` works. At most one exists at a time.
//! - Once a second the cookie jar for `https://claude.ai` is read; when a `sessionKey`
//!   appears both windows are torn down and the session is handed back. Cookie values
//!   are never logged.

use std::cell::RefCell;
use std::time::Duration;

use gtk::glib::{self, ControlFlow};
use gtk::prelude::*;
use soup::Cookie;
use usage_core::session::{session_from_cookies, Session, SIGN_IN_HINT};
use webkit2gtk::{CookieManagerExt, WebContext, WebContextExt, WebView, WebViewExt};

const LOGIN_URL: &str = "https://claude.ai/login";
const WIDTH: i32 = 480;
const HEIGHT: i32 = 720;

type OnDone = Box<dyn FnOnce(Option<Session>)>;

/// Everything the open sign-in needs; lives in a thread-local while the window is up,
/// because GTK and WebKit callbacks (signals, the poll timer) have to reach it.
struct State {
    window: gtk::Window,
    web: WebView,
    popup: Option<(gtk::Window, WebView)>,
    timer: Option<glib::SourceId>,
    /// A cookie read is in flight; the next tick skips instead of piling up another.
    polling: bool,
    on_done: Option<OnDone>,
    /// Set by the first `finish`; later ones (window close during teardown) are ignored.
    finished: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}

/// Debug builds only: load this page instead of claude.ai (so tests never touch the network).
#[cfg(debug_assertions)]
static URL_OVERRIDE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(debug_assertions)]
pub fn set_url_override(url: String) {
    let _ = URL_OVERRIDE.set(url);
}

fn login_url() -> &'static str {
    #[cfg(debug_assertions)]
    if let Some(u) = URL_OVERRIDE.get() {
        return u;
    }
    LOGIN_URL
}

/// True while the sign-in window is open.
pub fn is_open() -> bool {
    STATE.with(|cell| cell.try_borrow().map(|s| s.is_some()).unwrap_or(true))
}

/// Bring an open sign-in window to the front.
pub fn present() {
    if let Some(w) = with_state(|s| s.window.clone()) {
        w.present();
    }
}

/// Close the sign-in windows at once without reporting (used when quitting).
pub fn close_now() {
    drop(teardown());
}

/// Open the sign-in window. Returns at once; `on_done` runs later on the main loop with
/// the session, or None if the user closed the window. If one is already open it is just
/// brought to the front and `on_done` is dropped.
pub fn open(on_done: OnDone) {
    if is_open() {
        present();
        return;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Sign in to Claude");
    window.set_default_size(WIDTH, HEIGHT);
    window.set_position(gtk::WindowPosition::Center);

    let hint = gtk::Label::new(None);
    hint.set_markup(&format!("<small>{}</small>", glib::markup_escape_text(SIGN_IN_HINT)));
    hint.set_line_wrap(true);
    hint.set_margin(6);

    // Ephemeral: cookies and cache stay in memory.
    let ctx = WebContext::new_ephemeral();
    let web = WebView::with_context(&ctx);
    web.set_vexpand(true);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.pack_start(&hint, false, false, 0);
    column.pack_start(&web, true, true, 0);
    window.add(&column);

    web.connect_create(|web, _action| Some(create_popup(web).upcast()));
    window.connect_delete_event(|_, _| {
        // Closing the window cancels. During teardown the state is already gone: let it close.
        match with_state(|_| ()) {
            Some(()) => {
                finish(None);
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        }
    });

    web.load_uri(login_url());
    let timer = glib::timeout_add_local(Duration::from_secs(1), poll_cookies);
    STATE.with(|cell| {
        *cell.borrow_mut() = Some(State { window: window.clone(), web, popup: None, timer: Some(timer), polling: false, on_done: Some(on_done), finished: false })
    });
    window.show_all();
    window.present();
}

/// The page called `window.open` (Continue with Google, Apple, SSO): host it in one
/// related view in its own window, so it shares the session and can talk to its opener.
fn create_popup(opener: &WebView) -> WebView {
    close_popup();
    let web = WebView::with_related_view(opener);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Sign in");
    window.set_default_size(WIDTH, 640);
    window.set_position(gtk::WindowPosition::Center);
    window.add(&web);
    // Shown once the page has decided its size and content.
    let w = window.clone();
    web.connect_ready_to_show(move |_| w.show_all());
    // The pop-up calls `window.close()` after handing back the result.
    web.connect_close(|_| close_popup());
    // The user closing the pop-up only forgets it; signing in goes on.
    window.connect_destroy(|w| {
        with_state(|s| {
            if s.popup.as_ref().is_some_and(|(p, _)| p == w) {
                s.popup = None;
            }
        });
    });
    with_state(|s| s.popup = Some((window, web.clone())));
    web
}

fn close_popup() {
    if let Some((window, _web)) = with_state(|s| s.popup.take()).flatten() {
        window.close();
    }
}

/// Read the cookie jar once a second, skipping a tick if the last read is still running.
fn poll_cookies() -> ControlFlow {
    let Some(Some(cm)) = with_state(|s| {
        if s.polling || s.finished {
            None
        } else {
            s.polling = true;
            s.web.context().and_then(|c| c.cookie_manager())
        }
    }) else {
        return if is_open() { ControlFlow::Continue } else { ControlFlow::Break };
    };
    cm.cookies("https://claude.ai", None::<&gtk::gio::Cancellable>, |res| {
        with_state(|s| s.polling = false);
        if let Some(session) = res.ok().and_then(|c| session_from_soup(&c)) {
            finish(Some(session));
        }
    });
    ControlFlow::Continue
}

/// Sign-in is over (`result` None = cancelled). Tear down and report from the main loop,
/// not from inside the WebKit/GTK callback that got us here.
fn finish(result: Option<Session>) {
    let first = with_state(|s| !std::mem::replace(&mut s.finished, true));
    if first == Some(true) {
        glib::idle_add_local_once(move || {
            if let Some(on_done) = teardown() {
                on_done(result);
            }
        });
    }
}

/// Close both windows and release everything. Returns the callback if sign-in was open.
fn teardown() -> Option<OnDone> {
    let mut state = STATE.with(|cell| cell.borrow_mut().take())?;
    if let Some(t) = state.timer.take() {
        t.remove();
    }
    if let Some((window, web)) = &state.popup {
        web.stop_loading();
        window.close();
    }
    state.web.stop_loading();
    state.window.close();
    state.on_done.take()
}

/// Pick the claude.ai session out of WebKit's cookies.
pub fn session_from_soup(cookies: &[Cookie]) -> Option<Session> {
    let triples: Vec<(String, String, String)> = cookies
        .iter()
        .map(|c| {
            // The bindings' getters want `&mut`; work on a copy.
            let mut c = c.clone();
            (
                c.name().map(|s| s.to_string()).unwrap_or_default(),
                c.domain().map(|s| s.to_string()).unwrap_or_default(),
                c.value().map(|s| s.to_string()).unwrap_or_default(),
            )
        })
        .collect();
    session_from_cookies(triples.iter().map(|(n, d, v)| (n.as_str(), d.as_str(), v.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_to_session() {
        let key = Cookie::new("sessionKey", "sk-test", ".claude.ai", "/", -1);
        let org = Cookie::new("lastActiveOrg", "org-1", ".claude.ai", "/", -1);
        let s = session_from_soup(&[key, org]).expect("a claude.ai sessionKey is a session");
        assert_eq!(s.session_key, "sk-test");
        assert_eq!(s.last_active_org.as_deref(), Some("org-1"));

        let other = Cookie::new("sessionKey", "sk-test", "accounts.google.com", "/", -1);
        assert!(session_from_soup(&[other]).is_none(), "another site's cookie is not ours");
    }
}
