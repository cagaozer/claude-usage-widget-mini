# Claude Usage Widget for Linux Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Linux version of the widget with two faces: the floating desktop panel (GTK3) and a compact console box (ratatui), sharing one sign-in.

**Architecture:** Two new workspace crates. `linux/` (`claude_usage_widget_linux`) is a library plus the console binary `claude-usage-widget`: paths, face selection, session storage, the console face and the launcher. It never depends on GTK. `linux-gui/` (`claude_usage_widget_linux_gui`) is the desktop binary `claude-usage-widget-gui`; it depends on `linux/`'s library and on GTK3/WebKitGTK. All app logic stays in `usage_core` (Controller, view, menu model, layout, settings, geometry). Two crates instead of the spec's "cargo feature" is a builder's call with the same purpose: the console binary can never link GTK.

**Tech Stack:** Rust 2021; ratatui 0.29 + crossterm 0.28; gtk 0.18 (GTK3), webkit2gtk 2.0 (WebKitGTK 4.1), soup3, pangocairo; dbus-secret-service 4 (feature `crypto-rust`); signal-hook; nix (setsid/exec) or std `CommandExt::exec`.

**Spec:** `docs/superpowers/specs/2026-12-10-linux-widget-design.md`

## Global Constraints

- Platform crates compile to an empty `fn main() {}` on other OSes: every module and dependency is under `#[cfg(target_os = "linux")]` / `[target.'cfg(target_os = "linux")'.dependencies]`, so `cargo test --workspace` keeps passing on Windows and macOS.
- Shared copy, colors, thresholds, sizes come only from `usage_core::{view, layout, format}`. The one console-only text: signed-out message `"Signed out — press s to sign in"`.
- Never log or print the session key; never echo it while typing.
- HTTP only through core's `HttpSource` (honest user agent). Refresh floor 30 s (core enforces).
- Config dir: `$XDG_CONFIG_HOME/claude-usage-widget` (fallback `~/.config/claude-usage-widget`), mode 0700. Desktop settings: `settings.json` there; console settings: `tui/settings.json`.
- Session file (only when no Secret Service is reachable): `session.json`, mode 0600, atomic write. Keyring item label `Claude Usage Widget`, attributes `service=ClaudeUsageWidget`, `account=claude.ai`.
- Desktop face: never writes the key to a file.
- Console face restores the terminal on every exit path (quit, Ctrl+C, SIGTERM, SIGHUP, panic).
- Binaries: `claude-usage-widget` (console + launcher), `claude-usage-widget-gui` (desktop). Release asset `ClaudeUsageWidget-linux-x86_64.tar.gz`, built on `ubuntu-22.04`.
- Commits authored as the repo's configured user (`cagaozer`), no AI trailers.

## Review Focus

1. **SSH connection drops (SIGHUP) or a panic while the console face runs** → terminal restored, process exits. Test in Task 5.
2. **Tiny pane (e.g. 20×3) or resize smaller than the box** → compact/clipped drawing, never a panic or garbage. Test in Task 4.
3. **Pasted cookie with extra text** (spaces/newline, surrounding quotes, a `sessionKey=` prefix, a whole `Cookie:` header) → normalized to the bare value; empty → rejected. Test in Task 6.
4. **Desktop keyring locked and the user dismisses the unlock dialog** → session not saved anywhere (no file fallback), widget shows Signed out. Test in Task 2.
5. **No `HOME`/unwritable config dir** → widget still runs (settings not persisted), no panic. Test in Task 1.

---

### Task 0: Linux build environment in WSL (no commit)

- [ ] **Step 1:** In WSL Ubuntu: `sudo apt-get install -y build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev xvfb tmux` (needs the user's sudo password: ask them to run it with `! wsl -d Ubuntu -- sudo apt-get install ...` if non-interactive sudo fails).
- [ ] **Step 2:** Install Rust in WSL: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`.
- [ ] **Step 3:** Use a Linux-side target dir to keep OneDrive clean and builds fast: run all WSL cargo commands as `wsl -d Ubuntu -- bash -lc 'cd /mnt/c/users/cagao/OneDrive/Documents/claude.ai/claude_usage_widget && CARGO_TARGET_DIR=~/cuw-target cargo …'`. Below, `wcargo …` means exactly that.
- [ ] **Step 4:** Verify: `wcargo test -p usage_core` → all core tests pass on Linux.

### Task 1: Crate scaffold, paths, face selection

**Files:**
- Create: `linux/Cargo.toml`, `linux/src/lib.rs`, `linux/src/main.rs`, `linux/src/paths.rs`, `linux/src/face.rs`
- Modify: `Cargo.toml` (workspace members add `"linux"`), `core/src/settings.rs` doc comment (mention Linux path)

**Interfaces:**
- Produces: `paths::config_dir() -> Option<PathBuf>` (created, 0700; `None` if it can't be determined/created); `paths::tui_dir() -> Option<PathBuf>` (= `config_dir/tui`).
- Produces: `face::Face { Console, Desktop, NoDisplay }`; `face::Env { display: bool, gui_binary: bool, tty: bool }`; `face::Flags { tui: bool, gui: bool }`; `face::choose(flags: Flags, env: Env) -> Face`; `face::parse_args(args: &[String]) -> Result<Args, String>` where `Args { flags: Flags, demo: bool, sign_in: bool, sign_out: bool, quit_after: Option<f64>, help: bool, version: bool }` (`demo`/`quit_after` accepted only in debug builds).

- [ ] **Step 1: Write failing tests** in `linux/src/face.rs`:
  - `terminal_gets_console_even_with_display`: `choose(Flags::default(), Env{display:true,gui_binary:true,tty:true}) == Face::Console`
  - `menu_launch_gets_desktop`: `Env{display:true,gui_binary:true,tty:false}` → `Desktop`
  - `flags_win`: `tui:true` + `tty:false,display:true` → `Console`; `gui:true` + `tty:true,display:true,gui_binary:true` → `Desktop`; `gui:true` + `display:false` → `NoDisplay`; `gui:true` + `gui_binary:false` → `NoDisplay`
  - `nothing_to_show_in`: `Env{display:false,gui_binary:true,tty:false}` → `NoDisplay`
  - `parse_args` cases: `["--tui"]`, `["--gui"]`, `["--sign-in"]`, `["--bogus"]` → `Err` containing `"--bogus"`.
  In `paths.rs`: `config_dir_under_xdg_is_private` (set `XDG_CONFIG_HOME` to a tempdir via a helper that takes the base path explicitly: `paths::config_dir_in(base: &Path) -> Option<PathBuf>`; assert mode `0o700`); `unwritable_base_gives_none` (base = a file, not a dir → `None`).
- [ ] **Step 2:** `wcargo test -p claude_usage_widget_linux` → fails to compile (no items).
- [ ] **Step 3: Implement.** `Cargo.toml`: lib `claude_usage_widget_linux`, bin `claude-usage-widget` → `src/main.rs`; linux-only deps: `usage_core`, `chrono`, `serde`, `serde_json`; dev-dep `tempfile`. `main.rs` for now: parse args, print `--help`/`--version` (`env!("CARGO_PKG_VERSION")`), compute `Env` (`DISPLAY`/`WAYLAND_DISPLAY` non-empty; `claude-usage-widget-gui` next to `current_exe()` or on `PATH`; `isatty(0) && isatty(1)` via `std::io::IsTerminal`) and print the chosen face (replaced in Tasks 5 and 10). `NoDisplay` → stderr `"claude-usage-widget: no terminal or display to show the widget in (try --tui in a terminal)"`, exit 2.
- [ ] **Step 4:** `wcargo test -p claude_usage_widget_linux` → pass. On Windows: `cargo test --workspace` → pass (empty main).
- [ ] **Step 5:** Commit `feat(linux): crate scaffold, config paths and face selection`.

### Task 2: Session store (keyring or private file, newer wins)

**Files:**
- Create: `linux/src/store.rs`
- Modify: `core/src/session.rs:24-25` doc comment → "Implementations keep the key in the OS credential store or encrypted; where no secure store exists (Linux servers), a file readable only by the user is acceptable."

**Interfaces:**
- Produces: `store::Stored { session_key: String, last_active_org: Option<String>, saved_at: DateTime<Utc> }` (serde JSON; `Debug` redacts the key).
- Produces: `trait SecretBackend { fn get(&self) -> Result<Option<String>, SecretError>; fn set(&self, json: &str) -> Result<(), SecretError>; fn delete(&self) -> Result<(), SecretError>; }` with `enum SecretError { Unavailable, Denied, Other(String) }` (`Unavailable` = no Secret Service on the bus; `Denied` = locked and unlock refused/dismissed).
- Produces: `store::LinuxStore<B: SecretBackend> { backend: B, dir: Option<PathBuf> }` implementing `usage_core::session::SessionStore`, plus `LinuxStore::new_default() -> LinuxStore<DbusSecret>` (Task 3 supplies `DbusSecret`).

- [ ] **Step 1: Write failing tests** with a `FakeSecret` (RefCell slot + configurable error):
  - `keyring_used_when_available`: save → backend holds JSON, no `session.json` exists; load returns the session.
  - `file_used_when_no_keyring`: backend `Unavailable` → save writes `session.json`, mode `0o600`; load returns it.
  - `locked_and_dismissed_saves_nowhere`: backend `Denied` on `set` → `save` returns `Err`, `session.json` does not exist. (Review Focus 4)
  - `newer_copy_wins`: keyring has key A saved at t1, file has key B saved at t2 > t1 → load gives B; and the reverse.
  - `keyring_save_removes_stale_file`.
  - `clear_clears_both` (and is fine when both are missing).
  - `garbage_file_is_ignored` (file contains `not json` → load falls back to keyring/None, no panic).
  - `debug_never_shows_key`: `format!("{:?}", stored)` lacks the key.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement. File write: write `session.json.tmp` with `OpenOptions::mode(0o600)`, then rename. `save` with `Unavailable` → file; with `Denied`/`Other` → return the error (never file). `load`: read both, pick max `saved_at`.
- [ ] **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `feat(linux): session store — keyring, or a private file on servers; newer copy wins`.

### Task 3: Secret Service backend

**Files:** Create `linux/src/secret.rs`. Modify `linux/Cargo.toml` (`dbus-secret-service = { version = "4", features = ["crypto-rust"] }`).

**Interfaces:**
- Consumes: `SecretBackend`, `SecretError` (Task 2).
- Produces: `secret::DbusSecret` (unit struct) implementing `SecretBackend`.

- [ ] **Step 1:** Write `#[ignore]` integration test `round_trip_on_session_bus` (set → get → delete → get is None). It needs a session bus with a keyring; run it manually in Step 4.
- [ ] **Step 2:** Implement: connect with `EncryptionType::Dh`; connection failure / no `org.freedesktop.secrets` service → `Unavailable`. Use the default collection; if locked call `unlock()` (shows the desktop prompt); still locked or prompt dismissed → `Denied`. Search by the two attributes; `set` replaces (`create_item(..., replace=true)`), label `Claude Usage Widget`, content type `application/json`.
- [ ] **Step 3:** `wcargo test -p claude_usage_widget_linux` → non-ignored tests pass.
- [ ] **Step 4:** Manual check in WSL: `wsl -d Ubuntu -- bash -lc 'dbus-run-session -- bash -c "echo pw | gnome-keyring-daemon --unlock --components=secrets >/dev/null; CARGO_TARGET_DIR=~/cuw-target cargo test -p claude_usage_widget_linux -- --ignored"'` (install `gnome-keyring` first if missing) → passes. Without a bus (`env -u DBUS_SESSION_BUS_ADDRESS`) a quick `get` returns `Unavailable` (add as a non-ignored test `no_bus_is_unavailable` that clears the env var for a child process or calls the connect helper with an invalid address).
- [ ] **Step 5:** Commit `feat(linux): Secret Service backend for the session`.

### Task 4: Console rendering and placement (pure)

**Files:** Create `linux/src/tui/mod.rs` (declares submodules), `linux/src/tui/render.rs`, `linux/src/tui/place.rs`. Modify `linux/Cargo.toml` (`ratatui = "0.29"`, `crossterm = "0.28"`).

**Interfaces:**
- Consumes: `usage_core::view::{ViewModel, Row, Status, MSG_SIGNED_OUT}`, `usage_core::layout::{level_color, TEXT, DIM, BG}`.
- Produces: `render::BOX_W: u16 = 44`; `render::MIN_W: u16 = 24` (below: no countdown column); `render::box_height(v: &ViewModel) -> u16` (= rows + note + 2 borders; messages: 2 lines + borders); `render::Glyphs { unicode: bool }` with `Glyphs::detect()` (UTF-8 if `LC_ALL`/`LC_CTYPE`/`LANG` contains `UTF-8`/`utf8`, case-insensitive); `render::draw(f: &mut ratatui::Frame, area: Rect, v: &ViewModel, g: Glyphs)`; `render::close_cell(area: Rect) -> (u16, u16)` (position of ✕ in the top border).
- Produces: `place::Spot { x: u16, y: u16 }`; `place::place(term: (u16, u16), size: (u16, u16), saved: Option<Spot>) -> Rect` (box fills the terminal when the terminal is within 4 columns/1 row of the box size; else at `saved` clamped inside, default top-right); `place::nudge(spot, dx: i16, dy: i16, term, size) -> Spot` (clamped).

- [ ] **Step 1: Write failing tests** with `ratatui::backend::TestBackend`:
  - `rows_render`: Data view with Session 39 % / "1h 52m", Weekly 48 % → buffer lines contain `"Session"`, `"39%"`, `"1h 52m"`, `"Weekly"`, `"48%"`; the title `"Claude usage"`; `"✕"`.
  - `bar_colors_follow_levels`: cells of a 39 % bar have fg `Color::Rgb(0x5C,0xB8,0x5C)`; a 92 % bar uses `RED`; stale view uses `DIM` and shows `"Offline — retrying"`.
  - `signed_out_says_press_s`: `ViewModel::Message(MSG_SIGNED_OUT)` renders `"Signed out — press s to sign in"`; other messages render verbatim (`"Loading…"`).
  - `ascii_fallback`: `Glyphs{unicode:false}` → no char outside ASCII in the buffer; bars use `#`/`-`.
  - `tiny_terminal_no_panic`: draw into 20×3 and 10×1 and 0×0 areas → no panic (Review Focus 2); at width 30 the countdown column is omitted.
  - `place_*`: terminal 44×4 → fills `(0,0,44,4)`; terminal 120×40, no saved spot → `x = 120-44`, `y = 0`; saved spot (200,200) → clamped to bottom-right; `nudge` cannot leave the terminal.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement. Column layout inside the box (width 44, inner 42): label 9, gap 1, bar 14, gap 1, percent 4 right-aligned, gap 2, countdown 8; narrower boxes shrink the bar first (min 4) then drop the countdown. Bars: `█` filled / `░` track (ASCII `#`/`-`), filled cells = `round(fill * bar_w)`. Borders rounded (`╭╮╰╯`) or ASCII (`+-|`). Colors: `Color::Rgb` from `layout`; leave 256/16-color mapping to crossterm's terminal (it downsamples when `COLORTERM` lacks truecolor — verify by eye in Task 12).
- [ ] **Step 4:** Run → pass.
- [ ] **Step 5:** Commit `feat(linux): console box rendering and placement`.

### Task 5: Console face — event loop, keys, mouse, menu, terminal safety

**Files:** Create `linux/src/tui/app.rs`, `linux/src/tui/menu.rs`, `linux/src/tui/term.rs`. Modify `linux/src/main.rs` (run console face), `linux/Cargo.toml` (`signal-hook = "0.3"`).

**Interfaces:**
- Consumes: Tasks 1, 2, 4; `usage_core::controller::{Controller, Effect}`, `usage_core::menu::{build_menu, menu_action, Action, MenuEntry, ID_OPACITY}`, `usage_core::settings::{Settings, OPACITY_CHOICES}`, `usage_core::instance` (not used: console instances are unlimited).
- Produces: `term::TerminalGuard::enter() -> io::Result<TerminalGuard>` (raw mode, alternate screen, mouse capture, hide cursor; `Drop` undoes all); `term::install_panic_hook()` (restores, then runs the previous hook); `term::restore()` (idempotent, used by guard, hook and signal path).
- Produces: `tui::menu::ConsoleMenu { entries: Vec<ConsoleItem>, selected: usize, snap: MenuSnapshot }`, `ConsoleMenu::from_core(entries: Vec<MenuEntry>, snap: MenuSnapshot) -> ConsoleMenu` (flattens submenus into indented items with a header line, drops the Opacity submenu, skips separators/disabled items in navigation), `up()`, `down()`, `chosen(&self) -> Action`.
- Produces: `tui::app::run(store: Box<dyn SessionStore>, opts: RunOpts) -> ExitCode` with `RunOpts { demo: bool, quit_after: Option<f64> }`.

- [ ] **Step 1: Write failing tests:**
  - `menu_drops_opacity`: `ConsoleMenu::from_core(build_menu(&ctl))` has no item with id in `ID_OPACITY..ID_OPACITY+4` and no line "Opacity".
  - `menu_navigation_skips_headers`: `down()` from the last item wraps; header lines are never selected; `chosen()` on "Refresh every ▸ 2 min" item returns `Action::Interval(120)`.
  - `restore_is_idempotent`: `term::restore()` twice on a non-tty returns Ok (uses a writer parameter: implement `restore_to(w: &mut impl Write)` and test it writes the leave-alternate-screen, disable-mouse and show-cursor sequences `\x1b[?1049l`, `\x1b[?1000l` (or crossterm's `DisableMouseCapture` set), `\x1b[?25h`).
  - Integration (Linux, uses `script` to provide a pty), `#[test] fn sighup_restores_terminal()`: spawn `script -qfec "<console bin> --demo" /dev/null` (debug build path from `env!("CARGO_BIN_EXE_claude-usage-widget")`), wait 1 s, send SIGHUP to the child, assert it exits within 2 s and its output ends with the show-cursor + leave-alternate-screen sequences. (Review Focus 1)
  - `panic_restores_terminal`: same harness with a debug-only `--panic-after 0.5` flag → output contains the restore sequences before the panic message.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement `app::run`: `Settings::load(tui_dir)`; `Controller::new(tui_dir, settings, store, sink)` where `sink` sends `(gen, Event)` on an `mpsc::Sender`; start like the other platforms (`start_with_session` if `store.load()`, else state SignedOut; `--demo` → `DemoSource`). Loop: `crossterm::event::poll(250 ms)`; drain the channel into `handle_posted`; redraw on any event, on `Resize`, and when the minute changes. Keys: `q`/Esc → quit (`prepare_quit`); `r` → `Action::Refresh`; `s` → sign-in flow (Task 6; until then a no-op); `m` or right click → open `ConsoleMenu` overlay (Enter applies via `ctl.apply`, `SignIn` → sign-in flow, `Quit` → quit, Esc closes); arrows/`hjkl` move the box (`place::nudge`) and save `settings.pos` as the spot; mouse: left-down on the top border then drag moves the box, left-up on `close_cell` quits. Signals: `signal_hook::flag` for SIGTERM/SIGINT/SIGHUP → checked each loop turn → quit. `Effect::Opacity` ignored; `SignInCleanup` no-op. Console instances take no single-instance lock.
- [ ] **Step 4:** `wcargo test -p claude_usage_widget_linux` → pass. Manual: `wcargo run -p claude_usage_widget_linux -- --tui --demo` in Windows Terminal's WSL tab: box shows, moves with arrows and mouse, menu works, `q` leaves a clean prompt.
- [ ] **Step 5:** Commit `feat(linux): console face — live box, menu, moving, clean terminal on exit`.

### Task 6: Console sign-in (paste) and --sign-in / --sign-out

**Files:** Create `linux/src/tui/signin.rs`. Modify `linux/src/tui/app.rs`, `linux/src/main.rs`.

**Interfaces:**
- Produces: `signin::normalize(input: &str) -> Option<String>` (Review Focus 3); `signin::check(key: &str, src: &mut dyn UsageSource) -> Result<(), String>` (calls `list_orgs`; `Auth` → `"That key wasn't accepted — copy it again"`; `Network`/`Blocked` → `"Couldn't reach claude.ai — check your connection"`); `signin::run_screen(term: &mut Terminal<…>) -> Option<Session>` (hidden input, Enter submits, Esc cancels).

- [ ] **Step 1: Write failing tests:**
  - `normalize`: `"  sk-ant-sid01-abc\n"` → `"sk-ant-sid01-abc"`; `"\"sk-ant-sid01-abc\""` → bare; `"sessionKey=sk-ant-sid01-abc"` → bare; `"Cookie: a=1; sessionKey=sk-ant-sid01-abc; b=2"` → bare; `""`, `"   "`, `"sessionKey="` → `None`.
  - `check_maps_errors`: with a fake `UsageSource` returning `Err(FetchError::Auth)` → the wrong-key message; `Network` → the connection message; `Ok(vec![org])` → `Ok(())`.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement. Screen text (exact):
  ```
  Sign in to Claude
  1. In a browser where you're signed in, open claude.ai
  2. Open Developer tools → Application (Chrome) or Storage (Firefox) → Cookies → https://claude.ai
  3. Copy the value of "sessionKey" and paste it here, then press Enter.
  Key: ••••••••
  Esc to cancel
  ```
  Bracketed paste enabled during this screen. On success: `ctl.signed_in(Session { session_key, last_active_org: None })` (which saves via the store). `--sign-in` runs the screen then continues into the box; `--sign-out` clears the store, prints `"Signed out."` and exits 0.
- [ ] **Step 4:** Run tests → pass. Manual: paste a real key in WSL; numbers appear; restart → no prompt (file store, since WSL has no keyring).
- [ ] **Step 5:** Commit `feat(linux): console sign-in by pasting the session cookie`.

### Task 7: Desktop face — window, drawing, dragging, position

**Files:**
- Create: `linux-gui/Cargo.toml`, `linux-gui/src/main.rs`, `linux-gui/src/app.rs`, `linux-gui/src/window.rs`, `linux-gui/src/draw.rs`
- Modify: `Cargo.toml` (members add `"linux-gui"`)

**Interfaces:**
- Consumes: `claude_usage_widget_linux::{paths, store::LinuxStore, face}`; core Controller/view/layout/geometry/settings/instance.
- Produces: `draw::paint(cr: &cairo::Context, v: &ViewModel, layout: &pango::Layout fonts…)` mirroring `windows/src/widget.rs::paint` with the same shared constants; `draw::FONT: &str = "Ubuntu, Cantarell, Sans 9"` (12 px at 96 DPI = 9 pt); `app::run(start: StartMode, opts: RunOpts) -> ExitCode` with `StartMode { NeedSignIn, Session(Session), Demo }`; thread-local `APP` (controller + widgets), borrowed briefly, never across nested loops (menu popup, drag).

- [ ] **Step 1: Write failing tests** (`linux-gui`, need a display: run under `xvfb-run`):
  - `columns_fit_longest_strings`: Pango-measure `"Session"`, `"Weekly"`, `"Opus wk"`, `"Sonnet wk"` (bold) ≤ `COL_LABEL` width; `"resetting…"`, `"23h 59m"`, `"6d 23h"` ≤ `COL_REMAIN`; `"100%"`, `"130%"` ≤ `COL_PCT` (same as `windows/src/widget.rs` test).
  - `paint_smoke`: paint a Data view into a `cairo::ImageSurface` of `W × content_height` → pixel at a filled bar's centre has the GREEN level color (±2 per channel), background pixel equals `BG`.
- [ ] **Step 2:** `wsl … xvfb-run -a env CARGO_TARGET_DIR=~/cuw-target cargo test -p claude_usage_widget_linux_gui` → fails.
- [ ] **Step 3:** Implement. `main.rs`: single-instance `usage_core::instance::lock_single_instance(config_dir)` (second launch exits 0); if `WAYLAND_DISPLAY` and `DISPLAY` both set → `gdk::set_allowed_backends("x11")` before `gtk::init()`; pure-Wayland → print once to stderr `"claude-usage-widget: Wayland without XWayland — the widget can't stay on top or keep its position"`. Window per spec (undecorated, skip taskbar/pager, keep-above, stick, type hint Utility, `accept_focus(false)`, `focus_on_map(false)`, RGBA visual, app-paintable, `set_opacity(pct/100)`), `DrawingArea` → `draw::paint`, rounded corners radius 8 like macOS. Left press outside ✕ → `begin_move_drag`; release on ✕ → quit; left release while SignedOut → sign-in (Task 9; no-op until then). Position: load `settings.pos`, clamp with `geometry::clamp_to_work_areas` over `gdk::Display::monitor(i).workarea()`; default `geometry::default_position`; save on `configure-event` debounced 500 ms via `glib::timeout_add_local_once`. Fetch events: sink posts `(gen, Event)` with `glib::MainContext::default().invoke(move || APP.with(...handle_posted...))`. Countdown: `glib::timeout_add_seconds_local(60, …)` queues a redraw. Effects: `Relayout` → `set_size_request`/`resize` to `W × content_height` + `queue_draw`; `Opacity` → `set_opacity`. Debug `--demo` and `--quit-after <secs>`.
- [ ] **Step 4:** Tests pass under xvfb. Manual in WSLg: `wcargo run -p claude_usage_widget_linux_gui -- --demo` → panel appears top-right, draggable, stays above a maximized window, position restored after restart.
- [ ] **Step 5:** Commit `feat(linux): desktop face — floating GTK panel`.

### Task 8: Desktop face — menu, quit, signals, monitor changes

**Files:** Create `linux-gui/src/menu.rs`. Modify `linux-gui/src/app.rs`, `linux-gui/src/window.rs`.

**Interfaces:**
- Produces: `menu::popup(at: &gdk::EventButton)` building a `gtk::Menu` from `build_menu`, check items for `checked`, insensitive for `!enabled`, submenus; activation → `menu_action(id, &snap)` → `Quit` → quit, `SignIn` → sign-in, else `ctl.apply` + effects.
- Produces: `app::quit()` (idempotent: `prepare_quit`, destroy windows, `gtk::main_quit`).

- [ ] **Step 1: Write failing test** `quit_is_fast_with_stalled_request` (xvfb): start the app in-process with a source that sleeps 10 s, call `app::quit()` → returns and the main loop ends within 1 s. And a CI-style smoke (test spawns the debug binary with `--demo --quit-after 2` under the test's display) → exits 0 within 5 s.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement the menu, `glib::unix_signal_add_local(SIGTERM|SIGINT, quit)`, and `screen.connect_monitors_changed` → re-clamp position (don't save it), same rule as Windows `keep_on_screen`.
- [ ] **Step 4:** Tests pass. Manual in WSLg: right-click menu, opacity changes, interval persists, Quit and ✕ exit.
- [ ] **Step 5:** Commit `feat(linux): desktop menu, quitting and monitor changes`.

### Task 9: Desktop sign-in with WebKitGTK

**Files:** Create `linux-gui/src/signin.rs`. Modify `linux-gui/src/app.rs`, `linux-gui/Cargo.toml` (`webkit2gtk = { version = "2", features = ["v2_40"] }`, `soup3`).

**Interfaces:**
- Consumes: `usage_core::session::{session_from_cookies, SIGN_IN_HINT}`.
- Produces: `signin::open(on_done: Box<dyn FnOnce(Option<Session>)>)`; `signin::present()` (bring to front if open); `signin::is_open() -> bool`.

- [ ] **Step 1: Write failing test** `cookies_to_session` for the adapter `signin::session_from_soup(cookies: &[soup3::Cookie]) -> Option<Session>` (build cookies with `soup3::Cookie::new(name, value, domain, "/", -1)`): a `sessionKey` on `.claude.ai` → Some; on `accounts.google.com` → None.
- [ ] **Step 2:** Run → fails.
- [ ] **Step 3:** Implement per spec: window "Sign in to Claude" 480×720 centred, hint label (`SIGN_IN_HINT`) above the WebView; `WebContext::new_ephemeral()`; `create` signal → related WebView in one pop-up window (`ready-to-show` shows it, `close` destroys it); poll `cookie_manager().cookies("https://claude.ai", …)` every 1 s with a guard against overlapping polls; on a session → tear down both windows, `on_done(Some(s))` → `ctl.signed_in(s)`; window closed → `on_done(None)` → state SignedOut. Clicking the widget while open → `present()`. Debug `--signin-smoke` opens it without touching the store (like macOS).
- [ ] **Step 4:** Test passes. Manual in WSLg: sign in with email code and with Google; widget shows numbers; restart signs in silently (keyring in a desktop session, or file under WSL if no keyring — acceptable in WSL only).
- [ ] **Step 5:** Commit `feat(linux): desktop sign-in with WebKitGTK`.

### Task 10: Launcher, packaging

**Files:** Modify `linux/src/main.rs`. Create `packaging/linux/claude-usage-widget.desktop`, `packaging/linux/claude-usage-widget.png` (256×256 from the existing app icon artwork used by Windows/macOS), `packaging/linux/INSTALL.txt`, `scripts/linux-package.sh`.

**Interfaces:**
- Consumes: `face::choose`.
- Produces: tarball `ClaudeUsageWidget-linux-x86_64.tar.gz` with `claude-usage-widget`, `claude-usage-widget-gui`, the `.desktop` file, the icon, `INSTALL.txt`, `LICENSE`.

- [ ] **Step 1: Write failing tests** (integration, spawn the debug binary): `gui_flag_without_display_explains` (`env -u DISPLAY -u WAYLAND_DISPLAY <bin> --gui` → exit 2, stderr mentions `display`); `no_tty_no_display_explains` (stdin/stdout not a tty, no display → exit 2).
- [ ] **Step 2:** Run → fails (or passes partially from Task 1; make both pass).
- [ ] **Step 3:** Implement: `Face::Desktop` → if started from a terminal with `--gui`, `setsid()` in a `pre_exec` and spawn the GUI with stdio to `/dev/null`, then exit 0 (so closing the terminal doesn't kill it); otherwise `exec` the GUI binary (`CommandExt::exec`) passing through `--demo`/`--quit-after`. `.desktop`: `Name=Claude Usage Widget`, `Exec=claude-usage-widget --gui`, `Icon=claude-usage-widget`, `Type=Application`, `Categories=Utility;`, `StartupNotify=false`. `INSTALL.txt`: copy both binaries to `~/.local/bin`, the `.desktop` to `~/.local/share/applications/` and the icon to `~/.local/share/icons/hicolor/256x256/apps/`; desktop needs `libgtk-3-0 libwebkit2gtk-4.1-0` (`sudo apt install …`); autostart = copy the `.desktop` to `~/.config/autostart/`; tmux (`tmux split-window -v -l 5 claude-usage-widget`) and zellij (`zellij run --floating -- claude-usage-widget`) examples; where the session is stored and who could read the server file. `linux-package.sh` assembles the tarball from `target/release`.
- [ ] **Step 4:** Tests pass. `ldd target/release/claude-usage-widget | grep -c gtk` → `0`.
- [ ] **Step 5:** Commit `feat(linux): launcher and release package`.

### Task 11: CI, release, docs

**Files:** Modify `.github/workflows/build.yml`, `README.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` (Unreleased → Added: Linux).

- [ ] **Step 1:** Add job `linux` on `ubuntu-22.04` (every push): apt install `libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev xvfb`; `xvfb-run -a cargo test --workspace`; `cargo build --release -p claude_usage_widget_linux -p claude_usage_widget_linux_gui`; `! ldd target/release/claude-usage-widget | grep -q libgtk`; smoke: `xvfb-run -a target/debug/claude-usage-widget-gui --demo --quit-after 3` exits 0 and `script -qfec "timeout -s HUP 3 target/debug/claude-usage-widget --tui --demo" /dev/null` exits; `scripts/linux-package.sh`; upload the tarball. Release job: `needs` includes `linux`, downloads and attaches the tarball. Add `linux/**`, `linux-gui/**` to nothing else (Windows job is unaffected; macOS paths filter unchanged).
- [ ] **Step 2:** README: Linux section (download, install, desktop vs console, tmux/zellij, sign-in over SSH, storage note), screenshots later. ARCHITECTURE: `linux` and `linux-gui` sections and layout table rows; security rules line for the server file.
- [ ] **Step 3:** Push the branch; CI green on all jobs (`gh run watch`).
- [ ] **Step 4:** Commit `ci+docs: Linux build, release asset and documentation` (before Step 3's push).

### Task 12: Hands-on test on the user's Ubuntu

- [ ] Hand the user the CI tarball (or `gh run download`) and this checklist; record results in the spec's Status and fix anything found (each fix: failing test first where possible).
  - Default (Wayland) session: panel stays above a maximized terminal for 10 min; drag; restart restores position; opacity 50 %; interval change persists; right-click menu; ✕ quits.
  - Sign in with Google and with email code; Sign out; sign in again.
  - "Ubuntu on Xorg" session: same quick pass.
  - Terminal on the desktop: `claude-usage-widget` → console box using the same sign-in; arrows/mouse move it; `q` leaves a clean prompt.
  - tmux small pane and zellij floating pane (drag the pane).
  - SSH from another machine (no display): paste sign-in; restart keeps it; `ls -l ~/.config/claude-usage-widget/session.json` shows `-rw-------`; close the SSH window mid-run → no stray process (`pgrep -a claude-usage`).
  - If the panel ever falls behind windows: add the periodic keep-above re-assert (spec "Staying on top") with a test.
