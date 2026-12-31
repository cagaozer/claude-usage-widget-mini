# Plan usage for Herdr

A small section for the [Herdr desktop app](https://github.com/herdrdev/herdr-app)'s
sidebar. It shows the Claude plan usage of the account logged in on the **selected space's
machine**:

```
claudeuser_a@example.com
Session  ██████░░░░  68%  1h 51m
Weekly   ███░░░░░░░  31%  4d 5h
```

Select a space on another machine and it shows the account logged in there. This is an
add-on: it doesn't need the desktop widget and doesn't change it.

## What you need

- The Herdr desktop app (not the older terminal version).
- Claude Code, installed and logged in with a Claude plan, on each machine whose usage you
  want to see. Tested with Claude Code 2.1.358; older versions may not report usage this way.

## Install

1. Install it on the computer where you open the Herdr window. The other machines need
   nothing.
2. Download this repository: on its
   [GitHub page](https://github.com/cagaozer/claude-usage-widget-mini), choose **Code →
   Download ZIP** and unpack it. Or use git:

   ```sh
   git clone https://github.com/cagaozer/claude-usage-widget-mini
   ```

3. Open Herdr, and leave it open.
4. In a terminal, go into the downloaded folder and run the installer.

   Windows (PowerShell):

   ```powershell
   powershell -ExecutionPolicy Bypass -File herdr\install.ps1
   ```

   macOS and Linux:

   ```sh
   sh herdr/install.sh
   ```

The section appears above the sidebar's footer, with numbers after a few seconds.

The installer copies the mod into Herdr's folder and checks it. Then it duplicates the layout
you are using as `<your layout>-usage`, adds the section to that copy and switches to it. Your
own layout isn't changed. <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>
(<kbd>Cmd</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> on macOS) switches between layouts.

**To update**, download the new version and run the installer again.

### Install by hand

Herdr's folder is `%USERPROFILE%\.config\herdr-app` on Windows and `~/.config/herdr-app` on
macOS and Linux.

1. Copy the folder `mods/claude-space-usage` into `mods` in Herdr's folder.
2. In Herdr, open the command palette (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>, or
   <kbd>Cmd</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> on macOS) and run **Duplicate layout**. The
   copy is a new file in `layouts` in Herdr's folder, named after your layout: `main` becomes
   `main-copy.json`.
3. In that file, find `"sidebar-footer"` and add this line just above the `{` that opens its
   block. In a layout without one, add it to the sidebar's `children`.

   ```json
   { "id": "plan-usage", "type": "block", "size": { "px": 116 }, "min": 60, "content": { "mod": "claude-space-usage" } },
   ```

4. Save, then make sure Herdr shows the copy (use your copy's name):

   ```sh
   herdr-app do layout.switch --name main-copy
   ```

## Remove

Switch back to your own layout, then delete the copied layout file and
`mods/claude-space-usage` from Herdr's folder.

## Troubleshooting

- **The section doesn't appear.** Herdr is probably showing another layout. Press
  <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> until it shows up. `herdr-app status` prints
  the name of the layout on screen, and any error in a layout file or mod. After an error
  Herdr keeps the last version that worked, often because of a missing or extra comma.
- **"a reload stranded script tasks" when checking the mod.** This is harmless, as long as it
  also says `check passed`.
- **"Claude Code not found on this machine".** See
  [What it runs, and privacy](#what-it-runs-and-privacy) for where the mod looks.
- **"Claude isn't logged in here".** Run `claude` on that machine and log in.
- **"Can't reach this machine".** Check that Herdr itself is connected to it.
- **"No usage numbers available".** The account has no plan limits, or that machine has no
  internet connection.
- **"Usage format changed".** Update Claude Code there, then check for a newer version of
  this mod.

## How it behaves

- It refreshes when you select a space (if its numbers are over a minute old), every
  2 minutes while the window is visible, and when you click the section.
- Bars are green, amber from 75 % and red from 90 %, as in the widget.
- If a machine can't be reached, its last numbers turn grey with "Offline — retrying".
- Spaces on the same machine show the same account, because the login belongs to the machine.
- When the sidebar is folded, the section is blank.

## What it runs, and privacy

On the selected space's machine, through Herdr:

```sh
claude auth status
claude -p /usage --safe-mode --no-session-persistence --max-budget-usd 0.01 --output-format stream-json --verbose
```

The first runs again after the second, to be sure the login didn't change in between. If
`claude` isn't on the PATH Herdr uses, the mod looks in the usual install folders, through
`sh` where there is one. An install only a terminal's startup files know about (nvm, for
example) may show as "Claude Code not found on this machine".

Claude Code uses its own login to answer. The mod never reads, stores or sends a login or
token. Account names and numbers are kept in memory only. The usage command reported 0 tokens
and no cost when tested.

Anthropic marks the format of this report as experimental, so a Claude Code update can change
it. The section then says "Usage format changed". This is not an Anthropic product.

## Tests

Node 20.6 or newer, nothing to install. The Windows installer's tests are skipped unless
PowerShell 7 (`pwsh`) is on the PATH or `PWSH` holds its path. From the repository folder:

```sh
node --test herdr/tests/*.test.js
```
