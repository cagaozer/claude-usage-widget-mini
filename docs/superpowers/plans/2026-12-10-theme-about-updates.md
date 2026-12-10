# Theme, About, update check and a noticeable first launch — plan

Source: the user's hands-on findings F1–F4 (2026-12-10). Applies to every face:
Windows, macOS, Linux desktop (`linux-gui`) and Linux console (`linux/src/tui`).

## Decisions (user)

- **Theme:** three choices in the right-click menu: Match system (default), Dark, Light.
  Saved with the other settings. The console box follows the same setting.
- **About:** a menu item showing the app name, version and the GitHub repo.
- **Check for updates:** inside About, only when clicked (never in the background).
  It says "You're up to date (v0.1.1)" or "Version 0.2.0 is available" with a button
  that opens the release page. No self-install (separate, later work).
- **First launch must be noticeable.**

## Design

### Core (`usage_core`), shared by every face

- `settings::Theme { System, Dark, Light }`, serde lowercase, `#[serde(default)]` →
  `System`. `Settings.theme`. Old settings files without the field load as `System`.
- `layout::Palette { bg, text, dim, track, green, amber, red, accent }` with `DARK`
  (today's colours exactly) and `LIGHT` (bg `#F7F7F5`, text `#1F1F1E`, dim `#6B6B66`,
  track `#DADAD6`, slightly darker bar colours chosen for contrast on the light bg).
  `accent` = `#D97757` in both. `layout::palette(theme, system_dark: bool) -> &'static Palette`.
  `level_color(level, stale, &Palette)`. The old `BG`/`TEXT`/… constants go away; every
  face takes colours from the palette.
- Menu: `Refresh now · Refresh every ▸ · Opacity ▸ · Theme ▸ · Organization ▸ ·
  separator · About… · Sign out / Sign in · Quit`. `ID_THEME = 130` + index over
  `THEME_CHOICES = [System, Dark, Light]` labelled "Match system", "Dark", "Light";
  `ID_ABOUT = 303`. `Action::Theme(Theme)` (controller saves it and returns
  `Effect::Relayout`) and `Action::About` (platform UI, like `SignIn`/`Quit`).
- `about` module: `NAME = "Claude Usage Widget"`, `VERSION = env!("CARGO_PKG_VERSION")`,
  `REPO_URL = "https://github.com/cagaozer/claude-usage-widget-mini"`,
  `RELEASES_URL = REPO_URL + "/releases"`, and the About body text.
- `update` module: `check() -> UpdateStatus` does one blocking
  `GET https://api.github.com/repos/cagaozer/claude-usage-widget-mini/releases/latest`
  with the existing honest User-Agent, `Accept: application/vnd.github+json`, short
  timeouts. Parses `tag_name` and `html_url`. `UpdateStatus::{UpToDate(String),
  Available { version, url }, Failed(String)}`. A pure `compare(current, tag)` handles
  `v` prefixes and numeric dotted versions; the URL must start with the repo URL or
  the status falls back to `RELEASES_URL`. The HTTP part sits behind a small trait so
  tests never touch the network. Messages: "You're up to date (v0.1.1).",
  "Version 0.2.0 is available.", "Couldn't check for updates: …".
- `view`: signed out is a call to action. `ViewModel` gains a way to say "draw with the
  accent" (e.g. `attention: bool` on `Message`), true only for `SignedOut`. Faces draw a
  2 px accent border and the message in the accent colour.

### Faces

| | Match system detection (and live change) | About UI | Open URL |
|---|---|---|---|
| Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme` (0 = dark; missing = light); repaint on `WM_SETTINGCHANGE` "ImmersiveColorSet" | `MessageBoxW`: about text + "Check for updates now?" (Yes/No); result box offers to open the release page (Yes/No) | `ShellExecuteW` |
| macOS | `NSApp.effectiveAppearance` best match of Aqua/DarkAqua; redraw when it changes | `NSAlert` with "Check for Updates", "Open GitHub", "Close"; result alert with "Open Download Page" | `NSWorkspace openURL` |
| Linux desktop | GNOME `org.gnome.desktop.interface color-scheme` (`prefer-dark`) via gio, only if the schema exists; else GTK theme name ending `-dark`; else dark. Watch for changes. | GTK dialog (name, version, repo link, Check for updates / Close); the result replaces the status line, with "Open download page" | `gtk::show_uri_on_window` |
| Linux console | `COLORFGBG` (background 0–6 or 8 = dark) if set, else dark | Overlay: name, version, repo URL; `u` checks, Esc closes; result shown with the release URL as text | — (shows the URL) |

The update check always runs on a worker thread; the result comes back to the UI thread
the way each face already delivers fetcher events.

**F1 (Linux desktop):** Windows and macOS open the sign-in window automatically on a
first launch (no stored session); the Linux desktop face doesn't. Make it match. The
accent border on the signed-out panel covers the case where the user closes sign-in.

## Global constraints (unchanged from the Linux plan)

Session key never logged; HTTP only from core; shared copy and colours only from core;
everything cfg-gated so each platform still builds; commits as cagaozer with no AI
trailers; tests never use the network, a real key, the user's display, keyring or config.
README privacy notes must say the update check contacts api.github.com, only on click.

## Tasks

1. **Core**: Theme, Palette, menu entries, `about`, `update`, view attention; tests.
   Every face is updated just enough to compile against the new palette API with its
   current look (dark), so the workspace stays green.
2. **Linux desktop**: theme detection + live change, palette drawing, accent border,
   About dialog + update check, auto-open sign-in on first launch. Tests on private Xvfb.
3. **Linux console**: theme via `COLORFGBG`, light palette in the colour mapper, accent
   border, About overlay + update check.
4. **Windows**: theme detection + live change, About and update boxes, accent border.
   Verified by CI (no Windows build here).
5. **macOS**: same for macOS. Verified by CI.
6. **Docs**: README (menu, theme, About, privacy note on api.github.com), ARCHITECTURE,
   CHANGELOG.
7. **Review**, push, CI green; then a hands-on checklist for the user on Linux, plus a
   prompt for the Windows session (and a Mac, if available).
