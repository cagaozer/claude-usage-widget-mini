# App icon and Linux menu install — Design

Date: 2026-12-13
Status: Decisions settled with the user (grilling rounds 1–3, Q1–Q19); awaiting plan review
Builds on: `2026-12-10-linux-widget-design.md` (Linux port, shipped on main).

## Intent and why

The Linux download ships a menu entry (`claude-usage-widget.desktop`) and a 48 px
placeholder icon, but nothing installs them: the user has to type copy commands from
`INSTALL.txt`, and even then the menu entry silently does nothing on Ubuntu until the next
login, because it relies on `~/.local/bin` being on `PATH`. The user wants Linux users to
be offered a start-menu entry with a real icon at install time, so they can start the
desktop widget with the mouse. The user drew the icon (`assets/images/icon.svg`); it
replaces the placeholder artwork on all three platforms.

## Decisions

| # | Decision |
|---|---|
| Q1, Q19 | The new artwork replaces the icon on Linux, Windows (`.exe`) and macOS (app icon). Windows and macOS install steps do not change. |
| Q8 | `assets/images/icon.svg` is the master. `scripts/make-icons.sh` renders every size from it; the rendered files are committed, so builds and CI need no image tools. |
| Q2, Q9 | Two layers. The launcher gains `--install-menu` (writes the menu entry and icons; `--autostart` / `--no-autostart` also set start-at-login) and `--uninstall-menu` (removes menu entry, icons and autostart entry). They never copy or delete programs. A new `install.sh` in the download copies the programs, asks the questions, and calls those commands; `install.sh --uninstall` calls `--uninstall-menu` and deletes the programs. |
| Q3 | The installer also offers start-at-login, as a second question, default **No**. |
| Q4 | Per-user only: `~/.local/bin`, `$XDG_DATA_HOME` (default `~/.local/share`), `$XDG_CONFIG_HOME` (default `~/.config`). Never sudo. |
| Q5 | The installed menu entry runs the launcher by absolute path, so it works without `~/.local/bin` on `PATH` and without logging out. |
| Q6 | Uninstall removes programs, menu entry, icons and autostart entry; it asks separately (default **No**) before deleting settings and the saved sign-in, which it does by running `--sign-out` and then removing the config folder. |
| Q7 | Without a terminal to ask in, the defaults apply (menu yes, autostart no). Flags `--menu` / `--no-menu`, `--autostart` / `--no-autostart`, and for uninstall `--purge` / `--keep-settings`, override any question. |
| Q10 | Menu entry: Name "Claude Usage Widget"; Comment "See your Claude session and weekly usage limits at a glance"; Categories `Utility;`; Keywords `claude;usage;limits;anthropic;quota;widget;`. |
| Q11 | Re-running `install.sh` is an upgrade: programs are replaced (safely, even while running), settings and sign-in are kept; if the menu entry already exists, both questions are skipped, the entry and icons are refreshed and autostart is left as it was. If the widget is running, the user is told to restart it; the installer never stops it. |
| Q12 | The installer checks the desktop program for missing libraries (`ldd`). If any are missing it prints the exact `sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0` line and still installs the menu entry. It never runs sudo or apt. |
| Q13 | The desktop program sets its window identity (`WM_CLASS` `claude-usage-widget`) and the icon on every window, so the Sign-in and About windows show the icon in the taskbar and Alt-Tab. The widget itself stays out of the taskbar. The menu entry carries `StartupWMClass=claude-usage-widget`. |
| Q14 | No menu entry for the console face. |
| Q15 | Ships in v0.2.0 with the work already in Unreleased. Tagging waits for the user's go-ahead. |
| Q16 | GitHub install instructions are three plain steps (download, unpack, `./install.sh`). No `curl … | bash`. |
| Q17 | Built against the user's icon, which has arrived. |
| Q18 | The download gains `install.sh` and an `icons/` folder (all sizes). The loose `.desktop` file stays, and `INSTALL.txt` keeps an "Install by hand" section. |

## Files the menu install writes

- `$XDG_DATA_HOME/applications/claude-usage-widget.desktop`
- `$XDG_DATA_HOME/icons/hicolor/<N>x<N>/apps/claude-usage-widget.png` for N = 16, 24, 32, 48, 64, 128, 256
- `$XDG_DATA_HOME/icons/hicolor/scalable/apps/claude-usage-widget.svg`
- with autostart: `$XDG_CONFIG_HOME/autostart/claude-usage-widget.desktop` (same content)

## Documentation

README's Linux section, `packaging/linux/INSTALL.txt`, `docs/ARCHITECTURE.md` and the
CHANGELOG's Unreleased section are updated so the Linux install on GitHub is clear:
download, unpack, run the installer, what it asks, upgrading, uninstalling, installing by
hand, and troubleshooting (missing libraries, `PATH`, Wayland).

## Out of scope

System-wide install, distro packages (.deb, Flatpak, AppImage), a menu entry for the
console face, a one-line web installer, a Linux screenshot in the README, tagging the
release.
