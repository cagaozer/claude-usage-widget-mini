# Claude Usage Widget for Linux — Design

Date: 2026-12-10
Status: Draft, reviewed, awaiting approval
Builds on: `2026-11-20-claude-usage-widget-design.md` (Windows) and
`2026-11-21-macos-widget-design.md` (macOS), both shipped.

## Intent and why

The widget exists so Claude Code users can see their 5-hour session and weekly usage at a
glance instead of typing `/usage`. Windows and macOS versions ship. The user wants the
same tool on Linux, and Linux users often live in a terminal, sometimes on a machine with
no desktop at all (a server over SSH). So the Linux version has two faces:

- **Desktop:** the same small floating, always-on-top panel as on Windows and macOS, same
  look and feel.
- **Console:** the same rows (label, colored bar, percent, countdown), drawn with text in
  a terminal. It should be small and sit in one part of the screen without blocking the
  user's work. Floating over other console programs is not required (it isn't possible
  in a plain terminal); the user chose to have it occupy a small pane of its own, which
  tmux or zellij can provide (zellij floating panes can even be dragged).

The user tests on their own Ubuntu installation. Development happens on Windows, with WSL
Ubuntu (WSLg for the desktop face) for building and quick checks, and GitHub Actions
(an Ubuntu 22.04 runner) for CI.

## Goals

- **Desktop face, same behavior as the other platforms:** floating, always on top, on all
  workspaces, no taskbar entry, never steals focus, draggable anywhere except ✕, position
  remembered and kept on a visible monitor (also after monitor changes); Session + Weekly
  rows (+ Opus/Sonnet weekly when present) with countdown; refresh 30 s / 60 s / 2 min /
  5 min (default 60 s, floor 30 s); opacity 100 / 85 / 70 / 50 %; right-click menu from the
  shared model (Refresh now, Refresh every ▸, Opacity ▸, Organization ▸ when >1,
  Sign out / Sign in, Quit); ✕ quits; click while signed out starts sign-in.
- **Same states, copy and colors** as Windows/macOS (all from `usage_core::view` and
  `usage_core::layout`).
- **Desktop sign-in** on the real claude.ai login page in an embedded browser (WebKitGTK),
  any method claude.ai offers, nothing written to disk by the browser.
- **Console face:** the same rows in a compact box (about 44 columns × 4–6 lines),
  usable in a small tmux/zellij pane or a terminal tab. Same menu actions from the
  keyboard (and mouse where the terminal supports it), minus opacity. Countdown updates
  every minute.
- **Console sign-in without a browser:** in a terminal on the desktop, reuse the
  desktop's saved session (same keyring). Over SSH, where the desktop keyring isn't
  reachable, the user pastes their `sessionKey` cookie once (instructions shown); it is
  saved in the private file and survives restarts.
- **Works on Ubuntu 22.04 and 24.04**, both the default GNOME Wayland session and
  "Ubuntu on Xorg", and over SSH with no display.
- **Console-only machines don't need GTK or WebKit installed** (see Packaging).
- Lightweight like the others: steady memory in the tens of MB for the desktop face,
  a few MB for the console face; no leaks; clean exit.
- CI builds and tests Linux on every push and attaches a Linux download to tagged releases.

## Non-goals

- Floating above other programs inside a plain terminal (impossible without becoming a
  terminal multiplexer). The rejected "reserve a strip at the bottom of any terminal"
  idea is recorded under Approaches.
- A one-line tmux status-bar summary (offered as option B; the user chose A only).
- Native Wayland always-on-top/positioning on GNOME (the protocol doesn't allow it; see
  Constraints). Desktop environments other than GNOME (KDE, Xfce, Sway…) should work
  through the same X11 path where available but are not tested.
- .deb/.rpm/Flatpak/Snap packages, auto-update, autostart setup (README explains a manual
  autostart entry).
- macOS/Windows changes beyond what sharing code requires.

## Anti-goals

Everything the Windows/macOS designs forbid still applies:

- Never read or reuse Claude Code's credentials.
- Never bypass bot protection: plain HTTPS with the honest `ClaudeUsageWidget/<version>`
  user agent (core's `HttpSource`); a challenge page counts as "blocked, retry later". The
  sign-in browser keeps WebKitGTK's default identity.
- Never log the session key; `Session`'s `Debug` stays redacted.
- Read-only: never changes anything in the account. Refresh floor 30 s.
- The console face must never garble the user's terminal: on exit (quit, Ctrl+C, panic,
  SIGTERM, SSH hangup) the terminal is restored (raw mode off, alternate screen left,
  mouse capture off, cursor shown).

## Constraints found during design

- **GNOME on Wayland** (Ubuntu's default) gives regular Wayland clients no way to stay on
  top or choose their position, and Mutter does not implement the layer-shell protocol.
  X11 clients running through XWayland, however, can do both: Mutter honors
  keep-above and client-set positions for X11 windows. Ubuntu ships XWayland by default.
- **GTK4 removed** window positioning and keep-above APIs; **GTK3** still has them.
  WebKitGTK for GTK3 is `webkit2gtk-4.1` (Ubuntu 22.04+).
- **Shared libraries:** a binary linked against GTK/WebKit fails to start on a machine
  without them, before `main` runs. Hence the two-binary split under Packaging.
- **Secret storage:** the desktop keyring (Secret Service over D-Bus) is usually
  unavailable or locked in an SSH session.
- **Settings sharing:** core's `Controller` writes the whole `settings.json`. A console
  instance and the desktop widget running at the same time must not overwrite each
  other's settings (e.g. the console saving a stale desktop position).

## Approaches

### Console placement (user's choice)

- **A. Compact view in a pane of its own — chosen.** The console face is a small box.
  The user gives it a small tmux pane, a zellij (floating, draggable) pane, or a terminal
  tab. Simple and reliable everywhere; outside a multiplexer it takes a whole tab.
- B. A plus a one-line summary for tmux's status bar — declined; text only.
- C. Built-in strip: the widget runs the user's shell inside itself and keeps the bottom
  lines for bars — rejected; effectively writing a small tmux, and full-screen programs
  (vim, htop, less) would garble it.

### Desktop toolkit (builder's call, recorded)

- **GTK3 + Cairo/Pango drawing + WebKitGTK 4.1 sign-in, run through XWayland on Wayland —
  chosen.** Keep-above, positioning and dragging work on both Ubuntu sessions; drawing
  maps one-to-one from the GDI/AppKit renderers; WebKitGTK gives cookie access.
- GTK4/libadwaita — rejected: no positioning or keep-above at all.
- Native Wayland layer-shell (gtk-layer-shell) — rejected: GNOME doesn't support it.
- tao/wry (Tauri's windowing) — rejected: still GTK3 underneath, but drawing text would
  need a separate rendering stack, and cookie access is less direct.
- A GNOME Shell extension (top-bar indicator) — rejected: different feel, JavaScript,
  GNOME-only, breaks with each GNOME release.

### Console toolkit (builder's call, recorded)

- **ratatui + crossterm — chosen.** Mature, handles colors, mouse, resize and
  restoration; testable with ratatui's `TestBackend`.

## Design

### Repository and binaries

New workspace member `linux/` (crate `claude_usage_widget_linux`), compiling to empty
`main`s on other OSes like `windows/` and `macos/`. It builds **two binaries**:

| Binary | Links | Does |
|---|---|---|
| `claude-usage-widget` | core, ratatui/crossterm only (no GTK) | Console face, console sign-in, and the launcher that decides which face to run |
| `claude-usage-widget-gui` | core + GTK3 + WebKitGTK | Desktop face and desktop sign-in |

GTK-dependent code lives behind a cargo feature (`gui`) so the console binary never links
GTK. The release download contains both binaries; console-only machines can use the first
one alone.

### Which face runs

`claude-usage-widget` decides (builder's call, approved with the doc):

1. `--tui` → console face. `--gui` → desktop face (error message if no display or the GUI
   binary is missing).
2. Otherwise, **if stdin and stdout are a terminal → console face**, even on a desktop.
   Typing the command in a tmux/zellij pane must give the console box, not pop up the
   floating window (panes, `ssh -X` and WSL all inherit `DISPLAY`).
3. Otherwise (started from the app menu, autostart or a file manager) → desktop face, if
   a display is available (`DISPLAY` or `WAYLAND_DISPLAY`) and `claude-usage-widget-gui`
   sits next to it or is on `PATH`. If not, exit non-zero (nothing to show it in).

When it starts the desktop face, the launcher `exec`s the GUI binary (same process; with
`--gui` from a terminal the GUI detaches itself from the terminal's session so closing
the terminal doesn't kill it). The `.desktop` entry runs `claude-usage-widget --gui`.
The rule is a pure function (flags + environment + is-a-terminal → face) with unit tests.

Other flags (both binaries where they apply): `--demo` (debug builds, fake data, like the
other platforms), `--sign-in` (console: run the paste flow now), `--sign-out`, `--help`,
`--version`.

### Files and storage

- Settings: `$XDG_CONFIG_HOME/claude-usage-widget/` (default `~/.config/...`), directory
  mode 0700. The desktop face uses `settings.json` there; the console face uses
  `tui/settings.json` (its own interval/org choice, no position/opacity), so the two never
  overwrite each other.
- Session: **one sign-in per machine, shared by both faces** (signing out, or the key
  expiring, in either face signs both out). One `SessionStore` implementation:
  1. **Secret Service** via D-Bus (GNOME Keyring / KWallet), item labeled
     "Claude Usage Widget", attributes `service=ClaudeUsageWidget, account=claude.ai`.
     If the service exists but the collection is locked, the store asks it to unlock
     (on a desktop GNOME shows its unlock dialog). On a desktop the key is **never**
     written to a plain file.
  2. **Private file**, used only when no Secret Service is reachable at all (typical
     over SSH or on a server): `session.json` in the config directory, mode 0600,
     directory 0700, written atomically. User's decision (2026-12-10): saving it this way
     is acceptable on servers; it's the same trade-off `gh` makes, and the README says
     who could read it (root, backups of the home folder).
  Each stored copy carries a `saved_at` time. `load` reads both and **the newer copy
  wins**, so a key pasted over SSH isn't shadowed by an older desktop key. `save` writes
  to the keyring when reachable, else the file. `clear` clears both.
  The doc comment on core's `SessionStore` ("never plain text") is relaxed to allow a
  user-only file where no secure store exists; Windows and macOS behavior is unchanged.
- Single instance: the desktop face takes core's `lock_single_instance` on the config
  directory (second launch exits silently). Console instances are not limited (one per
  terminal is legitimate), but each polls the API, which the README notes.
- WebKit's sign-in session is ephemeral (no profile folder to clean up).

### Desktop face (`claude-usage-widget-gui`)

- **Start:** if `WAYLAND_DISPLAY` and `DISPLAY` are both set, restrict GDK to the X11
  backend (XWayland) before `gtk::init`, so keep-above and positioning work. If only
  Wayland is available, run natively and accept that the window can't stay on top or
  restore its position (logged once to stderr; documented).
- **Window:** GTK3 toplevel, undecorated, `skip_taskbar_hint`, `skip_pager_hint`,
  `keep_above`, `stick` (all workspaces), type hint `Utility`, `accept_focus(false)`,
  `focus_on_map(false)`, RGBA visual for rounded corners, `set_opacity` for opacity
  (needs a compositor, which both Ubuntu sessions have). Size from
  `layout::content_height`; scale is handled by GTK (logical pixels = layout units).
- **Drawing:** a `DrawingArea` painting the `ViewModel` with Cairo + Pango, mirroring
  `windows/src/widget.rs::paint` and `macos/src/draw.rs`: background, ✕, rows (bold
  label, 6 px track + filled bar in level color, right-aligned percent, dim countdown),
  note line, message text with wrapping. A test measures the longest strings in the
  chosen font against the shared column widths, like the other platforms. Font: the
  desktop's UI font (Ubuntu / Cantarell) at 12 px, falling back to Sans.
- **Input:** left button press outside ✕ → `begin_move_drag`; release on ✕ → quit;
  click while signed out → sign-in; right button → `gtk::Menu` built from
  `usage_core::menu::build_menu`, action decoded with `menu_action` and its snapshot.
- **Position:** restored from settings and clamped with `geometry::clamp_to_work_areas`
  over all monitors' work areas; saved when a drag ends (debounced `configure-event`).
  Re-clamped when monitors change (`GdkScreen::monitors-changed`).
- **Staying on top:** set keep-above at map time. If testing on Ubuntu shows Mutter
  dropping it (as Windows needed `topmost.rs`), add a cheap periodic re-assert; don't
  add it pre-emptively.
- **Fetch events:** the core `Sink` sends `(gen, Event)` through a `glib` main-context
  channel to the UI thread, which calls `Controller::handle_posted` and performs effects.
- **Countdown:** a 60 s `glib` timeout queues a redraw.
- **Quit:** ✕, Quit, SIGTERM/SIGINT (via `glib::unix_signal_add`) → `prepare_quit`,
  destroy windows, leave the GTK main loop, exit within 1 s even with a stalled request.

### Desktop sign-in

- A normal (not modal, not keep-above) GTK window "Sign in to Claude", ~480×720, centered,
  with the shared `SIGN_IN_HINT` line above a `webkit2gtk::WebView` on
  `https://claude.ai/login`, using an **ephemeral** `WebsiteDataManager`.
- Pop-ups (Google/Apple/SSO): handle the WebView's `create` signal by returning a related
  WebView in a second window, at most one at a time; close it on `close`.
- Poll the cookie manager for `https://claude.ai` once a second; feed
  `(domain, name, value)` triples to `session::session_from_cookies`; on success tear
  everything down and hand the session to the controller (`signed_in`).
- Closing the window cancels (state → Signed out). Clicking the widget while sign-in is
  open brings the window to the front.
- WebKitGTK missing at runtime can't happen for the GUI binary (it wouldn't start); the
  launcher's fallback covers it.

### Console face (`claude-usage-widget`)

- **Terminal setup:** raw mode, alternate screen, mouse capture, hidden cursor; a guard
  restores everything on every exit path, plus a panic hook and SIGTERM/SIGHUP handling.
- **Box:** a bordered box titled "Claude usage", width 44 columns (shrinks to the
  terminal width down to a minimum; below that, a compact form without the countdown
  column), height = rows + note + borders. Example:

  ```
  ╭─ Claude usage ──────────────────── ✕ ╮
  │ Session  ███████░░░░░░░  39%  1h 52m │
  │ Weekly   ████████░░░░░░  48%  4d 6h  │
  ╰──────────────────────────────────────╯
  ```

  Bars use the level colors from `layout` (24-bit color when the terminal supports it,
  nearest 256/16-color otherwise). Stale data is dim with the "Offline — retrying" note.
  Messages ("Loading…", "Signed out — press s to sign in", …) use the shared copy; the
  console-specific signed-out text says "press s" instead of "click".
  Without a UTF-8 locale, bars and borders fall back to ASCII (`#`, `-`, `+`, `|`).
- **Placement:** if the terminal (pane) is about the box's size, the box fills it. If
  it's bigger, the box sits at a remembered spot (default top-right) and can be moved by
  dragging its border with the mouse or with arrow keys / `hjkl`; it's kept inside the
  terminal on resize. The spot is stored as a corner + offset in `tui/settings.json`.
- **Keys:** `q`/Esc quit, `r` refresh now, `s` sign in (paste flow), `m` or right-click
  opens the menu (same entries as the desktop minus Opacity, navigated with arrows/Enter,
  mouse clicks), `?` help line. Click on ✕ quits.
- **Loop:** one thread; `crossterm::event::poll` with a timeout, plus an `mpsc` channel
  fed by the core `Sink`; redraw on events, on resize and every 60 s.
- **Paste sign-in:** a small screen explaining: open claude.ai in a browser where you're
  signed in → Developer tools → Application/Storage → Cookies → copy the `sessionKey`
  value; paste here (input hidden). The value is trimmed and checked by fetching the
  org list once before saving; a wrong value shows an error and asks again; Esc
  cancels. The key is never echoed or logged.

### Packaging and release

- Release asset `ClaudeUsageWidget-linux-x86_64.tar.gz` containing both binaries, a
  `.desktop` file and an icon (from the existing artwork), and a short `INSTALL.txt`:
  copy to `~/.local/bin`, optional desktop entry, runtime packages for the desktop face
  (`libgtk-3-0`, `libwebkit2gtk-4.1-0`), how to autostart.
- x86_64 only for now; arm64 is a possible later addition (non-goal now).

### CI

- New `linux` job on `ubuntu-22.04` (every push): install `libgtk-3-dev`,
  `libwebkit2gtk-4.1-dev`, `xvfb`; `cargo test --workspace`; build both release binaries;
  check that `claude-usage-widget` does not link GTK (`ldd` has no `libgtk`); smoke run
  of the desktop face under Xvfb with `--demo` and a debug `--quit-after`, and of the
  console face in a pseudo-terminal with `--demo`; upload the tarball.
- The release job also publishes the Linux tarball.
- Existing Windows/macOS jobs unchanged.

### Testing

- Core tests unchanged and still passing on all three platforms.
- Linux unit tests: face selection; session store (file mode 0600, keyring-unavailable
  fallback, clear removes both — the keyring part behind an injectable trait so tests
  don't need D-Bus); console rendering with ratatui `TestBackend` (rows, colors, stale,
  messages, ASCII fallback, narrow terminal, placement and clamping); text-fits-columns
  with Pango; terminal restored after a simulated panic.
- Manual checklist on the user's Ubuntu (written into the plan): Wayland session and
  Xorg session (stays on top over a maximized terminal, drag, position kept, opacity,
  menu, sign-in with Google and email, sign out, monitor change if available); SSH with no
  display (paste sign-in, quit restores terminal); tmux small pane; zellij floating pane.

## Builder's calls made after review (for the user to check)

- A command typed in a terminal opens the console face; the desktop face starts from the
  app menu, autostart or `--gui`.
- One shared sign-in per machine; newer stored copy wins.
- Release binaries are built on an Ubuntu 22.04 runner so they run on 22.04 and 24.04.
- Linux gets the debug-only `--quit-after` used by the macOS smoke checks.

## Left to the builder

- Exact crate versions (gtk 0.18 / webkit2gtk 2.x / ratatui / crossterm / a Secret
  Service crate) and the GLib channel mechanism.
- The icon and `.desktop` details.
- The minimum terminal size and the compact layout's exact columns.
- Whether the launcher uses `exec` or spawns and waits.
