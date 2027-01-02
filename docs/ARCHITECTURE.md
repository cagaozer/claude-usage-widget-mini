# Architecture

This document explains how Claude Usage Widget is put together, for anyone who wants to
read, change or port the code. For installing and using the widget, see the
[README](../README.md).

## The idea in one paragraph

claude.ai has an internal endpoint that its own **Settings → Usage** page uses. Given
the user's claude.ai web session (the `sessionKey` cookie), it returns the 5-hour and
weekly limits as percentages with reset times. The widget gets that cookie once, by
letting the user sign in on the real claude.ai login page inside an embedded browser
window, stores it securely, and then asks the endpoint for fresh numbers on a timer.
Everything except the window, the drawing, the embedded browser and the secure storage
is plain Rust shared by all platforms.

## Repository layout

```
Cargo.toml          Cargo workspace (members: core, windows, macos, linux, linux-gui) + release profile
core/               crate usage_core: platform-neutral logic, no OS APIs
windows/            crate claude_usage_widget_win → ClaudeUsageWidget.exe
macos/              crate claude_usage_widget_mac → ClaudeUsageWidget.app
linux/              crate claude_usage_widget_linux → claude-usage-widget (console face + launcher)
linux-gui/          crate claude_usage_widget_linux_gui → claude-usage-widget-gui (desktop face)
assets/images/      icon.svg: the one source of the app icon
packaging/linux/    install.sh, .desktop entry, icons/ (PNG sizes + SVG) and INSTALL.txt for the Linux download
tests/fixtures/     sample API responses used by core tests
scripts/            Windows leak-check script, linux-package.sh (builds the Linux tarball),
                    make-icons.sh (renders every platform icon from assets/images/icon.svg),
                    test-install.sh (tests install.sh against the built tarball)
.github/workflows/  CI: build + test all three apps, publish releases on v* tags
docs/               INSTALL.md (every install method), releases/ (release page texts),
                    screenshots (Windows, macOS, Linux), this file, design specs and plans
```

Each platform crate compiles to an empty `main` on other OSes, so
`cargo build --workspace` and `cargo test --workspace` work anywhere.

## core (usage_core)

| Module | Responsibility |
|---|---|
| `usage` | Parse `/api/organizations` and `/api/organizations/{id}/usage` JSON into `Org`, `Limits`, `Window` (percent + reset time). Missing windows mean "no limits on this plan". |
| `source` | `UsageSource` trait and `HttpSource` (ureq + rustls). Maps HTTP status/body to `FetchError::{Auth, Blocked, Network, Format}`. Sends an honest `User-Agent: ClaudeUsageWidget/<version>`. |
| `fetcher` | Background thread that polls a `UsageSource` on an interval (floor 30 s) and accepts commands (refresh now, change interval, switch org, stop). Picks the org to show. The controller stops it with `detach`, which never waits for a request in flight, so sign-out and quit are instant even on a stalled network. |
| `controller` | The app's state machine (see below). |
| `view` | Turns state into a `ViewModel`: rows of label / bar fill / percent / countdown, or a status message. `attention(state)` is true only when signed out; faces use it to draw the accent border. |
| `format` | Countdown text ("1h 52m", "4d 6h", "resetting…") and color level (green < 75 %, amber 75–90 %, red ≥ 90 %). |
| `layout` | Widget size and column positions shared by all renderers, and the colors: a `Palette` (`bg`, `text`, `dim`, `track`, `green`, `amber`, `red`, `accent`) with `DARK` and `LIGHT` instances. `palette(theme, system_dark)` picks one, and `Palette::level` gives the bar color (grey when stale). |
| `menu` | The right-click menu as data (`MenuEntry`), and decoding a clicked id back into an `Action`. Includes the Theme submenu (Match system, Dark, Light) and About…. |
| `settings` | `settings.json` (opacity, interval, position, chosen org, `Theme`), sanitized on load (an unknown theme becomes Match system), written atomically. |
| `about` | The name, version, repository and releases URLs, and the About text every face shows. |
| `update` | The "Check for updates" action. `check()` makes one blocking request to GitHub's latest-release API and returns an `UpdateStatus` (`UpToDate`, `Available`, `Failed`); it runs only on a click, on a worker thread. The HTTP call sits behind the `Http` trait so tests never use the network. Versions are compared numerically, and a release URL that is not a plain page under the repository falls back to the releases page. |
| `session` | `Session` (redacted `Debug`), the `SessionStore` trait, and `session_from_cookies`, which accepts only cookies for `claude.ai` or its subdomains. |
| `geometry` | Keeps the widget on a visible screen (`Rect` in top-left, y-down coordinates). |
| `instance` | Single-instance lock via an OS file lock (used on macOS). |
| `demo` | Fake data for `--demo` (debug builds only). |

### Controller and data flow

```
            user actions                         fetch thread
 platform ───────────────► Controller ◄──── Sink(gen, Event) ◄──── Fetcher ──► claude.ai
 (window,   ◄─────────────     │
  menu)       Vec<Effect>      └── SessionStore (DPAPI / Keychain), settings.json
```

- The platform forwards clicks, menu choices and fetch events to the `Controller` and
  performs the `Effect`s it returns: `Relayout` (resize to fit, repaint), `Opacity`, and
  `SignInCleanup`. The controller itself never calls an OS API, which is why all of its
  behavior is unit-tested in `core`.
- **Colors.** Faces never hard-code colors. Each takes the `Palette` for the current
  theme from `layout::palette`, passing in whether the system is dark (detected by the
  face, see below), and draws everything from it, including the accent border of a
  signed-out widget. Choosing a theme is an `Action::Theme` that the controller saves
  and answers with `Relayout`; `Action::About` is left to the platform, like sign-in.
- Fetch events cross threads through a `Sink` closure supplied by the platform (Windows:
  `PostMessage` to the widget window; macOS: `DispatchQueue::main().exec_async`).
- **Generation tagging.** Every time the fetcher is replaced or stopped (sign-out, sign-in,
  quit), the controller bumps a generation counter. Each event carries the generation of
  the fetcher that produced it, and `handle_posted` drops events from older generations.
  This stops a fetch that was in flight during sign-out from flipping the widget back to
  showing numbers.
- Network errors keep the last numbers on screen, greyed, with "Offline — retrying". An
  auth error signs out. A response that no longer parses shows "Usage format changed".

## windows

- `app.rs`: start-up. A named mutex keeps one instance, COM is initialized for WebView2,
  settings and the DPAPI-stored session are loaded.
- `widget.rs`: a layered, topmost, tool-window popup that never takes focus. Painted with
  GDI into an off-screen bitmap (no flicker), scaled for per-monitor DPI. Dragging works
  by answering `WM_NCHITTEST` with "caption" everywhere except the close button.
  Functions that open nested message loops (the context menu, the sign-in window) take
  the `HWND`, not `&mut App`, so no reference is held while `wndproc` is re-entered.
- `topmost.rs`: keeps the widget in the always-on-top layer. `WS_EX_TOPMOST` at creation
  is not enough, because other programs can push a topmost window back among ordinary
  windows. A 1-second timer in `widget.rs` calls `ensure_topmost`, which re-asserts
  `HWND_TOPMOST` only if an ordinary window sits above the widget (or the flag is gone).
  The healthy case is a no-op, so the widget never jumps over its own menu.
- `signin.rs`: a WebView2 window on `https://claude.ai/login` with a fresh profile. Pop-ups
  are left to WebView2's default handling so Google's `window.opener` hand-back works.
  The cookie manager is polled once a second for `sessionKey`; the profile folder is
  deleted afterwards.
- `theme.rs`: Match system reads `AppsUseLightTheme` under
  `HKCU\...\Themes\Personalize` (0 means dark, anything else or missing means light);
  `widget.rs` repaints on `WM_SETTINGCHANGE` "ImmersiveColorSet". About is a message box
  that asks before checking; the check runs on a worker thread and posts its result back
  as a registered window message, and an available update offers to open the release
  page with `ShellExecuteW`.
- `dpapi_store.rs`: the session encrypted with DPAPI (current user) in `session.bin`.

## macos

- `main.rs`: single-instance file lock, then starts the app with the Keychain session or
  sign-in.
- `app.rs`: owns the controller, the panel and the countdown timer in a main-thread
  `thread_local`. Handlers borrow it briefly and never across nested event loops (context
  menu, window drag). Timers are scheduled in the run loop's common modes so they keep
  firing while a menu is open. Converts between AppKit's bottom-left coordinates and the
  shared top-left ones. The position is saved whenever the panel moves (`windowDidMove:`),
  so it survives logout or shutdown, not only Quit.
- `panel.rs`: a borderless, non-activating `NSPanel` at floating level that joins all
  Spaces, with a custom flipped `NSView` that forwards drawing and mouse events.
- `draw.rs`: paints the `ViewModel` with AppKit (rounded background, bars, SF text) using
  the shared layout numbers.
- `menu.rs`: builds an `NSMenu` from the shared menu model.
- `signin.rs`: a normal (not modal) window with a `WKWebView` on claude.ai's login page,
  using a non-persistent data store (nothing written to disk) and WebKit's default user
  agent. Pop-ups are hosted in a real second window created with WebKit's configuration,
  at most one at a time. Cookies are polled once a second; when a claude.ai `sessionKey`
  appears, the windows are torn down and the session is handed back. The window is not
  modal on purpose: under a modal session WebKit's messages from its helper processes
  were never delivered and the page stayed blank. Because the app has no Dock icon, a
  click on the widget (or "Sign in" in its menu) while signing in brings the sign-in
  window back to the front.
- `theme.rs`: Match system takes the best match of Aqua and DarkAqua from the view's
  effective appearance; `panel.rs` repaints in `viewDidChangeEffectiveAppearance`.
  `aboutbox.rs` is an `NSAlert` with Check for Updates, Open GitHub and Close; the
  update check runs on a worker thread and its result alert offers Open Download Page.
- `keychain.rs`: the session as a generic password (service `ClaudeUsageWidget`, account
  `claude.ai`) in the login Keychain.
- `scripts/bundle.sh` assembles and ad-hoc signs the `.app`; `smoke.sh` and `leakcheck.sh`
  are the automated checks CI runs.

## linux

The Linux widget has two faces that share one sign-in, split into two crates so the
console never links GTK.

`linux/` (`claude-usage-widget`, plus a library the desktop crate uses):

- `face.rs`: command-line parsing and which face to show. A terminal gets the console
  face (even on a desktop, so tmux and zellij panes show the box); a launch from the app
  menu or autostart, or `--gui`, runs `claude-usage-widget-gui`, found beside the
  launcher or on `PATH`. With no display and no terminal there is nothing to show.
- `desktop.rs`: the per-user menu entry. It writes the `.desktop` file (with `Exec=` set to
  the launcher's full path, so it works before the next login), the icon set (embedded in
  the binary) under the XDG data home, and optionally an autostart entry. It backs
  `claude-usage-widget --install-menu [--autostart|--no-autostart]` and `--uninstall-menu`,
  which `packaging/linux/install.sh` calls; nothing needs root.
- `store.rs`: the `SessionStore`. The Secret Service keyring when one is reachable,
  otherwise a private file (`session.json`, mode 0600, directory 0700, atomic write).
  Each copy carries a `saved_at` time and the newer one wins on load, so a key pasted
  over SSH is not shadowed by an older desktop key. `clear` clears both. `load_state`
  reports `Session`, `Empty` (a reachable keyring with nothing in it: a first launch),
  `Locked` (a keyring that is locked or failing, so a session may be in there) or
  `Unavailable` (no keyring and no file).
- `secret.rs`: the Secret Service over D-Bus (GNOME Keyring, KWallet, KeePassXC), item
  label `Claude Usage Widget`, attributes `service=ClaudeUsageWidget`,
  `account=claude.ai`. With no session bus at all it reports "unavailable" at once
  instead of autolaunching one, so a headless server falls back to the file.
- `paths.rs`: `$XDG_CONFIG_HOME/claude-usage-widget` (fallback `~/.config/...`), mode
  0700. Desktop settings are `settings.json` there; console settings are `tui/settings.json`.
- `tui/`: the console face on ratatui and crossterm. It draws the shared `ViewModel` as a
  box, handles keys (refresh, sign in, menu, move, quit), and restores the terminal on
  every exit path: quit, Ctrl+C, SIGTERM, SIGHUP and panics. `theme.rs` reads
  `COLORFGBG` for Match system (dark when unset); the colour mapper has a light palette
  and the border turns accent when signed out. `about.rs` is the About overlay (`a`
  opens it, `u` checks on a worker thread, `Esc` closes it and drops a check still
  running); it shows the release link as text. `signin.rs` is the paste
  sign-in: the user pastes the `sessionKey` cookie, it is shown as bullets only and is
  checked by listing the organizations once before it is accepted.

`linux-gui/` (`claude-usage-widget-gui`):

- `window.rs`: a small undecorated, always-on-top toplevel with transparent corners and
  one drawing area. `app.rs` owns the controller, window and timers in a main-thread
  `thread_local`; handlers borrow it briefly and never across the context menu or a
  window drag, which run nested loops.
- `draw.rs`: paints the `ViewModel` with Cairo and Pango using the shared layout numbers.
- `menu.rs`: builds a GTK menu from the shared menu model.
- `theme.rs`: Match system reads GNOME's `color-scheme` (only if the schema exists),
  else a GTK theme whose name ends in `-dark` or the dark preference, else dark, and
  watches for changes. `aboutbox.rs` is a GTK window (name, version, repository link,
  Check for updates, Open download page, Close); the check runs on a worker thread and the
  link opens with `gtk::show_uri_on_window`.
- `main.rs` sets the program name to the app id, so the window class (`WM_CLASS`) is
  `claude-usage-widget` and the desktop matches windows to the menu entry. Every window
  (widget, Sign-in, About) gets the app icon.
- First launch: `app.rs` maps the store's `LoadState` to a start mode; only `Empty` opens
  sign-in by itself.
- `signin.rs`: claude.ai's login page in a WebKitGTK web view (4.1 API, libsoup 3) with an
  ephemeral context, so cookies and cache live in memory only. Pop-ups (Google, Apple,
  SSO) open in one related window so `window.opener` works. Once a second the cookie jar
  for `https://claude.ai` is read; when a `sessionKey` appears, the windows are torn down
  and the session is handed back.
- The desktop face takes the single-instance lock from core, so a second launch exits
  silently. Console instances are not limited.

## Security and privacy rules

- Never reads or reuses Claude Code's credentials.
- Never bypasses bot protection: plain HTTPS with an honest user agent; a challenge page
  counts as "blocked, retry later". The sign-in browsers keep their default identity.
- The session key is stored only in DPAPI-encrypted form (Windows), the Keychain (macOS) or
  the Secret Service keyring (Linux), is redacted from `Debug` output, and is never logged. Debug-build sign-in logs show page
  addresses without query strings, never cookies.
- Linux, one exception: where no keyring is reachable at all (SSH to a server) the console
  face keeps the key in `session.json`, mode 0600 in a 0700 directory, written atomically.
  The desktop face never writes the key to a file, and sign-out clears both places.
- Read-only: the widget only reads usage; it never changes anything in the account.
- Network: `claude.ai` for usage, plus `api.github.com` only when the user clicks
  "Check for updates". That one request sends the honest user agent and no cookies or
  account data, never runs in the background, and never downloads or installs anything.
  Only a release page under the project's own repository is ever offered as a link.
- Refresh interval floor of 30 s.

## Testing

- `cargo test --workspace` runs the core tests (parsing, formatting, view, settings,
  fetcher, controller, menu, layout and palettes, About text, update check with a fake
  HTTP backend, geometry, cookies, instance lock) plus platform tests
  (DPAPI round-trip and text-fits-columns with GDI on Windows; Keychain round-trip and
  text-fits-columns with AppKit on macOS; on Linux the store, console rendering and
  terminal restore, and a GTK test that runs the desktop face under Xvfb, so run it as
  `xvfb-run -a cargo test --workspace` with `xwininfo` from `x11-utils` installed).
- CI on macOS also launches the debug app with demo data, takes screenshots of the widget
  and of the sign-in window, checks that a second copy exits, that quitting finishes
  within 5 s (also with the sign-in window open), and, for releases, that memory doesn't
  grow over 10 minutes.

## CI and releases

`.github/workflows/build.yml`:

- **windows** (every push): test, build `ClaudeUsageWidget.exe`, upload it.
- **macos** (when `core/`, `macos/`, Cargo files or the workflow change, on `v*` tags, or
  by hand): test, smoke check, build, bundle, sign, zip. On tags and manual runs also: a
  universal (Apple Silicon + Intel) binary and the leak check.
- **linux** (every push, Ubuntu 22.04): test under Xvfb, release build, a check that the
  console binary does not link GTK, smoke runs of both faces with demo data, then
  `scripts/linux-package.sh`, and `scripts/test-install.sh` (install, upgrade and uninstall
  from the tarball), and upload of `ClaudeUsageWidget-linux-x86_64.tar.gz`. Before the
  tests, shellcheck runs on `install.sh` and the scripts.
- **release** (on `v*` tags): publishes `ClaudeUsageWidget.exe`,
  `ClaudeUsageWidget-mac.zip` and `ClaudeUsageWidget-linux-x86_64.tar.gz` as a GitHub
  Release.

To cut a release:

1. Set the same `version` in all five crates (`core`, `windows`, `macos`, `linux`,
   `linux-gui` `Cargo.toml`) and build once so `Cargo.lock` follows. Every app's About
   box and `--version` read `CARGO_PKG_VERSION`, and the update check compares it with the
   latest release tag, so a stale crate version shows the old number and offers a
   pointless "update".
2. In `CHANGELOG.md`, turn `[Unreleased]` into `[X.Y.Z] - <date>` above a new empty
   `[Unreleased]`, and add the compare links at the bottom. Write the release page's text in
   `docs/releases/vX.Y.Z.md`, with full URLs, because relative links don't work there.
3. Push to `main` and wait for CI to pass, then push an annotated tag `vX.Y.Z` on that
   commit. The tag's run builds everything again and the **release** job publishes it.
4. The job publishes without a description, so add it:
   `gh release edit vX.Y.Z --notes-file docs/releases/vX.Y.Z.md`.

The icons are generated files: after changing `assets/images/icon.svg`, run
`scripts/make-icons.sh` (needs `resvg` from `cargo install resvg`, and Python 3 Pillow)
and commit its output. The README screenshots in `docs/` are 276 px wide, the widget on a
black 12 px margin; the Linux one was taken from the debug `--demo` build under Xvfb.
