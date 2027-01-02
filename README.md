# Claude Usage Widget

**See your Claude plan limits at a glance, without typing `/usage`.**

A tiny always-on-top desktop widget for **Windows**, **macOS** and **Linux** (also as a
box in your terminal) that shows how much of
your Claude **5-hour session** limit and **weekly** limit you've used, and how long until
each one resets. It sits in a corner of your screen, refreshes itself every minute, and
stays out of your way.

| Windows | macOS | Linux |
|---|---|---|
| ![Widget on Windows](docs/screenshot.png) | ![Widget on macOS](docs/screenshot-mac.png) | ![Widget on Linux](docs/screenshot-linux.png) |

## Why this exists

If you use [Claude Code](https://claude.com/claude-code) (or Claude in general) on a Pro
or Max plan, your usage is limited in two ways: a rolling **5-hour session** window and a
**weekly** cap. Hit either one and you're stopped until it resets.

The only way to see where you stand is to run `/usage` in Claude Code or open
claude.ai → Settings → Usage. In the middle of a long coding session that means
interrupting yourself again and again just to check whether you're about to run out.

This widget answers that question permanently and passively: the numbers are always on
screen, so you can pace your work, decide when to start a big task, or know exactly when
your limit comes back, without breaking your flow.

## What it shows

```
Session  ██████░░░░  68%  1h 51m      ✕
Weekly   ███░░░░░░░  31%  4d 5h
```

- **Session**: how much of your current 5-hour usage window you've used.
- **Weekly**: how much of your weekly limit you've used.
- Per-model weekly rows (**Opus wk**, **Sonnet wk**) appear automatically if your plan
  has separate model limits.
- **Bar and percentage**: green below 75 %, amber from 75 %, red from 90 %. Percentages
  can go over 100 % if claude.ai reports it.
- **Time until reset** next to each row (for example `1h 51m`, `4d 5h`, `resetting…`).
- Status messages when there are no numbers to show: *Loading…*, *Signing in…*,
  *Signed out — click to sign in*, *No usage limits on this plan*, *Usage format
  changed — check for an update*. If the network drops, the last numbers stay visible,
  greyed out, with *Offline — retrying*. While you are signed out the widget gets an
  orange border so you notice it.

## Features

- **Always on top**, small (252 × 56 points), draggable; it remembers where you put it
  and comes back on a visible screen if a monitor is unplugged. On Windows, if another program
  pushes it behind its windows, it puts itself back on top within a second.
- **Refreshes automatically** every 60 s by default (30 s, 60 s, 2 min or 5 min); the
  countdowns tick between refreshes.
- **Adjustable opacity**: 100, 85, 70 or 50 %.
- **Light and dark themes**: **Match system** (the default), **Dark** or **Light**, from
  the Theme submenu. With Match system the widget follows your system's setting, and on
  Windows, macOS and the Linux desktop it switches live when that setting changes.
- **About and update check**: the **About…** menu item shows the version and the project
  page. Its **Check for updates** button asks GitHub for the latest release, only when you
  click it, and links to the release page. It never downloads or installs anything.
- **Multiple organizations**: if your account belongs to more than one, pick which one to
  show.
- **Sign in with any method claude.ai offers**: Google, email code, Apple, SSO. You
  sign in on claude.ai's real login page; the widget never sees your password.
- **Lightweight and self-contained**: no installer, no runtime to install, no background
  service. Windows: a single ~1.6 MB `.exe` using about 3–5 MB of memory. macOS: a small
  `.app` with no Dock icon.
- **Clean exit**: quitting stops everything and releases all resources. Only one copy
  runs at a time.

> ## ⚠️ Unofficial — read before using
>
> This is **not** an Anthropic product. There is no official API for plan usage, so the
> widget reads the same internal endpoint that claude.ai's own **Settings → Usage** page
> uses, with your own claude.ai web session.
>
> - It may **stop working at any time** if Anthropic changes that endpoint.
> - Anthropic's consumer terms restrict accessing the service "through automated or
>   non-human means". A read-only check of your own usage once a minute is low-impact,
>   but it is arguably in that grey area. **Use it at your own risk**; in principle your
>   account could be warned or suspended.
> - The widget never uses Claude Code's credentials, never bypasses bot protection, and
>   identifies itself honestly (`User-Agent: ClaudeUsageWidget/<version>`).

## Download and run

Downloads are on the [Releases](../../releases) page. See [CHANGELOG.md](CHANGELOG.md)
for what changed in each version.

The steps for each system are below. [docs/INSTALL.md](docs/INSTALL.md) lists **every way to
install it**: an AI agent, a download, terminal commands, the GitHub CLI, by hand, or from
source.

### With an AI agent (any system)

Paste this into Claude Code, Codex, Gemini CLI or another agent that can run commands on your
computer. Read the commands before you approve them, and sign in to Claude yourself.

```text
Install Claude Usage Widget on this computer for me.

Read https://raw.githubusercontent.com/cagaozer/claude-usage-widget-mini/main/docs/INSTALL.md
and follow the "Terminal commands" section for my operating system. Download only from
https://github.com/cagaozer/claude-usage-widget-mini/releases/latest

- First ask me whether it should start when I log in.
- Ask me before you use sudo or administrator rights, or change a security setting.
- Don't sign in for me, and never ask for or read my password, cookies or session key.
  I will sign in myself.
- At the end, tell me what you installed, where it is, and how to start, update and
  remove it.
```

### Windows (10 or 11, 64-bit)

1. Download `ClaudeUsageWidget.exe`.
2. Put it anywhere (Desktop, a tools folder…) and double-click it.
3. **Windows SmartScreen** may say "Windows protected your PC" because the exe isn't
   code-signed. Click **More info → Run anyway**.
4. A **Sign in to Claude** window opens on first run. Sign in as you normally do. When
   it's done the window closes by itself and the widget shows your numbers.

Match system follows Windows' **app** mode (Settings → Personalization → Colors → "Choose
your default app mode").

The sign-in window uses the Microsoft Edge **WebView2 Runtime**, which ships with
Windows 11 and current Windows 10. If it's missing, the widget tells you where to get it.

To start it automatically, put a shortcut to the exe in your Startup folder (press
<kbd>Win</kbd>+<kbd>R</kbd>, type `shell:startup`).

### macOS (12 Monterey or later, Apple Silicon or Intel)

1. Download `ClaudeUsageWidget-mac.zip` and unzip it.
2. Drag **ClaudeUsageWidget.app** into your **Applications** folder.
3. The app isn't notarized by Apple (that needs a paid developer account), so the first
   launch is blocked:
   - **macOS 15 or later:** open it once, then go to **System Settings → Privacy &
     Security**, scroll down, and click **Open Anyway** next to ClaudeUsageWidget.
   - **macOS 12–14:** right-click the app, choose **Open**, then **Open** again.
4. A **Sign in to Claude** window opens on first run. Sign in as you normally do.
5. **After each update**, macOS asks once whether the new version may use the saved
   sign-in in your Keychain. Click **Always Allow**. (If you deny it, the widget simply
   asks you to sign in again.)

The widget has no Dock icon and no menu bar; it's just the small floating panel, shown
on every desktop (Space). Match system follows the system appearance (light or dark). To start it automatically, add it in **System Settings →
General → Login Items**.

### Linux (x86_64)

#### Install

You don't need `sudo` or root. The installer only writes to your own home folder.

1. Download `ClaudeUsageWidget-linux-x86_64.tar.gz` from the
   [Releases page](https://github.com/cagaozer/claude-usage-widget-mini/releases).
2. Open a terminal in the folder you saved it to, and unpack it:

   ```sh
   tar xzf ClaudeUsageWidget-linux-x86_64.tar.gz
   ```

3. Go into the new folder and run the installer:

   ```sh
   cd ClaudeUsageWidget-linux-x86_64
   ./install.sh
   ```

The installer copies the two programs into `~/.local/bin`. Then it asks two questions:

- **Add Claude Usage Widget to your application menu? [Y/n]** The default is yes. Press
  <kbd>Enter</kbd> to accept it.
- **Start Claude Usage Widget when you log in? [y/N]** The default is no. Type `y` if you want it.

It ends by telling you how to start the widget. If you run it with no terminal (in a
script, for example), it doesn't ask anything and uses the defaults.

#### Desktop libraries

The desktop widget needs two libraries. Many desktops already have them. If yours doesn't,
the installer says so, still installs, and prints this line for you to run:

```sh
sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0
```

That is for Ubuntu 22.04 and newer. On another distribution, install the equivalent GTK 3
and WebKitGTK 4.1 packages. The console face needs only `libdbus-1-3`, which normal Ubuntu
installs already have; in a minimal container, `sudo apt install libdbus-1-3`.

#### Start it

Open your application menu and search for **Claude Usage Widget** (it is in Accessories or
Utilities; searching for "claude", "usage" or "limits" also finds it). Or, in a terminal,
run `claude-usage-widget --gui`. On a first launch, when the keyring is reachable and
holds no sign-in yet, the desktop face opens the sign-in window by itself, as Windows
and macOS do.

On Wayland the widget runs through XWayland, because only X11 windows can stay on top
and keep their position.

There are two faces of the same widget, sharing one sign-in:

| Face | What it is | How to start it |
|---|---|---|
| Desktop | A small floating GTK window, always on top, draggable | Application menu, autostart, or `claude-usage-widget --gui` |
| Console | The same rows drawn as a box in your terminal | `claude-usage-widget` in a terminal (or `--tui`) |

Typing `claude-usage-widget` in a terminal always gives the console face, even on a
desktop. Other options: `--sign-in` (console: paste your session right away),
`--sign-out`, `--help`, `--version`.

**In tmux or zellij**, give the console a small pane:

```sh
tmux split-window -v -l 5 claude-usage-widget
zellij run --floating -- claude-usage-widget
```

In the console, <kbd>r</kbd> refreshes, <kbd>s</kbd> signs in, <kbd>m</kbd> opens the
menu, <kbd>a</kbd> opens About, the arrow keys (or <kbd>h</kbd> <kbd>j</kbd> <kbd>k</kbd>
<kbd>l</kbd>) move the box, and <kbd>q</kbd> quits. In About, <kbd>u</kbd> checks for
updates and <kbd>Esc</kbd> closes it. A terminal can't open a browser, so the console shows
the release link as text. Each console instance polls claude.ai on its own, so one per
terminal is fine but not dozens.

**Signing in.** The desktop face opens claude.ai's real login page in a window, like
the other platforms. The console face has no browser: sign in to claude.ai in a browser
anywhere, copy the value of the `sessionKey` cookie (browser developer tools →
Storage/Application → Cookies → `https://claude.ai`), press <kbd>s</kbd> (or run
`claude-usage-widget --sign-in`) and paste it. Nothing is echoed. This works over SSH.
Treat the key like a password.

**Theme.** The desktop face's Match system reads GNOME's light/dark style setting, or
else whether the GTK theme is a dark one. The console has no way to ask, so it reads the
`COLORFGBG` variable that some terminals set to describe their background, and stays dark
when it isn't set. Pick **Dark** or **Light** in the menu to override either.

**Where the sign-in is stored.** Both faces share one sign-in. It goes in the system
keyring (Secret Service: GNOME Keyring, KWallet) when one is reachable, and the desktop
face never writes it to a file. Only when there is no keyring at all (typically SSH on a
server) does the console face save it to `~/.config/claude-usage-widget/session.json`,
readable only by you (mode 0600). Anyone who can read that file, such as root or a backup
of your home folder, can use your claude.ai session. `claude-usage-widget --sign-out`
removes the stored session from both places.

#### Upgrade

Download the new version, unpack it, and run `./install.sh` again from its folder. It
asks nothing if the menu entry is already there (an install done with `--no-menu` gets
asked again). It replaces the programs, refreshes the menu entry, and the start-at-login
entry too if you have one. It keeps your settings, your sign-in and your start-at-login
choice. If the widget is running, quit it from its
menu and start it again to use the new version.

#### Uninstall

From the unpacked download folder:

```sh
./install.sh --uninstall
```

This removes the two programs, the menu entry, the icons and the start-at-login entry. It
keeps your settings and sign-in, so a later install picks up where you left off. To also
sign out and delete your settings (the `~/.config/claude-usage-widget` folder), add
`--purge`. In a terminal, the uninstall asks `Also delete your settings and saved
sign-in? [y/N]` (the default is no); `--purge` and `--keep-settings` answer it for you.
If the widget is running, quit it first: it saves its settings again when it quits.


```sh
./install.sh --uninstall --purge
```

#### Installer options

| Option | What it does |
|---|---|
| `--menu`, `--no-menu` | Add the widget to the application menu, or don't. Default: yes. |
| `--autostart`, `--no-autostart` | Start it when you log in, or don't. Default: no. |
| `--uninstall` | Remove the programs, the menu entry and autostart. |
| `--purge`, `--keep-settings` | With `--uninstall`: also sign out and delete your settings, or keep them. Default: keep. |
| `--help` | Show the options. |

Without these options the installer asks, when it runs in a terminal. It refuses to run
as root.

#### Install by hand

If you'd rather not use the script, `INSTALL.txt` in the download lists the `cp` commands.
Once the programs are in place, the program can set up the menu entry itself:

```sh
~/.local/bin/claude-usage-widget --install-menu                  # add to the application menu
~/.local/bin/claude-usage-widget --install-menu --autostart      # ...and start at login
~/.local/bin/claude-usage-widget --uninstall-menu                # remove the menu entry and autostart
```

#### Troubleshooting

- **The widget doesn't appear, or the installer listed missing libraries.** Install them
  (see Desktop libraries above). To see the error, run `claude-usage-widget-gui` in a
  terminal.
- **`claude-usage-widget: command not found`.** `~/.local/bin` isn't on your `PATH` yet.
  Log out and back in (Ubuntu adds it at login once the folder exists), or add the folder
  to your `PATH`. The menu entry works anyway, because it runs the program by its full path.
- **Wayland without XWayland.** The widget can't stay on top or keep its position. Install
  or enable XWayland, or log in with an X11 session.
- **The menu entry doesn't show up.** On some desktops, log out and back in once.

### Herdr sidebar (optional)

If you use the [Herdr desktop app](https://github.com/herdrdev/herdr-app), an add-on shows the
same kind of numbers in its sidebar, for the account logged in on the selected space's
machine. It is separate from the widget: neither needs the other. It asks Claude Code on that
machine for its usage report, and never reads its credentials. See
[herdr/README.md](herdr/README.md) to install it.

### Signing in

| Method | Windows | macOS |
|---|---|---|
| Google | Tested. Google opens in its own small pop-up; sign in there. | Not yet tested on a real Mac. |
| Email code | Should work (standard claude.ai page); not yet tested. | Not yet tested on a real Mac. |
| Apple, company SSO | Untested. | Untested. |

The macOS sign-in window is checked automatically on every build (it loads claude.ai's
login page), but nobody has signed in with it on a real Mac yet. Reports are welcome.

If Google refuses to sign in inside the window, choose **Continue with email** and use
your Google address instead.

## Using it

- **Drag** it anywhere.
- **Right-click** for the menu: Refresh now · Refresh every ▸ · Opacity ▸ · Theme ▸
  (Match system, Dark, Light) · Organization ▸ (only if you belong to more than one) ·
  About… · Sign out · Quit.
- **✕** quits.
- When signed out, click the widget to sign in.

## Privacy: what it stores and where

The widget talks to `claude.ai` for your usage. The one other place it can contact is
`api.github.com`, and only when you click **Check for updates** in About: a single
request for the project's latest release. That request carries the widget's honest
`User-Agent` and nothing else about you: no cookies, no session and no account data. It
only reads the version number and release link, and never downloads or installs anything.
There is no telemetry, no analytics and no servers of its own.

**Windows**

| What | Where |
|---|---|
| Settings (opacity, interval, position, organization, theme) | `%APPDATA%\ClaudeUsageWidget\settings.json` |
| Your claude.ai session, encrypted with Windows DPAPI (only your Windows account can read it) | `%APPDATA%\ClaudeUsageWidget\session.bin` |
| Temporary sign-in browser profile (deleted right after sign-in) | `%LOCALAPPDATA%\ClaudeUsageWidget\WebView2` |

To remove everything: quit the widget, delete the exe, and delete the two
`ClaudeUsageWidget` folders above.

**macOS**

| What | Where |
|---|---|
| Settings | `~/Library/Application Support/ClaudeUsageWidget/settings.json` |
| Your claude.ai session | Your login Keychain, item **ClaudeUsageWidget** (account `claude.ai`) |
| Sign-in browser data | Nowhere: the sign-in window keeps it in memory only |

To remove everything: quit the widget, delete the app, delete the
`~/Library/Application Support/ClaudeUsageWidget` folder, and delete the
**ClaudeUsageWidget** item in the Keychain Access app.

**Linux**

| What | Where |
|---|---|
| Desktop settings | `~/.config/claude-usage-widget/settings.json` (or under `$XDG_CONFIG_HOME`) |
| Console settings | `~/.config/claude-usage-widget/tui/settings.json` |
| Your claude.ai session | The Secret Service keyring, item **Claude Usage Widget** (account `claude.ai`) |
| Your session, only if no keyring is reachable (console face) | `~/.config/claude-usage-widget/session.json`, mode 0600 |
| Sign-in browser data (desktop face) | Nowhere: the sign-in window keeps it in memory only |

To remove everything: run `./install.sh --uninstall --purge` from the unpacked download
(it signs out, removes the programs, menu entry and icons, and deletes
`~/.config/claude-usage-widget`).

Every settings file also holds your theme choice.

On every system, **Sign out** in the menu deletes the widget's saved session. It doesn't
sign you out of claude.ai in your browser or elsewhere.

## How it works

1. You sign in on claude.ai's own login page, shown in an embedded browser window
   (WebView2 on Windows, WebKit on macOS, WebKitGTK on Linux).
2. The widget picks up the resulting claude.ai session cookie and stores it securely
   (DPAPI on Windows, Keychain on macOS, the Secret Service keyring on Linux).
3. A background thread asks claude.ai for your organizations and their usage on a timer
   and the widget redraws.

The code is a Rust workspace: a platform-neutral core shared by all the apps (parsing,
fetching, state, menu, layout and colors, the About text and the update check, all
unit-tested), plus a thin native front end per
platform (Win32/GDI, AppKit, and GTK or a terminal on Linux). See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the
details.

## Build from source

You need [Rust](https://rustup.rs) (stable).

**Windows** (also needs the Visual Studio Build Tools with the C++ workload):

```powershell
cargo test --workspace
cargo build --release -p claude_usage_widget_win
# -> target\release\ClaudeUsageWidget.exe
```

**macOS** (also needs the Xcode command-line tools):

```sh
cargo test -p usage_core -p claude_usage_widget_mac
cargo build --release -p claude_usage_widget_mac
sh macos/scripts/bundle.sh target/release/claude-usage-widget-mac dist 0.2.1
# -> dist/ClaudeUsageWidget.app
```

**Linux** (also needs `libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev`, and `xvfb` and
`x11-utils` to run the tests):

```sh
xvfb-run -a cargo test --workspace
cargo build --release -p claude_usage_widget_linux -p claude_usage_widget_linux_gui
scripts/linux-package.sh
# -> ClaudeUsageWidget-linux-x86_64.tar.gz
```

The app icon is drawn once, in `assets/images/icon.svg`. `scripts/make-icons.sh`
regenerates every platform's icon files from it; it needs `resvg`
(`cargo install resvg`) and Python 3 with Pillow (`pip install pillow`).

Debug builds accept `--demo` to show fake data without signing in:
`cargo run -p claude_usage_widget_win -- --demo` (Windows) or
`cargo run -p claude_usage_widget_mac -- --demo` (macOS), or
`cargo run -p claude_usage_widget_linux -- --tui --demo` and
`cargo run -p claude_usage_widget_linux_gui -- --demo` (Linux).

`scripts\leakcheck.ps1` (Windows) and `macos/scripts/leakcheck.sh` (macOS) sample the
running widget's memory to check for leaks. GitHub Actions builds and tests all three apps on
every change; pushing a `v*` tag publishes a release.

## Contributing

Issues and pull requests are welcome, especially reports of signing in on macOS and
Linux and with Apple or SSO accounts. Please keep the widget's rules: no use of Claude Code's
credentials, no bot-protection workarounds, an honest user agent, read-only access, and
never logging the session key.

## License

Copyright (C) 2026 cagaozer

This program is free software: you can redistribute it and/or modify it under the terms
of the **GNU General Public License version 3** as published by the Free Software
Foundation, or (at your option) any later version. It is distributed in the hope that it
will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full
text.

"Claude" is a trademark of Anthropic. This project is not affiliated with or endorsed by
Anthropic.
