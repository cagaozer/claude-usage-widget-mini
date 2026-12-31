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

1. Copy the folder `mods/claude-space-usage` into Herdr's mods folder:
   - Windows: `%USERPROFILE%\.config\herdr-app\mods\`
   - macOS and Linux: `~/.config/herdr-app/mods/`
2. Check it. This should print no error:

   ```sh
   herdr-app check ~/.config/herdr-app/mods/claude-space-usage
   ```

   In PowerShell:

   ```powershell
   herdr-app check "$env:USERPROFILE\.config\herdr-app\mods\claude-space-usage"
   ```

3. In Herdr, open the command palette (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>, or
   <kbd>Cmd</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> on macOS) and run **Duplicate layout**. Herdr switches to the copy, and your original stays as it was.
4. Open the copy in `.config/herdr-app/layouts/` and add this line just before the block
   whose `id` is `sidebar-footer`:

   ```json
   { "id": "plan-usage", "type": "block", "size": { "px": 116 }, "min": 60, "content": { "mod": "claude-space-usage" } },
   ```

   Save the file, and Herdr reloads the window. These names are from Herdr's default layout;
   in another layout, add the line to the sidebar's `children`.

## Remove

Switch back to your original layout, then delete the copied layout file and the
`claude-space-usage` folder.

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

Node 20.6 or newer, nothing to install. From the repository folder:

```sh
node --test herdr/tests/*.test.js
```
