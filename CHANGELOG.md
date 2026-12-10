# Changelog

All notable changes to Claude Usage Widget are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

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

[0.1.1]: https://github.com/cagaozer/claude-usage-widget-mini/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/cagaozer/claude-usage-widget-mini/releases/tag/v0.1.0
