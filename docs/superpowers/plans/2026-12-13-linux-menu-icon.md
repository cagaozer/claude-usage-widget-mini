# App Icon and Linux Menu Install Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the widget a real icon on all three platforms, and let Linux users add the desktop widget to their application menu (and optionally autostart) with one installer.

**Architecture:** `scripts/make-icons.sh` renders committed icon files from `assets/images/icon.svg`. A new `desktop` module in the `linux` crate embeds the Linux icons and writes or removes the menu entry, icons and autostart entry. The launcher exposes it as `--install-menu` / `--uninstall-menu`. A new `packaging/linux/install.sh` copies the programs to `~/.local/bin`, asks the two questions and calls those flags. The GTK face sets its `WM_CLASS` and window icons from the same embedded PNGs.

**Tech Stack:** Rust (existing crates, no new dependencies), GTK 3 (`gtk` 0.19), bash, `resvg` CLI and Python 3 Pillow (only for regenerating icons), GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-13-linux-menu-icon-design.md`

## Global Constraints

- App id everywhere: `claude-usage-widget`. It is used as the desktop file name, the icon name, the `WM_CLASS` name and the class, and the `StartupWMClass`.
- Menu entry copy: `Name=Claude Usage Widget`, `Comment=See your Claude session and weekly usage limits at a glance`, `Categories=Utility;`, `Keywords=claude;usage;limits;anthropic;quota;widget;`.
- Linux icon sizes: 16, 24, 32, 48, 64, 128 and 256 px, plus scalable SVG.
- Per-user only. Never call sudo or apt. `install.sh` refuses to run as root.
- Defaults: menu **Yes**, autostart **No**, delete settings on uninstall **No**. With no terminal on stdin, the defaults apply without asking.
- Prompt copy, exact:
  - `Add Claude Usage Widget to your application menu? [Y/n] `
  - `Start Claude Usage Widget when you log in? [y/N] `
  - `Also delete your settings and saved sign-in? [y/N] `
- Missing-library hint, exact: `sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0`
- No new Rust crates. Image tools (`resvg`, Pillow) are needed only by `scripts/make-icons.sh`.
- Commits: author `cagaozer <36961237+cagaozer@users.noreply.github.com>`, with **no** `Co-Authored-By` or other AI trailers. Never commit `.superpowers/`. Do not push, tag or release without asking the user.
- New files carry the `SPDX-License-Identifier: GPL-3.0-or-later` header, as existing files do.

## Review Focus

1. **Install path with spaces or shell-special characters** (for example, a HOME of `/home/my name`). The menu entry's `Exec`/`TryExec` must still start the widget. Unit tests in Task 2; `scripts/test-install.sh` runs with a HOME containing a space (Task 5).
2. **Upgrading while the widget is running.** Replacing the programs must not fail with "Text file busy", and the user gets the restart note. Tested in `scripts/test-install.sh` (Task 5).
3. **`sudo ./install.sh`.** It must refuse instead of installing into `/root`. Tested under `unshare -r` when the system allows it (Task 5).
4. **Missing GTK/WebKit libraries.** Warn with the exact apt line, and still install the menu entry. Tested with a fake `ldd` placed first on `PATH` (Task 5).
5. **`~/.local/bin` not on `PATH`.** The menu entry still works because `Exec` is absolute, and the installer prints a note. Tested with `PATH=/usr/bin:/bin` (Task 5).

---

### Task 1: Icon artwork on all platforms

**Files:**
- Add (already in the working tree, untracked): `assets/images/icon.svg`
- Create: `scripts/make-icons.sh`
- Create (generated): `packaging/linux/icons/claude-usage-widget-{16,24,32,48,64,128,256}.png`, `packaging/linux/icons/claude-usage-widget.svg`
- Create (generated): `macos/assets/AppIcon.iconset/icon_{16x16,16x16@2x,32x32,32x32@2x,128x128,128x128@2x,256x256,256x256@2x,512x512,512x512@2x}.png`
- Regenerate: `windows/assets/icon.ico`
- Delete: `packaging/linux/claude-usage-widget.png`
- Modify: `macos/scripts/bundle.sh:18-29` (icon block)
- Modify: `scripts/linux-package.sh` (ship `icons/` instead of the single PNG)
- Modify: `packaging/linux/INSTALL.txt` (manual-install icon lines only; the full rewrite is Task 6)

**Interfaces:**
- Produces: the PNG and SVG files above at those exact paths. Task 2 `include_bytes!`s them as `../../packaging/linux/icons/claude-usage-widget-<N>.png` from `linux/src/desktop.rs`. The tarball has `icons/claude-usage-widget-<N>.png` and `icons/claude-usage-widget.svg`.

- [ ] **Step 1: Install the tools.** Run `cargo install resvg` and check that `python3 -c "import PIL"` works.
- [ ] **Step 2: Write `scripts/make-icons.sh`.** Use `set -euo pipefail`, and run it from the repo root (`cd "$(dirname "$0")/.."`). Exit with a clear message if `resvg` or Pillow is missing.
  - Render each Linux size directly from the SVG with `resvg -w N -h N`; never downscale a big PNG.
  - Copy the SVG to `packaging/linux/icons/claude-usage-widget.svg`.
  - Render the 10 macOS iconset files. `icon_SxS@2x.png` is 2S px.
  - Build `windows/assets/icon.ico` with Pillow from resvg renders at 16, 20, 24, 32, 40, 48, 64 and 256. Use a `python3 -I -c` snippet with `Image.save(..., format="ICO", sizes=[...], append_images=[...])`.
  - Run the PNGs through no other tool, so the output is reproducible.
- [ ] **Step 3: Run it and check the output.**
  - Run: `scripts/make-icons.sh && file packaging/linux/icons/*.png windows/assets/icon.ico macos/assets/AppIcon.iconset/*.png`
  - Expected: each PNG reports its exact size and is RGBA. The ico reports 8 icons. View the 16, 32 and 256 px PNGs with the Read tool to confirm the two bars are visible at 16 px.
- [ ] **Step 4: Point the builds at the new files.**
  - In `bundle.sh`, replace the `sips`/temp-dir block with `iconutil -c icns macos/assets/AppIcon.iconset -o "$APP/Contents/Resources/AppIcon.icns"`.
  - In `linux-package.sh`, drop `claude-usage-widget.png`, `mkdir "$stage/$name/icons"` and `install -m 644 "$root"/packaging/linux/icons/* "$stage/$name/icons/"`.
  - In `INSTALL.txt`, change the icon copy line to `cp icons/claude-usage-widget-48.png ~/.local/share/icons/hicolor/48x48/apps/claude-usage-widget.png`.
  - `git rm packaging/linux/claude-usage-widget.png`.
- [ ] **Step 5: Verify the package.**
  - Run: `cargo build --release -p claude_usage_widget_linux -p claude_usage_widget_linux_gui && scripts/linux-package.sh "$SCRATCH" && tar tzf "$SCRATCH"/ClaudeUsageWidget-linux-x86_64.tar.gz`
  - Expected: the listing includes `ClaudeUsageWidget-linux-x86_64/icons/claude-usage-widget-16.png` … `-256.png` and `icons/claude-usage-widget.svg`, and no top-level `.png`. The Windows build and the macOS bundle are verified by CI after the push.
- [ ] **Step 6: Commit.** Run `git add assets scripts/make-icons.sh packaging macos windows/assets/icon.ico scripts/linux-package.sh`, then commit with the message `feat: new app icon on every platform, rendered from assets/images/icon.svg`.

---

### Task 2: `desktop` module — menu entry, icons, autostart

**Files:**
- Create: `linux/src/desktop.rs` (unit tests inside, `#[cfg(test)]`)
- Modify: `linux/src/lib.rs` (`#[cfg(target_os = "linux")] pub mod desktop;`)
- Modify: `packaging/linux/claude-usage-widget.desktop` (new Comment, Keywords and StartupWMClass; `Exec=claude-usage-widget --gui` stays)

**Interfaces:**
- Consumes: the icon files from Task 1.
- Produces:
  - `pub const APP_ID: &str = "claude-usage-widget";`
  - `pub const ICON_PNGS: [(u32, &[u8]); 7]`, as `(size, bytes)` from 16 to 256, via `include_bytes!`.
  - `pub const ICON_SVG: &[u8]`
  - `pub struct Targets { pub data_home: PathBuf, pub config_home: PathBuf }`
  - `impl Targets { pub fn from_env() -> Option<Targets> }`. This reads `XDG_DATA_HOME` (default `$HOME/.local/share`) and `XDG_CONFIG_HOME` (default `$HOME/.config`). Empty values count as unset, and the result is `None` without a HOME.
  - `pub fn exec_value(launcher: &Path) -> Result<String, DesktopError>`, which returns the full `Exec=` value, e.g. `/home/u/.local/bin/claude-usage-widget --gui`.
  - `pub fn entry(launcher: &Path) -> Result<String, DesktopError>`, which returns the whole `.desktop` text.
  - `pub fn install(t: &Targets, launcher: &Path, autostart: Option<bool>) -> Result<Installed, DesktopError>`. `None` leaves autostart as it is.
  - `pub struct Installed { pub menu_entry: PathBuf, pub autostart: Option<bool> }`. Here `autostart` holds the state after the call: `Some(true)` means on, `Some(false)` means off, and `None` means left unchanged. When it is unchanged, the caller reads `autostart_path(t).exists()`.
  - `pub fn uninstall(t: &Targets) -> Result<Vec<PathBuf>, DesktopError>`, which returns the files it removed.
  - `pub fn menu_entry_path(t: &Targets) -> PathBuf` and `pub fn autostart_path(t: &Targets) -> PathBuf`
  - `pub enum DesktopError { BadPath(String), Io(PathBuf, std::io::Error) }`, with `Display`. `BadPath` means a path that is not UTF-8 or that contains a control character.

- [ ] **Step 1: Write the failing tests** in `desktop.rs`:
  - `plain_path_is_not_quoted`: `exec_value("/home/u/.local/bin/claude-usage-widget")` == `"/home/u/.local/bin/claude-usage-widget --gui"`.
  - `space_is_quoted`: `"/home/my name/.local/bin/claude-usage-widget"` → `"\"/home/my name/.local/bin/claude-usage-widget\" --gui"`.
  - `dollar_and_backslash_are_escaped_twice`: `/a$b\c` → `"/a\\$b\\\\c" --gui`. This is the value as written in the file. Inside quotes, `$` becomes `\$` and `\` becomes `\\` under the Exec rules, then every `\` is doubled under the string-value rules.
  - `percent_is_doubled`: `/a%b/claude-usage-widget` → `/a%%b/claude-usage-widget --gui`.
  - `control_characters_and_non_utf8_are_refused`: a path with `\n` gives `Err(BadPath)`, and so does `OsStr::from_bytes(b"/a\xff")`.
  - `entry_has_the_spec_keys`: `entry(..)` contains these exact lines:
    - `Name=Claude Usage Widget`
    - the Global Constraints Comment, Categories and Keywords lines
    - `Icon=claude-usage-widget`
    - `StartupWMClass=claude-usage-widget`
    - `Terminal=false`
    - `TryExec=<path, string-escaped only>`
    - `Exec=<exec_value>`
  - `shipped_desktop_file_matches_generated`: `include_str!("../../packaging/linux/claude-usage-widget.desktop")` equals `entry("/x")` with the `TryExec=` line removed and the `Exec=` line replaced by `Exec=claude-usage-widget --gui`.
  - `install_writes_entry_and_all_icons`: in a tempdir `Targets`, `install(&t, p, None)` writes the entry, the 7 `hicolor/<N>x<N>/apps/claude-usage-widget.png` files (byte-equal to `ICON_PNGS`) and `hicolor/scalable/apps/claude-usage-widget.svg`. Every file has mode 0644, and no autostart file is written.
  - `autostart_on_off_and_unchanged`: `Some(true)` writes `autostart_path` with the same content as the entry. A following `None` keeps it, and `Some(false)` removes it.
  - `reinstall_overwrites_and_leaves_no_temp_files`: installing twice with different launcher paths leaves the second Exec, and no `.tmp` files are left in any directory.
  - `uninstall_removes_everything_and_is_idempotent`: after install with autostart, `uninstall` returns 10 paths (entry, 7 PNGs, SVG, autostart) and none of them exist. A second `uninstall` returns an empty Vec and `Ok`.
  - `targets_from_env_defaults_and_ignores_empty`: test this through a helper `fn targets_from(home: Option<&OsStr>, data: Option<&OsStr>, config: Option<&OsStr>) -> Option<Targets>`. `from_env` delegates to it. This keeps the tests from touching the process environment.
- [ ] **Step 2: Run them and confirm they fail.** Run `cargo test -p claude_usage_widget_linux desktop`. Expected: compile errors, because the module doesn't exist yet.
- [ ] **Step 3: Implement `desktop.rs`.**
  - Exec quoting follows the Desktop Entry spec. Quote the path when it contains any of these: space, tab, `"`, `'`, `\`, `>`, `<`, `~`, `|`, `&`, `;`, `$`, `*`, `?`, `#`, `(`, `)` or a backtick. Inside the quotes, escape `"`, backtick, `$` and `\` with a backslash. Then double every `\` for the string type, and write `%` as `%%`.
  - `TryExec` gets only the string-type escaping (`\` → `\\`).
  - Write each file to `<name>.tmp` in its target directory with mode 0644, then `rename`. Create directories with `create_dir_all`.
  - Removing a file that doesn't exist is fine.
  - Update the shipped `.desktop` so the match test passes.
- [ ] **Step 4: Run the tests and confirm they pass.** Run `cargo test -p claude_usage_widget_linux desktop`. Expected: all pass. Then run `cargo clippy -p claude_usage_widget_linux --all-targets -- -D warnings`, which should be clean.
- [ ] **Step 5: Commit.** Use the message `feat(linux): desktop module writes the menu entry, icons and autostart entry`.

---

### Task 3: Launcher flags `--install-menu` / `--uninstall-menu`

**Files:**
- Modify: `linux/src/face.rs` (`Args`, `parse_args`, and the tests in that file)
- Modify: `linux/src/main.rs` (dispatch, help text)
- Test: `linux/tests/launcher.rs` (new tests)

**Interfaces:**
- Consumes: `desktop::{Targets, install, uninstall, Installed, DesktopError, autostart_path}` from Task 2.
- Produces:
  - The CLI, used by Task 5:
    - `claude-usage-widget --install-menu [--autostart | --no-autostart]` exits 0, or 1 on an I/O error.
    - `claude-usage-widget --uninstall-menu` exits 0, or 1 on an I/O error.
    - A usage error exits 2.
  - The `face.rs` type: `pub enum MenuAction { Install { autostart: Option<bool> }, Uninstall }` and a new field `Args.menu: Option<MenuAction>`.

- [ ] **Step 1: Write the failing tests.**
  - In `face.rs`: `--install-menu` gives `Install{autostart: None}`. Adding `--autostart` or `--no-autostart` gives `Some(true)` or `Some(false)`, and the flag order doesn't matter. `--uninstall-menu` gives `Uninstall`.
  - These are errors, where `parse_args` returns `Err` and the message names both flags:
    - `--autostart` without `--install-menu`
    - `--autostart` together with `--no-autostart`
    - `--install-menu` together with `--uninstall-menu`
    - `--install-menu` combined with `--tui`, `--gui`, `--sign-in` or `--sign-out`
  - In `launcher.rs`, using `launcher()` with an env that adds `XDG_DATA_HOME=<tmp>/data` and a HOME containing a space, three tests:
    - `install_menu_writes_entry_pointing_at_this_binary`: exit 0. The entry's `Exec=` contains the copied launcher's path, quoted. stdout contains `application menu` and the entry path.
    - `install_menu_autostart_then_uninstall`: `--install-menu --autostart` creates `<config>/autostart/claude-usage-widget.desktop`. Then `--uninstall-menu` exits 0, removes both files, and stdout contains `Removed`.
    - `install_menu_rejects_a_bad_combination`: `--install-menu --tui` exits 2 with the message on stderr.
- [ ] **Step 2: Run them and confirm they fail.** Run `cargo test -p claude_usage_widget_linux --test launcher install_menu` and `cargo test -p claude_usage_widget_linux face`. Expected: compile errors or failures.
- [ ] **Step 3: Implement.**
  - Parse in `parse_args`, and check the combinations after the loop.
  - In `main.rs`, handle `args.menu` right after `--version`, before sign-out. The launcher path is `std::env::current_exe()`, with `canonicalize` where possible. Exit 1 with a message when `Targets::from_env()` is `None`.
  - The output lines, exact:
    - `Added Claude Usage Widget to the application menu: <entry path>`
    - then one of `It will start when you log in.` or `It will not start when you log in.`, or nothing when autostart was left unchanged
    - for uninstall: `Removed <n> file(s) for the application menu and autostart.`
  - Extend the help text with: `--install-menu [--autostart|--no-autostart]  add the desktop widget to the application menu` and `--uninstall-menu  remove it (and autostart) again`.
- [ ] **Step 4: Run the tests and confirm they pass.** Run `cargo test -p claude_usage_widget_linux` and expect all tests to pass. Clippy should be clean.
- [ ] **Step 5: Commit.** Use the message `feat(linux): --install-menu and --uninstall-menu`.

---

### Task 4: Desktop face window identity and icons

**Files:**
- Modify: `linux-gui/src/main.rs` (identity before `gtk::init`, icons after it)
- Test: `linux-gui/tests/gtk.rs` (new check)

**Interfaces:**
- Consumes: `claude_usage_widget_linux::desktop::{APP_ID, ICON_PNGS}`.
- Produces: every GTK window of the desktop face has `WM_CLASS = "claude-usage-widget", "claude-usage-widget"` and an `_NET_WM_ICON`.

- [ ] **Step 1: Write the failing check in `gtk.rs`.**
  - Add `fn window_id_titled(display: &str, title: &str) -> Option<String>`, which takes the `0x…` id from the matching `xwininfo -root -tree` line.
  - In the demo-mode run, once `wait_for_widget` succeeds and `xprop` is present, run `xprop -display D -id <id> WM_CLASS _NET_WM_ICON`. Assert that the output contains `WM_CLASS(STRING) = "claude-usage-widget", "claude-usage-widget"` and `_NET_WM_ICON(CARDINAL)`. The widget's title is `Claude Usage`.
  - Missing `xprop` skips the check, except under `CI`, where it is a failure, the same way the file already treats `xwininfo`.
- [ ] **Step 2: Run it and confirm it fails.** Run `xvfb-run -a cargo test -p claude_usage_widget_linux_gui --test gtk`. Expected: FAIL on the WM_CLASS assertion, which today reads `"claude-usage-widget-gui", "Claude-usage-widget-gui"`.
- [ ] **Step 3: Implement.**
  - Before `gtk::init()`, call `gtk::glib::set_prgname(Some(APP_ID))` and `gtk::gdk::set_program_class(APP_ID)`.
  - After `gtk::init()`, build a `Vec<gdk_pixbuf::Pixbuf>` from `ICON_PNGS` with `gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(bytes))`, skipping any that fail. Then call `gtk::Window::set_default_icon_list(&list)`. That covers the widget, Sign-in and About windows without touching each one.
- [ ] **Step 4: Run it and confirm it passes.** Run `xvfb-run -a cargo test -p claude_usage_widget_linux_gui`. Expected: PASS. Clippy should be clean.
- [ ] **Step 5: Commit.** Use the message `feat(linux): desktop windows carry the app icon and the claude-usage-widget window class`.

---

### Task 5: `install.sh`, its test, and CI

**Files:**
- Create: `packaging/linux/install.sh` (mode 755)
- Create: `scripts/test-install.sh`
- Modify: `scripts/linux-package.sh` (ship `install.sh` with mode 755)
- Modify: `.github/workflows/build.yml` (linux job: shellcheck, then run the install test on the built tarball)

**Interfaces:**
- Consumes: the Task 3 CLI and the Task 1 tarball layout.
- Produces:
  - The installer: `./install.sh [--menu|--no-menu] [--autostart|--no-autostart] [--help]` and `./install.sh --uninstall [--purge|--keep-settings]`.
  - The test runner: `scripts/test-install.sh <path-to-tarball>`. It exits 0 when every check passes, or non-zero and prints the failing check.

`install.sh` behaviour (bash, `set -euo pipefail`):
1. **Refuse root.** If `id -u` is 0, print `Run this as your normal user, not with sudo: it installs only for you, in ~/.local.` and exit 1.
2. **Check flags and files.**
   - Unknown flags, or `--no-menu` together with `--autostart`, exit 2 with a usage message.
   - Both programs must sit beside the script (`dirname "$0"`). If not, exit 1.
3. **Set the folders.** `bindir="$HOME/.local/bin"`, `data="${XDG_DATA_HOME:-$HOME/.local/share}"` and `cfg="${XDG_CONFIG_HOME:-$HOME/.config}"`. Empty values count as unset.
4. **Install mode.**
   1. **Copy the programs.** For each one, `cp` it to `"$bindir/.<name>.new.$$"`, `chmod 755` it, then `mv -f` it into place. That makes the replace atomic and safe while the program runs.
   2. **Decide on the menu.** If `"$data/applications/claude-usage-widget.desktop"` exists, it's an upgrade: no questions, refresh the menu entry, and leave autostart unchanged unless a flag says otherwise. Otherwise, the menu flag wins. If there's no flag, ask when `[ -t 0 ]`; with no terminal, use yes.
   3. **Decide on autostart** the same way: flag, then the question, then no. Only ask when the menu answer is yes.
   4. **Write the menu entry.** If the menu answer is yes, run `"$bindir/claude-usage-widget" --install-menu` plus `--autostart` or `--no-autostart` when decided.
   5. **Check libraries.** If `ldd "$bindir/claude-usage-widget-gui" 2>/dev/null` lists `not found`, print the missing library names, then `The desktop widget needs these libraries. Install them with:` and the exact apt line. Don't fail.
   6. **Check PATH.** If `$bindir` isn't on `PATH`, print a note: the menu entry works anyway, but to type `claude-usage-widget` in a terminal you need to log out and back in, or add `~/.local/bin` to `PATH`.
   7. **Check whether it's running.** If a `"$cfg/claude-usage-widget/.lock"` exists and `flock -n` on it fails, print `Claude Usage Widget is running. Quit it from its menu and start it again to use the new version.`
   8. **Say how to start it.** End with how to start it: from the menu, or `claude-usage-widget --gui`.
5. **`--uninstall` mode.**
   1. **Ask about settings.** Decide whether to purge: flag, then the question, then no.
   2. **Sign out.** When purging, run `"$bindir/claude-usage-widget" --sign-out` if it exists. On failure, warn and go on.
   3. **Remove the menu files.** Run `"$bindir/claude-usage-widget" --uninstall-menu` when that program exists. Otherwise `rm -f` the 10 files from the spec's list.
   4. **Remove settings.** When purging, `rm -rf "$cfg/claude-usage-widget"`.
   5. **Remove the programs.** `rm -f` both of them.
   6. **Report.** Print what was removed. If the widget is running, add that it keeps running until you quit it.

- [ ] **Step 1: Write `scripts/test-install.sh` (the failing test).**
  - It unpacks the tarball into a temp dir. Each case runs `env -i HOME="$tmp/my home" PATH=/usr/bin:/bin` with no `XDG_*` variables and stdin `</dev/null`, and asserts its result.
  - Cases:
    1. **Fresh install.** Both programs are in `my home/.local/bin`. The menu entry `Exec=` is the quoted absolute path plus `--gui`. There are 7 PNGs and the SVG under `.local/share/icons/hicolor`, and no autostart file. The output contains the PATH note.
    2. **`--autostart`.** This creates the autostart file.
    3. **A plain re-run, which is an upgrade.** It succeeds, and the autostart file still exists.
    4. **Upgrade while the console face runs.** Start `sleep 20 | script -qfec "'$bindir/claude-usage-widget' --tui" /dev/null &`, wait 1 s, and reinstall. It succeeds, with no "Text file busy". Then kill the background job.
    5. **Missing libraries.** Put a fake `ldd` in a dir first on `PATH` that prints `libwebkit2gtk-4.1.so.0 => not found`. Install succeeds, the output contains the exact apt line, and the menu entry exists.
    6. **Bad flags.** `--no-menu --autostart` exits 2.
    7. **Interactive answers.** In a fresh HOME, run `printf '\ny\n' | script -qec "./install.sh" /dev/null`. This answers Enter to the menu question and `y` to autostart, so both files exist.
    8. **Root.** If `unshare -r true` works, `unshare -r ./install.sh` exits 1 with the sudo message. Otherwise print `skipped: root check (no user namespaces)`.
    9. **Plain uninstall.** First create `.config/claude-usage-widget/settings.json`. `--uninstall` then removes the programs, the menu entry, the icons and the autostart file, and keeps `settings.json`.
    10. **Uninstall with `--purge`** after a fresh install. The config dir is gone, even though `--sign-out` has no keyring here.
- [ ] **Step 2: Run it and confirm it fails.** Run `scripts/linux-package.sh "$SCRATCH" && scripts/test-install.sh "$SCRATCH/ClaudeUsageWidget-linux-x86_64.tar.gz"`. Expected: FAIL at case 1, because there's no `install.sh` in the tarball yet.
- [ ] **Step 3: Write `packaging/linux/install.sh`** as described above, and add it to `linux-package.sh` with `install -m 755`.
- [ ] **Step 4: Run it and confirm it passes.** Rebuild the release binaries, then `scripts/linux-package.sh "$SCRATCH" && scripts/test-install.sh "$SCRATCH/ClaudeUsageWidget-linux-x86_64.tar.gz"`. Expected: every case prints `ok`, and the exit status is 0.
- [ ] **Step 5: Add to CI.** In the linux job:
  - Before Test, add a step running `shellcheck packaging/linux/install.sh scripts/test-install.sh scripts/linux-package.sh scripts/make-icons.sh`. shellcheck is preinstalled on ubuntu-22.04.
  - After Package, add a step running `scripts/test-install.sh ClaudeUsageWidget-linux-x86_64.tar.gz`.
- [ ] **Step 6: Commit.** Use the message `feat(linux): install.sh adds the widget to the application menu, with upgrade and uninstall`.

---

### Task 6: Documentation

**Files:**
- Modify: `README.md`
  - The Linux section, lines 128–163.
  - Build from source: mention `scripts/make-icons.sh` and that it needs `resvg` and Pillow.
- Modify: `packaging/linux/INSTALL.txt` (full rewrite)
- Modify: `docs/ARCHITECTURE.md`
  - The repo map: `assets/`, `packaging/linux/icons/`, `install.sh`, `scripts/make-icons.sh`, `scripts/test-install.sh`.
  - The `linux/` section: the `desktop` module, `--install-menu` and `--uninstall-menu`.
  - The `linux-gui/` section: `WM_CLASS` and icons.
  - The CI section: shellcheck and the install test.
- Modify: `CHANGELOG.md` (Unreleased)

- [ ] **Step 1: Rewrite README's Linux section** with these subsections, in this order:
  1. **Install:** three steps — download from Releases, `tar xzf …`, `cd ClaudeUsageWidget-linux-x86_64 && ./install.sh`. Say what it asks (menu, Y default; start at login, N default) and that it needs no sudo.
  2. **Desktop libraries:** the apt line; the installer warns if they're missing.
  3. **Start it:** from the menu, or `claude-usage-widget --gui`. Explain the faces table and the first-launch sign-in, keeping the current text.
  4. **Upgrade:** download the new version and run `./install.sh` again. Your settings and sign-in are kept.
  5. **Uninstall:** `./install.sh --uninstall`, and what `--purge` does.
  6. **Installer options:** a table of the flags.
  7. **Install by hand:** a pointer to `INSTALL.txt`, plus the `--install-menu` / `--uninstall-menu` commands.
  8. **Troubleshooting:** missing libraries, `claude-usage-widget: command not found` (PATH), Wayland without XWayland, the menu entry not showing (log out and back in on some desktops).
- [ ] **Step 2: Rewrite `INSTALL.txt`** in the same order, as plain text. The "Install by hand" section keeps the copy commands and installs all icon sizes into hicolor.
- [ ] **Step 3: Update ARCHITECTURE.md and CHANGELOG.** Add Unreleased entries:
  - Added: "A new app icon on every platform".
  - Added: "Linux: `install.sh` adds the desktop widget to your application menu, and optionally to start at login. It also handles upgrades and uninstalls. Plus `--install-menu` / `--uninstall-menu`."
  - Changed: "Linux: the menu entry runs the widget by its full path, so it works right after installing, without logging out."
- [ ] **Step 4: Check the docs.** Run `grep -rn "claude-usage-widget.png\|48x48/apps" README.md packaging docs/ARCHITECTURE.md`. Expected: matches only in INSTALL.txt's "Install by hand" section. Read the README Linux section top to bottom once.
- [ ] **Step 5: Commit.** Use the message `docs: Linux installer, menu entry and new icon`.

---

After Task 6, run the whole-branch checks:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
xvfb-run -a cargo test --workspace
```

Then show the user the result and ask before pushing. CI is what proves the Windows icon and the macOS `iconutil` step. The v0.2.0 version bump and tag wait for the user's go-ahead.
