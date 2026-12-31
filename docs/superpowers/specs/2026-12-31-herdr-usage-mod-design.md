# Herdr usage mod: design

Date: 2026-12-31. Status: approved by the owner 2026-12-31; the owner reports the usage command works on the laptop. Size: small change (one new folder).

## Intent

Show Claude plan usage in a small section of the Herdr desktop app's sidebar, for the
account used by the **selected space**. If Space A is a Windows machine logged in as
`claudeuser_a` and Space B a Linux machine logged in as `claudeuser_b`, selecting a
space shows that account's numbers. Neither account needs to be logged in on the
other machine.

First target: the owner's own Herdr on the laptop (Windows).

## Goals

- Selecting a space shows the usage of the Claude login on that space's machine.
- No second sign-in, and no setup on each machine beyond a logged-in Claude Code.
- An add-on only: everything lives in a new `herdr/` folder.

## Non-goals

- Changes to the Windows, macOS or Linux widgets, `core/`, the release or its version.
- The older terminal version of herdr.
- Several Claude logins on one machine (`CLAUDE_CONFIG_DIR`). Spaces on one machine
  share its default login.
- Publishing to herdr.dev/mods. Possible after the laptop trial.

## Must never happen

- One account's numbers shown under another account or space.
- The mod reading, storing or sending a Claude credential.
- A refresh spending plan usage.

## Approaches considered

1. **Status line script.** Documented by Anthropic, but needs setup on every machine and
   only updates while Claude Code is in use.
2. **Read Claude Code's saved login and call Anthropic.** Live, but handles an account
   token, uses an undocumented endpoint, and breaks this project's rule.
3. **Ask Claude Code for its `/usage` report. Chosen by the owner.** Live, uses the right
   login by itself, and the mod never sees the credential. Its data format is marked
   experimental, so it may change.

## How it works

`spaces()` gives the active space and its `machine` (null for the laptop itself). The mod
runs these there with Herdr's `exec(cmd, args, { on: machine })`:

    claude auth status
    claude -p /usage --safe-mode --no-session-persistence --max-budget-usd 0.01 --output-format stream-json --verbose

- The first gives `loggedIn` and `email`.
- The second gives `usage_report.rate_limits.limits[]`, each with `kind`, `percent`,
  `resets_at` and `scope`. The mod uses this data, not the report's text.
- `--safe-mode` skips the user's hooks, plugins and MCP servers. The budget is a guard in
  case a version treats `/usage` as a prompt.

| `kind` | Row |
|---|---|
| `session` | Session |
| `weekly_all` | Weekly |
| `weekly_scoped` | `<model name> wk`, only when present |

## What the user sees

    claudeuser_a@example.com
    Session  ██████░░░░  68%  1h 51m
    Weekly   ███░░░░░░░  31%  4d 5h

- Placed above the sidebar footer. Background and text follow the Herdr theme; bars are
  green, amber from 75 % and red from 90 %, as in the widget. Countdown wording matches too.
- Clicking the section refreshes it.

| Situation | Shown |
|---|---|
| First load | Loading… |
| Machine unreachable or command failed, with earlier numbers | Those numbers, greyed, and "Offline — retrying" |
| Same, without earlier numbers | "Can't reach this machine" |
| Claude Code not found | "Claude Code not found on this machine" |
| Not logged in | "Claude isn't logged in here" |
| Logged in, no plan limits reported | "No usage numbers available" (also when that machine has no internet) |
| Report missing or a different shape | "Usage format changed" |

## Refreshing

- Selecting a space shows that machine's last numbers at once, then refreshes them if they
  are over 60 s old.
- The selected space refreshes every 2 minutes, and not while the window is hidden.
- Only one request per machine runs at a time, with a 30 s limit.
- Results are stored under the machine that was asked, so a slow answer that arrives after
  a switch cannot appear under the wrong space.
- If the email changes, that machine's earlier numbers are dropped.
- Numbers and emails stay in memory only. Nothing is written to disk.

## Files

    herdr/README.md                        install, remove, limits
    herdr/mods/claude-space-usage/main.js  the view and refresh loop
    herdr/mods/claude-space-usage/usage.js parsing, rows, countdowns, colour levels (pure)
    herdr/mods/claude-space-usage/poller.js per-machine results and refresh rules
    herdr/mods/claude-space-usage/mod.json
    herdr/package.json                     marks the folder as ES modules for the tests
    herdr/tests/                           tests for usage.js and refresh rules, with fakes

## Installing (added after the laptop trial)

`herdr/install.ps1` and `herdr/install.sh` copy the mod, duplicate the layout in use, add the
section to the copy and switch to it. They never change the owner's own layout, and stop with
the line to add by hand if the layout has no `sidebar-footer`. The main README links to the mod.

## Checked so far (2026-12-31)

On this Linux machine with Claude Code 2.1.358:

- The usage command took 3.7 s and reported 0 tokens, 0 turns and $0.
- It returned session, weekly and one per-model limit as data.
- With an empty config folder, `auth status` said `loggedIn: false`.

Not checked: the call from the laptop through Herdr, and older Claude Code versions.

## Trying it on the laptop

1. Run both commands above in PowerShell. If the usage command returns no `usage_report`,
   stop and revisit the approach.
2. Copy the mod folder into `~/.config/herdr-app/mods/` (under the Windows user folder) and
   run `herdr-app check` on it.
3. Duplicate the current layout and add the section above the footer in the copy. The
   original layout stays as it was, so switching back undoes the trial.
4. Done when: a Windows space and a Linux space each show their own account's email and
   numbers matching `/usage` there; quick switching never mixes them; disconnecting the
   Linux machine greys its numbers.

## Left to the builder

Spacing, exact section height, and test layout.
