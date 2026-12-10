// SPDX-License-Identifier: GPL-3.0-or-later
//! The widget's GTK window: a small undecorated, always-on-top, transparent-cornered
//! toplevel holding one drawing area. Only builds the widgets and turns GTK events into
//! `app` calls; the state and the decisions live in `app.rs`.

use gtk::gdk;
use gtk::glib::Propagation;
use gtk::prelude::*;
use usage_core::geometry::Rect;
use usage_core::layout::W;

use crate::app;

pub struct Widgets {
    pub window: gtk::Window,
    pub area: gtk::DrawingArea,
}

/// Create the (not yet shown) window sized `W` x `height`, at `opacity_pct`.
pub fn create(height: i32, opacity_pct: u8) -> Widgets {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Claude Usage");
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_skip_taskbar_hint(true);
    window.set_skip_pager_hint(true);
    window.set_keep_above(true);
    window.stick();
    window.set_type_hint(gdk::WindowTypeHint::Utility);
    // The widget never takes the keyboard focus from what the user is working in.
    window.set_accept_focus(false);
    window.set_focus_on_map(false);
    // RGBA visual + our own background: the corners outside the rounded rectangle stay clear.
    window.set_app_paintable(true);
    // Use the RGBA visual whenever there is one: a compositor can start or stop while
    // we run, and the visual can't be changed after the window is shown.
    if let Some(visual) = gtk::prelude::WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.set_opacity(opacity_pct as f64 / 100.0);
    window.set_default_size(W, height);
    window.set_size_request(W, height);

    let area = gtk::DrawingArea::new();
    area.set_size_request(W, height);
    area.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK);
    window.add(&area);

    area.connect_draw(|_, cr| {
        app::paint(cr);
        Propagation::Proceed
    });
    area.connect_button_press_event(|_, ev| {
        app::on_press(ev);
        Propagation::Stop
    });
    area.connect_button_release_event(|_, ev| {
        let (x, y) = ev.position();
        app::on_release(ev.button(), x, y);
        Propagation::Stop
    });
    window.connect_configure_event(|_, ev| {
        app::on_configure(ev.position());
        Propagation::Proceed.into()
    });
    // The window manager's close (Alt+F4 included) is the same as Quit.
    window.connect_delete_event(|_, _| {
        app::quit();
        Propagation::Stop
    });
    if let Some(screen) = gtk::prelude::WidgetExt::screen(&window) {
        // Without a compositor the corners can't be transparent: the paint goes square.
        let area = area.clone();
        screen.connect_composited_changed(move |_| area.queue_draw());
        screen.connect_monitors_changed(|_| app::keep_on_screen());
        screen.connect_size_changed(|_| app::keep_on_screen());
    }
    Widgets { window, area }
}

/// Work areas of all monitors, plus the primary one, as core `Rect`s.
pub fn work_areas() -> (Vec<Rect>, Rect) {
    let rect = |r: gdk::Rectangle| Rect { left: r.x(), top: r.y(), right: r.x() + r.width(), bottom: r.y() + r.height() };
    let Some(display) = gdk::Display::default() else { return (Vec::new(), Rect::default()) };
    let areas: Vec<Rect> = (0..display.n_monitors()).filter_map(|i| display.monitor(i)).map(|m| rect(m.workarea())).collect();
    let primary = display
        .primary_monitor()
        .map(|m| rect(m.workarea()))
        .or_else(|| areas.first().copied())
        .unwrap_or_default();
    (areas, primary)
}
