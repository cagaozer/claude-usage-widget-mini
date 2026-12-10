// SPDX-License-Identifier: GPL-3.0-or-later
//! "Match system": does the desktop prefer a dark look? GNOME's `color-scheme` setting
//! first (only if its schema is installed), then the GTK theme; with no hint at all the
//! widget stays dark, as it has always been.

use gtk::gio;
use gtk::prelude::*;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "color-scheme";

/// The decision, kept apart from the lookups so it needs no desktop to test.
/// `color_scheme` is GNOME's value if it could be read ("default", "prefer-dark",
/// "prefer-light"); `theme_name` and `prefer_dark` are GTK's own settings.
pub fn decide(color_scheme: Option<&str>, theme_name: Option<&str>, prefer_dark: bool) -> bool {
    match color_scheme {
        Some("prefer-dark") => return true,
        Some("prefer-light") => return false,
        _ => {} // "default" (no preference) or unknown: ask the GTK theme
    }
    if theme_name.is_some_and(|n| n.to_lowercase().ends_with("-dark")) || prefer_dark {
        return true;
    }
    // Nothing says light: today's look.
    true
}

/// GNOME's interface settings, if this desktop has the schema and the key. Looked up in
/// the schema source first: `gio::Settings::new` aborts the process on a missing schema.
pub fn desktop_settings() -> Option<gio::Settings> {
    let schema = gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)?;
    schema.has_key(KEY).then(|| gio::Settings::new(SCHEMA))
}

/// Whether the desktop currently prefers dark, read fresh.
pub fn system_dark(settings: Option<&gio::Settings>) -> bool {
    let scheme = settings.map(|s| s.string(KEY).to_string());
    let gtk = gtk::Settings::default();
    let name = gtk.as_ref().and_then(|s| s.gtk_theme_name()).map(|n| n.to_string());
    let prefer_dark = gtk.is_some_and(|s| s.is_gtk_application_prefer_dark_theme());
    decide(scheme.as_deref(), name.as_deref(), prefer_dark)
}

/// Call `on_change` whenever the desktop's choice may have changed.
pub fn watch(settings: Option<&gio::Settings>, on_change: impl Fn() + Clone + 'static) {
    if let Some(s) = settings {
        let f = on_change.clone();
        s.connect_changed(Some(KEY), move |_, _| f());
    }
    if let Some(g) = gtk::Settings::default() {
        let f = on_change.clone();
        g.connect_gtk_theme_name_notify(move |_| f());
        g.connect_gtk_application_prefer_dark_theme_notify(move |_| on_change());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_scheme_wins_when_it_says_something() {
        assert!(decide(Some("prefer-dark"), Some("Yaru"), false));
        assert!(!decide(Some("prefer-light"), Some("Yaru-dark"), true));
    }

    #[test]
    fn default_scheme_falls_through_to_the_gtk_theme() {
        assert!(decide(Some("default"), Some("Yaru-dark"), false));
        assert!(decide(Some("default"), Some("Adwaita-Dark"), false));
        assert!(decide(Some("default"), Some("Adwaita"), true));
        assert!(decide(None, Some("Adwaita-dark"), false));
    }

    #[test]
    fn no_hint_at_all_is_dark() {
        assert!(decide(None, None, false));
        assert!(decide(Some("default"), Some("Adwaita"), false));
        assert!(decide(Some("something-new"), None, false));
    }
}
