# Installing Claude Usage Widget

Every way to install the widget. Pick one:

| Method | Windows | macOS | Linux | Good for |
|---|---|---|---|---|
| [Ask an AI agent](#ask-an-ai-agent) | ✓ | ✓ | ✓ | You already use Claude Code, Codex, Gemini CLI or similar |
| [Download it yourself](#download-it-yourself) | ✓ | ✓ | ✓ | Most people |
| [Terminal commands](#terminal-commands) | ✓ | ✓ | ✓ | Copy, paste, done |
| [GitHub CLI](#github-cli) | ✓ | ✓ | ✓ | You have `gh` |
| [Copy the files by hand](#linux-by-hand-or-console-only) | | | ✓ | No install script, or only the console face |
| [Build from source](#build-from-source) | ✓ | ✓ | ✓ | You have Rust, or want to check the code |

The [Herdr sidebar add-on](#herdr-sidebar-add-on) is separate and optional.

These are the only ways. The widget is **not** in winget, the Microsoft Store, Homebrew,
apt, Snap, Flatpak, the AUR or crates.io, so a package with its name there isn't from this
project. Official downloads are only on the
[Releases page](https://github.com/cagaozer/claude-usage-widget-mini/releases).

**You need** Windows 10 or 11 (64-bit), macOS 12 or later (Apple Silicon or Intel), or
Linux on x86_64.

## Ask an AI agent

Paste this into an AI agent that can run commands on your computer:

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

The agent must run on the computer where you want the widget. A chat in a web browser can't
install it, but it can explain the steps. Read the commands before you approve them.

To update or remove it later, change the first line to "Update Claude Usage Widget…" or
"Remove Claude Usage Widget…", and point it at the
[Update and remove](#update-and-remove) section.

## Download it yourself

Get the file for your system from the
[latest release](https://github.com/cagaozer/claude-usage-widget-mini/releases/latest):

| System | File | Then |
|---|---|---|
| Windows | `ClaudeUsageWidget.exe` | Put it anywhere and double-click it. [Details](../README.md#windows-10-or-11-64-bit) |
| macOS | `ClaudeUsageWidget-mac.zip` | Unzip it and drag the app into **Applications**. [Details](../README.md#macos-12-monterey-or-later-apple-silicon-or-intel) |
| Linux | `ClaudeUsageWidget-linux-x86_64.tar.gz` | Unpack it and run `./install.sh`. [Details](../README.md#linux-x86_64) |

The Windows and macOS apps aren't signed with a paid certificate, so the system may warn you
the first time. The details pages say what to click.

## Terminal commands

These always fetch the latest release. To update, quit the widget and run them again.

### Windows (PowerShell)

```powershell
$dir = "$env:LOCALAPPDATA\Programs\ClaudeUsageWidget"
New-Item -ItemType Directory -Force $dir | Out-Null
Invoke-WebRequest -UseBasicParsing -OutFile "$dir\ClaudeUsageWidget.exe" `
  https://github.com/cagaozer/claude-usage-widget-mini/releases/latest/download/ClaudeUsageWidget.exe
Start-Process "$dir\ClaudeUsageWidget.exe"
```

Optional, to start it when you log in (in the same PowerShell window):

```powershell
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$([Environment]::GetFolderPath('Startup'))\ClaudeUsageWidget.lnk")
$link.TargetPath = "$dir\ClaudeUsageWidget.exe"
$link.Save()
```

### macOS

```sh
cd "$(mktemp -d)" &&
curl -fLO https://github.com/cagaozer/claude-usage-widget-mini/releases/latest/download/ClaudeUsageWidget-mac.zip &&
ditto -x -k ClaudeUsageWidget-mac.zip . &&
rm -rf /Applications/ClaudeUsageWidget.app &&
mv ClaudeUsageWidget.app /Applications/ &&
open /Applications/ClaudeUsageWidget.app
```

If macOS blocks the first launch, allow it in **System Settings → Privacy & Security → Open
Anyway** (macOS 12–14: right-click the app, then **Open**). To start it when you log in, add
it in **System Settings → General → Login Items**.

### Linux

No `sudo` needed; it installs into your home folder.

```sh
cd "$(mktemp -d)" &&
curl -fLO https://github.com/cagaozer/claude-usage-widget-mini/releases/latest/download/ClaudeUsageWidget-linux-x86_64.tar.gz &&
tar xzf ClaudeUsageWidget-linux-x86_64.tar.gz &&
./ClaudeUsageWidget-linux-x86_64/install.sh
```

In a terminal the installer asks about the application menu and starting at login. To answer
up front, as a script or an AI agent should, add options:

```sh
./ClaudeUsageWidget-linux-x86_64/install.sh --menu --no-autostart   # or --autostart
```

If the installer lists missing libraries, install them. On Ubuntu 22.04 and newer:

```sh
sudo apt install libgtk-3-0 libwebkit2gtk-4.1-0
```

Start it from the application menu, or with `~/.local/bin/claude-usage-widget --gui`.

## GitHub CLI

With [`gh`](https://cli.github.com) installed and signed in, download the file for your
system, then continue as in [Download it yourself](#download-it-yourself):

```sh
gh release download -R cagaozer/claude-usage-widget-mini -p ClaudeUsageWidget.exe                      # Windows
gh release download -R cagaozer/claude-usage-widget-mini -p ClaudeUsageWidget-mac.zip                  # macOS
gh release download -R cagaozer/claude-usage-widget-mini -p ClaudeUsageWidget-linux-x86_64.tar.gz      # Linux
```

Put a tag such as `v0.2.0` after `download` to get that version instead of the latest.

## Linux: by hand, or console only

From the unpacked download, without running `install.sh`:

```sh
mkdir -p ~/.local/bin
cp claude-usage-widget claude-usage-widget-gui ~/.local/bin/
~/.local/bin/claude-usage-widget --install-menu    # add --autostart to start at login
```

For a server or SSH, copy only `claude-usage-widget` and skip the last line. The console face
needs no desktop libraries, only `libdbus-1-3`. `INSTALL.txt` in the download also shows how
to copy the menu entry and icons yourself.

## Build from source

You need [Rust](https://rustup.rs) (stable) and the system packages listed in the README's
[Build from source](../README.md#build-from-source).

**Windows and Linux**, without cloning. Cargo puts the programs in `~/.cargo/bin`
(`%USERPROFILE%\.cargo\bin` on Windows):

```sh
# Windows
cargo install --locked --git https://github.com/cagaozer/claude-usage-widget-mini claude_usage_widget_win

# Linux: both faces, then the menu entry
cargo install --locked --git https://github.com/cagaozer/claude-usage-widget-mini claude_usage_widget_linux claude_usage_widget_linux_gui
~/.cargo/bin/claude-usage-widget --install-menu
```

This builds the newest code on `main`. Add `--tag v0.2.0`, for example, to build a release.

**macOS** needs a clone, because a script assembles the `.app`. The README's
[Build from source](../README.md#build-from-source) has the commands for this and for working
on the code.

## Herdr sidebar add-on

If you use the [Herdr desktop app](https://github.com/herdrdev/herdr-app), this add-on shows
your plan usage in its sidebar. It doesn't need the widget. With Herdr open:

```sh
git clone https://github.com/cagaozer/claude-usage-widget-mini
cd claude-usage-widget-mini
sh herdr/install.sh                                               # macOS, Linux
powershell -ExecutionPolicy Bypass -File herdr\install.ps1        # Windows
```

Run only the installer line for your system. See [herdr/README.md](../herdr/README.md) for
what it needs, installing by hand and removing it.

## First start

A **Sign in to Claude** window opens. Sign in there yourself, as you normally do on
claude.ai. The Linux console face has no browser: run `claude-usage-widget --sign-in` and
paste your `sessionKey` cookie ([how to find it](../README.md#start-it)). Treat that key like
a password: paste it only into the widget, never into a chat or an AI agent.

## Update and remove

Quit the widget first (right-click → **Quit**). Updating keeps your settings and sign-in.

| Installed with | Update | Remove |
|---|---|---|
| Windows | Replace the `.exe` with the new one | Delete the `.exe`, and its shortcut in the Startup folder if you made one |
| macOS | Replace the app in **Applications**, then click **Always Allow** if the Keychain asks | Delete the app |
| Linux `install.sh` | Run the new download's `./install.sh` | `./install.sh --uninstall` from the download folder (download it again if it is gone) |
| Linux by hand | Copy the new programs over the old ones | `claude-usage-widget --uninstall-menu`, then delete the programs |
| `cargo install` | Run the same command again with `--force` | On Linux, `claude-usage-widget --uninstall-menu` first. Then `cargo uninstall` and the package names |

Removing the program leaves your settings and saved sign-in behind. To delete those too,
choose **Sign out** in the menu before quitting, then delete the folders listed under
[Privacy](../README.md#privacy-what-it-stores-and-where). On Linux,
`./install.sh --uninstall --purge` does both.
