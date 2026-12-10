// SPDX-License-Identifier: GPL-3.0-or-later
//! The About window: name, version, the project link, and an update check that runs
//! only when the button is pressed.
//!
//! One window at a time (a second request presents the open one). The check runs on a
//! worker thread and hops back to the main loop with its result; if the window was
//! closed meanwhile the result is dropped.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use usage_core::about::{about_text, REPO_URL};
use usage_core::update::{self, UpdateStatus};

struct State {
    window: gtk::Window,
    check: gtk::Button,
    open: gtk::Button,
    status: gtk::Label,
    /// The page "Open download page" goes to.
    url: String,
    /// Which check the window is waiting for (0 = none).
    waiting: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut slot| slot.as_mut().map(f)))
}

/// Pango markup for the About body: every line escaped, the repository link clickable.
pub fn body_markup() -> String {
    let escaped = glib::markup_escape_text(&about_text()).to_string();
    let link = format!("<a href=\"{0}\">{0}</a>", glib::markup_escape_text(REPO_URL));
    escaped.replace(&glib::markup_escape_text(REPO_URL).to_string(), &link)
}

/// Close the window if it is open (at quit).
pub fn close_now() {
    if let Some(w) = with_state(|s| s.window.clone()) {
        w.close();
    }
}

/// Show the About window, or bring the open one to the front.
pub fn open(parent: &gtk::Window) {
    if let Some(w) = with_state(|s| s.window.clone()) {
        w.present();
        return;
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("About Claude Usage Widget");
    window.set_transient_for(Some(parent));
    window.set_type_hint(gtk::gdk::WindowTypeHint::Dialog);
    window.set_keep_above(true);
    window.set_resizable(false);
    window.set_position(gtk::WindowPosition::CenterOnParent);
    window.set_border_width(16);

    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let body = gtk::Label::new(None);
    body.set_markup(&body_markup());
    body.set_xalign(0.0);
    body.set_line_wrap(true);
    body.set_max_width_chars(48);
    column.pack_start(&body, false, false, 0);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_line_wrap(true);
    status.set_max_width_chars(48);
    status.set_no_show_all(true);
    column.pack_start(&status, false, false, 0);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let check = gtk::Button::with_label("Check for updates");
    let open_page = gtk::Button::with_label("Open download page");
    open_page.set_no_show_all(true);
    let close = gtk::Button::with_label("Close");
    buttons.pack_start(&check, false, false, 0);
    buttons.pack_start(&open_page, false, false, 0);
    buttons.pack_start(&close, false, false, 0);
    column.pack_start(&buttons, false, false, 0);
    window.add(&column);

    check.connect_clicked(|_| start_check());
    open_page.connect_clicked(|_| open_download_page());
    {
        let w = window.clone();
        close.connect_clicked(move |_| w.close());
    }
    // Whatever closes the window (button, window manager, quit) ends up here.
    window.connect_destroy(|_| {
        STATE.with(|cell| cell.try_borrow_mut().map(|mut s| *s = None).ok());
    });

    STATE.with(|cell| {
        *cell.borrow_mut() = Some(State {
            window: window.clone(),
            check,
            open: open_page,
            status,
            url: String::new(),
            waiting: 0,
        })
    });
    window.show_all();
}

/// The "Check for updates" button: disable it, say so, and ask on a worker thread.
fn start_check() {
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    let started = with_state(|s| {
        if s.waiting != 0 {
            return false;
        }
        s.waiting = id;
        s.check.set_sensitive(false);
        s.open.hide();
        s.status.set_text("Checking…");
        s.status.show();
        true
    });
    if started != Some(true) {
        return;
    }
    std::thread::spawn(move || {
        // A panic in the check must not leave the window waiting forever.
        let status = std::panic::catch_unwind(update::check)
            .unwrap_or_else(|_| UpdateStatus::Failed("the check stopped unexpectedly".into()));
        glib::MainContext::default().invoke(move || deliver(id, status));
    });
}

/// A check finished. Ignored unless the window that asked is still open and waiting.
fn deliver(id: u64, status: UpdateStatus) {
    with_state(|s| {
        if s.waiting != id {
            return;
        }
        s.waiting = 0;
        s.check.set_sensitive(true);
        s.status.set_text(&status.message());
        s.status.show();
        if matches!(status, UpdateStatus::Available { .. }) {
            s.url = status.url().to_string();
            s.open.show();
        }
    });
}

fn open_download_page() {
    let Some((window, url)) = with_state(|s| (s.window.clone(), s.url.clone())) else { return };
    if gtk::show_uri_on_window(Some(&window), &url, 0).is_err() {
        // The reason is of no use to the user; show where to go instead.
        with_state(|s| s.status.set_text(&format!("Couldn't open a browser. The page is {url}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_links_the_repository_once_and_escapes_the_rest() {
        let m = body_markup();
        assert!(m.contains(&format!("<a href=\"{REPO_URL}\">{REPO_URL}</a>")));
        assert_eq!(m.matches("<a ").count(), 1);
        assert!(m.starts_with("Claude Usage Widget v"));
        assert!(m.contains("Not affiliated"));
        // Text with markup characters can't break out of the markup.
        assert_eq!(glib::markup_escape_text("a <b> & c").as_str(), "a &lt;b&gt; &amp; c");
    }

    #[test]
    fn the_body_markup_parses() {
        // `<a>` is GtkLabel markup, not Pango's: check the rest with the link as plain bold.
        let plain = body_markup().replace(&format!("<a href=\"{REPO_URL}\">"), "<b>").replace("</a>", "</b>");
        let r = gtk::pango::parse_markup(&plain, '\0');
        assert!(r.is_ok(), "{r:?}");
    }
}
