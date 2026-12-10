// SPDX-License-Identifier: GPL-3.0-or-later
//! The right-click menu: the shared menu model (`usage_core::menu`) turned into a
//! `gtk::Menu`, and a click turned back into an `Action` for the controller.
//!
//! No borrow of the app state is held while the menu is open or while an action runs:
//! GTK calls back from inside its own loops, and an action (Quit, sign-in) can re-enter.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use usage_core::menu::{build_menu, menu_action, Action, MenuEntry, MenuItem};

use crate::app;

/// How one item is drawn; the part of the mapping that needs no display to test.
#[derive(Debug, Clone, PartialEq)]
enum Row {
    /// A plain item.
    Plain { id: usize, label: String, sensitive: bool },
    /// An item with a check column; `active` is its checked state.
    Check { id: usize, label: String, active: bool, sensitive: bool },
    Separator,
    Submenu { title: String, items: Vec<Row> },
}

/// Map the shared model to rows. Top-level items get a check column only when checked;
/// items in a submenu are alternatives, so all of them get one (labels line up whether
/// or not one is checked). Disabled items are insensitive.
fn plan(entries: &[MenuEntry]) -> Vec<Row> {
    fn item(it: &MenuItem, choice: bool) -> Row {
        if choice || it.checked {
            Row::Check { id: it.id, label: it.label.clone(), active: it.checked, sensitive: it.enabled }
        } else {
            Row::Plain { id: it.id, label: it.label.clone(), sensitive: it.enabled }
        }
    }
    entries
        .iter()
        .map(|e| match e {
            MenuEntry::Item(it) => item(it, false),
            MenuEntry::Separator => Row::Separator,
            MenuEntry::Submenu(title, items) => {
                Row::Submenu { title: title.clone(), items: items.iter().map(|it| item(it, true)).collect() }
            }
        })
        .collect()
}

/// Build the widgets for `rows`; every item reports its id to `on_command`.
fn build(rows: &[Row]) -> gtk::Menu {
    fn connect(widget: &impl IsA<gtk::MenuItem>, id: usize) {
        widget.connect_activate(move |_| on_command(id));
    }
    fn add(menu: &gtk::Menu, row: &Row) {
        match row {
            Row::Plain { id, label, sensitive } => {
                let w = gtk::MenuItem::with_label(label);
                w.set_sensitive(*sensitive);
                connect(&w, *id);
                menu.append(&w);
            }
            Row::Check { id, label, active, sensitive } => {
                let w = gtk::CheckMenuItem::with_label(label);
                w.set_active(*active);
                w.set_sensitive(*sensitive);
                connect(&w, *id);
                menu.append(&w);
            }
            Row::Separator => menu.append(&gtk::SeparatorMenuItem::new()),
            Row::Submenu { title, items } => {
                let sub = gtk::Menu::new();
                for it in items {
                    add(&sub, it);
                }
                let head = gtk::MenuItem::with_label(title);
                head.set_submenu(Some(&sub));
                menu.append(&head);
            }
        }
    }
    let menu = gtk::Menu::new();
    for row in rows {
        add(&menu, row);
    }
    menu.show_all();
    menu
}

/// Build the menu for the current state and show it where the pointer was pressed.
pub fn popup(at: &gdk::EventButton) {
    let Some(menu) = app::with_app(|a| {
        let (entries, snap) = build_menu(&a.ctl);
        // A click is decoded against the org list the user saw, not the live one.
        a.menu_snapshot = snap;
        let menu = build(&plan(&entries));
        a.menu = Some(menu.clone());
        menu
    }) else {
        return;
    };
    // Outside the borrow. Returns at once; the chosen item calls `on_command` from the loop.
    menu.popup_at_pointer(Some(at));
}

/// An item was chosen.
fn on_command(id: usize) {
    let Some(action) = app::with_app(|a| menu_action(id, &a.menu_snapshot)) else { return };
    // Deferred to the main loop so nothing runs inside the menu's own signal handling.
    glib::idle_add_local_once(move || match action {
        Action::Quit => app::quit(),
        Action::SignIn => app::begin_sign_in(),
        Action::About => app::show_about(),
        action => {
            app::with_app(|a| {
                let fx = a.ctl.apply(action);
                a.run_effects(fx);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use usage_core::menu::{ID_OPACITY, ID_QUIT, ID_REFRESH};

    fn mi(id: usize, label: &str, checked: bool, enabled: bool) -> MenuItem {
        MenuItem { id, label: label.into(), checked, enabled }
    }

    #[test]
    fn top_level_items_are_plain_unless_checked() {
        let rows = plan(&[
            MenuEntry::Item(mi(ID_REFRESH, "Refresh now", false, true)),
            MenuEntry::Separator,
            MenuEntry::Item(mi(ID_QUIT, "Quit", true, true)),
        ]);
        assert_eq!(rows[0], Row::Plain { id: ID_REFRESH, label: "Refresh now".into(), sensitive: true });
        assert_eq!(rows[1], Row::Separator);
        assert!(matches!(rows[2], Row::Check { active: true, .. }));
    }

    #[test]
    fn disabled_items_are_insensitive() {
        let rows = plan(&[MenuEntry::Item(mi(ID_REFRESH, "Refresh now", false, false))]);
        assert_eq!(rows[0], Row::Plain { id: ID_REFRESH, label: "Refresh now".into(), sensitive: false });
        let rows = plan(&[MenuEntry::Submenu("S".into(), vec![mi(1, "a", false, false)])]);
        let Row::Submenu { items, .. } = &rows[0] else { panic!("not a submenu") };
        assert!(matches!(items[0], Row::Check { sensitive: false, active: false, .. }));
    }

    #[test]
    fn submenu_items_are_all_check_items_with_the_checked_one_active() {
        let rows = plan(&[MenuEntry::Submenu(
            "Opacity".into(),
            vec![mi(ID_OPACITY, "50%", false, true), mi(ID_OPACITY + 1, "100%", true, true)],
        )]);
        let Row::Submenu { title, items } = &rows[0] else { panic!("not a submenu") };
        assert_eq!(title, "Opacity");
        let active: Vec<bool> = items.iter().map(|r| matches!(r, Row::Check { active: true, .. })).collect();
        assert_eq!(active, [false, true]);
        assert!(items.iter().all(|r| matches!(r, Row::Check { .. })));
    }

    #[test]
    fn the_real_menu_maps_every_entry() {
        use usage_core::controller::Controller;
        use usage_core::session::{Session, SessionStore};
        struct NoStore;
        impl SessionStore for NoStore {
            fn load(&self) -> Option<Session> {
                None
            }
            fn save(&self, _: &Session) -> std::io::Result<()> {
                Ok(())
            }
            fn clear(&self) {}
        }
        let dir = tempfile::tempdir().unwrap();
        let ctl = Controller::new(
            dir.path().to_path_buf(),
            usage_core::settings::Settings::default(),
            Box::new(NoStore),
            std::sync::Arc::new(|_, _| {}),
        );
        let (entries, _) = build_menu(&ctl);
        let rows = plan(&entries);
        assert_eq!(rows.len(), entries.len());
        // The saved interval and opacity are the checked entries of their submenus.
        let checked = |title: &str| {
            rows.iter().find_map(|r| match r {
                Row::Submenu { title: t, items } if t == title => {
                    Some(items.iter().filter(|i| matches!(i, Row::Check { active: true, .. })).count())
                }
                _ => None,
            })
        };
        assert_eq!(checked("Refresh every"), Some(1));
        assert_eq!(checked("Opacity"), Some(1));
    }
}
