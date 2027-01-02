# Changelog

All notable changes to Claude Usage Widget are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.1] - 2027-01-01

The widget itself works as in 0.2.0. This release adds an optional Herdr add-on and better
install instructions.

### Added

- **Plan usage in the Herdr sidebar (optional).** An add-on for the
  [Herdr desktop app](https://github.com/herdrdev/herdr-app) shows the session and weekly
  limits, with the time until each resets, for the Claude account logged in on the selected
  space's machine. It is separate from the widget, and neither needs the other.
  - It asks Claude Code on that machine for its usage report and never reads its
    credentials.
  - Numbers are kept per machine and never carried over from another login. They turn grey
    when a machine can't be reached.
  - It finds Claude Code even when it isn't on the `PATH`.
  - Installers for Windows (`herdr/install.ps1`) and for macOS and Linux
    (`herdr/install.sh`) add it to a copy of your layout and leave your own layout alone.
    See [herdr/README.md](herdr/README.md).
- **A guide to every way to install the widget**, [docs/INSTALL.md](docs/INSTALL.md): a
  prompt to paste into an AI agent, downloads, terminal commands, the GitHub CLI, by hand,
  and from source. The README and the Linux download's `INSTALL.txt` have the prompt too.
- **Developer docs:** how to cut a release and regenerate the icons and screenshots, in
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## [0.2.0] - 2026-12-13

### Added

- **A new app icon on every platform.**
- **Linux: `install.sh` adds the desktop widget to your application menu, and optionally
  to start at login.** It also handles upgrades and uninstalls. Plus
  `claude-usage-widget --install-menu` / `--uninstall-menu`.
- **Light and dark themes, on every platform.** A new **Theme** submenu in the menu:
  **Match system** (the default), **Dark** and **Light**. The choice is saved with the
  other settings; older settings files load as Match system. Match system follows
  Windows' app light/dark setting, the macOS appearance, GNOME's style setting (or a dark
  GTK theme) on the Linux desktop, and `COLORFGBG` in the Linux console, which stays dark
  when it isn't set. Windows, macOS and the Linux desktop switch live when the system
  setting changes.
- **About and Check for updates, on every platform.** A new **About…** menu item shows
  the version and the project page. **Check for updates** runs only when you click it,
  contacts `api.github.com` once (with the widget's honest `User-Agent`, no cookies and
  no account data), and links to the release page when a newer version exists. It never
  downloads or installs anything. In the Linux console, `a` opens About, `u` checks while
  it is open and `Esc` closes it; the release link is shown as text.
- **A signed-out widget stands out.** It now has an orange border on every platform.
- **Linux desktop: sign-in opens by itself on first launch** when the keyring is
  reachable and empty, as on Windows and macOS. A locked or missing keyring does not
  trigger it, since a session may be stored there.
- **Linux (x86_64).** The widget now runs on Linux in two faces that share one sign-in.
  - **Desktop:** a small floating, always-on-top GTK window with the same rows, colors
    and menu as the other platforms. It signs in on claude.ai's real login page in a
    WebKitGTK window and keeps the session in the system keyring (Secret Service),
    never in a file.
  - **Console:** the same rows as a box in your terminal, for tmux, zellij or SSH. You
    sign in by pasting your `sessionKey` cookie (nothing is echoed). If no keyring is
    reachable, the key is saved to `~/.config/claude-usage-widget/session.json`, readable
    only by you.
  - Typing `claude-usage-widget` in a terminal gives the console; the application menu
    and autostart give the desktop. Download `ClaudeUsageWidget-linux-x86_64.tar.gz`
    from the Releases page; the README has the install steps.

### Changed

- **Linux: the menu entry runs the widget by its full path**, so it works right after
  installing, without logging out.

### Fixed

- **Windows: more ways the widget could vanish.**
  - **Alt+F4 no longer quits it.** After you opened its menu, the widget stayed the
    active window without showing it, so an Alt+F4 meant for another app closed it
    instead. The close button and the Quit menu item still work.
  - **Monitor changes no longer strand it off-screen.** Unplugging or undocking a
    monitor, waking from sleep, remote desktop or moving the taskbar could leave it
    where no screen is. It now moves back onto a monitor. Its saved position is kept,
    so it returns there at the next start if that monitor is back.
  - **Another program can no longer crash it.** Its internal window messages used a
    shared message range that other programs also use, and a stray message from one
    of them crashed the widget. It now uses private, system-registered messages.
  - **Quitting during sign-in can no longer leave it half-running.** Closing it while
    the sign-in window was still starting could leave the process running with no
    window. Starting the widget again then did nothing.

## [0.1.1] - 2026-11-21

### Fixed

- **Windows: the widget could disappear behind other windows.** Some programs (seen
  with a maximized Warp terminal) can push an always-on-top window back among ordinary
  windows. The widget kept running but stayed hidden until it was restarted. It now
  checks once a second and puts itself back on top when that happens. When nothing is
  wrong it does nothing, so it never jumps above its own menu or other always-on-top
  windows, and it uses no measurable CPU.

## [0.1.0] - 2026-11-21

First public release.

### Added

- Always-on-top widget for **Windows 10/11** and **macOS 12+** (Apple Silicon and
  Intel) showing the Claude 5-hour session and weekly usage, per-model weekly rows when
  the plan has them, and the time until each limit resets.
- Bars colored green, amber (75 % and up) and red (90 % and up). The last numbers
  stay visible, greyed out, while offline.
- Automatic refresh every 60 s (30 s, 2 min or 5 min selectable); countdowns tick
  between refreshes.
- Adjustable opacity (100, 85, 70 or 50 %), drag to move, position remembered and
  kept on a visible screen.
- Sign-in on claude.ai's own login page (Google, email code, Apple, SSO). The session
  is stored with Windows DPAPI or in the macOS Keychain.
- Organization picker for accounts in more than one organization, sign out, a single
  running copy, and a clean quit.

[Unreleased]: https://github.com/cagaozer/claude-usage-widget-mini/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/cagaozer/claude-usage-widget-mini/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/cagaozer/claude-usage-widget-mini/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/cagaozer/claude-usage-widget-mini/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/cagaozer/claude-usage-widget-mini/releases/tag/v0.1.0
