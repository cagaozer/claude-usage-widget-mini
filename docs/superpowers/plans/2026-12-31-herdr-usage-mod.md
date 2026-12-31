# Herdr Usage Mod Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Herdr sidebar section that shows Claude plan usage for the account logged in on the selected space's machine.

**Architecture:** `usage.js` turns command output into rows (pure). `poller.js` runs Claude Code through an injected `exec` and keeps one result per machine. `main.js` is the Herdr view: it picks the active space's machine, draws its result and asks the poller to refresh.

**Tech Stack:** JavaScript ES modules, Herdr's `herdr`, `gpui-kit` and `gpui-base` modules, `node --test` (Node 20.6+). No npm dependencies.

**Spec:** `docs/superpowers/specs/2026-12-31-herdr-usage-mod-design.md`

## Global Constraints

- Create files only under `herdr/`. Do not change `core/`, `windows/`, `macos/`, `linux/`, `linux-gui/`, the workflow or any version.
- Never read, store or send a Claude credential. Write nothing to disk; no `localStorage`, `setShared` or logging of emails or numbers.
- Usage command, exactly: `claude -p /usage --safe-mode --no-session-persistence --max-budget-usd 0.01 --output-format stream-json --verbose`. Account command: `claude auth status`.
- Mod files may import only `herdr`, `gpui-kit`, `gpui-base` and `./` files. No `setTimeout`, `setInterval` or top-level `await`.
- Every source file starts with `// SPDX-License-Identifier: GPL-3.0-or-later`.
- Work on branch `herdr-usage-mod`. Commit as the global git identity. Commit messages never mention Claude and carry no trailers.
- Tests use made-up accounts (`claudeuser_a@example.com`), never real output.

## Review Focus

1. Switching from A to B while A's request is running: B never shows A's email or numbers (Task 2).
2. The login on a machine changes and the next usage call fails: the old account's numbers are gone (Task 2).
3. Claude Code installed through npm on Windows, where only `claude.cmd` can be started: it still works (Task 2).
4. The sidebar folded to its 44 px rail: the section draws nothing instead of clipped text (Task 3).
5. A reset time that passes while numbers are stale, or is missing: "resetting…" or "—", never a negative time (Task 1).

---

### Task 1: Parsing and formatting

**Files:**
- Create: `herdr/package.json` containing `{ "private": true, "type": "module" }`
- Create: `herdr/mods/claude-space-usage/usage.js`
- Test: `herdr/tests/usage.test.js`

**Interfaces:**
- Produces:
  - `parseAuth(stdout: string): { loggedIn: boolean, email: string | null } | null` (null when not a JSON object with a boolean `loggedIn`)
  - `parseUsage(stdout: string): { kind: "limits", limits: Limit[] } | { kind: "none" } | { kind: "format" }`
  - `Limit = { label: string, percent: number, resetsAt: number | null }` (`resetsAt` in ms)
  - `formatRemaining(nowMs: number, resetsAt: number | null): string`
  - `level(percent: number): "green" | "amber" | "red"`

- [ ] **Step 1: Write the failing tests**

`line(limits)` in the test builds `JSON.stringify({ type: "assistant", usage_report: { session: {}, rate_limits: { limits } } })`.

```js
test("reads session, weekly and per-model limits, in that order", () => {
  const out = [JSON.stringify({ type: "system" }), line([
    { kind: "weekly_scoped", percent: 2, resets_at: null, scope: { model: { display_name: "Fable" } } },
    { kind: "weekly_all", percent: 31, resets_at: "2027-01-06T05:00:00+00:00", scope: null },
    { kind: "session", percent: 68, resets_at: "2026-12-31T18:00:00+00:00", scope: null },
  ])].join("\r\n");
  assert.deepEqual(parseUsage(out), { kind: "limits", limits: [
    { label: "Session", percent: 68, resetsAt: Date.UTC(2026, 11, 31, 18) },
    { label: "Weekly", percent: 31, resetsAt: Date.UTC(2027, 0, 6, 5) },
    { label: "Fable wk", percent: 2, resetsAt: null },
  ] });
});
test("skips non-JSON lines and unknown kinds", () => {
  const out = "Warning: x\n" + line([{ kind: "new_kind", percent: 1 }, { kind: "session", percent: 5, resets_at: null }]);
  assert.deepEqual(parseUsage(out).limits.map(l => l.label), ["Session"]);
});
test("tells no limits from a changed format", () => {
  const report = rate_limits => JSON.stringify({ type: "assistant", usage_report: { session: {}, rate_limits } });
  assert.equal(parseUsage(report(null)).kind, "none");
  assert.equal(parseUsage(report({ limits: null })).kind, "none");
  assert.equal(parseUsage(report({ limits: [] })).kind, "none");
  assert.equal(parseUsage(line([{ kind: "session", percent: "68" }])).kind, "format");
  assert.equal(parseUsage(line([{ kind: "new_kind", percent: 1 }])).kind, "format");
  assert.equal(parseUsage(JSON.stringify({ type: "result", result: "hi" })).kind, "format");
  assert.equal(parseUsage("").kind, "format");
});
test("reads the account", () => {
  assert.deepEqual(parseAuth('{"loggedIn":true,"email":"claudeuser_a@example.com"}'), { loggedIn: true, email: "claudeuser_a@example.com" });
  assert.deepEqual(parseAuth('{"loggedIn":false}'), { loggedIn: false, email: null });
  assert.equal(parseAuth("nope"), null);
  assert.equal(parseAuth("{}"), null);
});
test("countdowns match the widget", () => {
  const m = 60_000, f = ms => formatRemaining(0, ms);
  assert.deepEqual([f(112 * m), f((4 * 1440 + 370) * m), f(12.5 * m), f(40_000), f(0), f(-5000), f(null)],
    ["1h 52m", "4d 6h", "12m", "<1m", "resetting…", "resetting…", "—"]);
});
test("colour levels match the widget", () => {
  assert.deepEqual([74.9, 75, 89.9, 90, 130].map(level), ["green", "amber", "amber", "red", "red"]);
});
```

- [ ] **Step 2: Run** `node --test herdr/tests/usage.test.js`. Expected: FAIL, `usage.js` not found.
- [ ] **Step 3: Implement the four functions.** A malformed known kind (non-finite `percent`) makes the whole result `format`. An unparseable `resets_at` becomes null. A scoped limit with no model name is skipped.
- [ ] **Step 4: Run the same command.** Expected: all pass.
- [ ] **Step 5: Commit** `herdr/` with `feat(herdr): parse and format plan usage`.

### Task 2: Per-machine results

**Files:**
- Create: `herdr/mods/claude-space-usage/poller.js`
- Test: `herdr/tests/poller.test.js`

**Interfaces:**
- Consumes: `parseAuth`, `parseUsage`, `Limit` from Task 1.
- Produces: `class Poller { constructor({ exec, now }) }`, where `exec` has Herdr's signature and `now(): number` is in ms.
  - `get(machine: string | null): Result`; machines never asked return `{ state: "loading", email: null, limits: null }`
  - `isDue(machine, maxAgeMs: number): boolean`: false while a request runs; true if never tried or the last attempt finished more than `maxAgeMs` ago
  - `refresh(machine): Promise<void>`: never rejects; a second call while one runs returns the same promise
  - `Result = { state: "loading" | "ok" | "stale" | "unreachable" | "missing" | "signed-out" | "no-limits" | "format", email: string | null, limits: Limit[] | null }`

**Rules**
- Run the account command, then the usage command, each with `{ on: machine, timeout: 30_000 }`. The account command exits 1 when logged out, so read its stdout whatever the exit code.
- A rejection counts as "cannot start" when its message starts with `cannot start `, or when `machine` is null and the message does not contain `took longer`. Then try `claude.cmd` once, and use whichever name worked for both commands. If both cannot start: `missing`.
- Any other rejection, or a nonzero exit from the usage command, is a failure: `stale` with the earlier limits if the email is unchanged or unknown, otherwise `unreachable` with `limits: null`.
- `parseAuth` returning null, or `parseUsage` returning `format`: `format`. `none`: `no-limits`. All non-`ok`, non-`stale` states have `limits: null`.

- [ ] **Step 1: Write the failing tests.** The fake `exec(cmd, args, opts)` records calls and answers from a per-test function. One test each:

```js
"asks the given machine with the exact commands"  // calls deepEqual the two commands with { on: "linuxbox", timeout: 30000 }
"keeps machines apart when answers arrive out of order"
  // start refresh(null) with a held answer for claudeuser_a; finish refresh("linuxbox") as claudeuser_b
  // get(null).state === "loading"; get("linuxbox").email === "claudeuser_b@example.com"
  // release: get(null).email === "claudeuser_a@example.com"; linuxbox unchanged
"greys earlier numbers when the machine drops"     // ok, then exec rejects "connection lost": state "stale", same limits and email
"drops numbers when the account changed and usage fails" // state "unreachable", limits null, new email
"unreachable without earlier numbers"              // reject "connection lost" on "linuxbox": "unreachable"
"falls back to claude.cmd"                         // null machine, "claude" rejects "program not found": "ok", usage call used "claude.cmd"
"missing when neither starts"                      // "cannot start claude: No such file" on "linuxbox": "missing"
"a local timeout is not a missing program"         // null machine, "claude took longer than 30 s": "unreachable"
"signed out skips the usage command"               // stdout {"loggedIn":false}, code 1: "signed-out", exactly 1 call
"no limits and changed format"                     // "no-limits" and "format", limits null
"one request per machine, and isDue"
  // two refresh() calls while held: same promise, 1 account call; isDue false while running
  // finished at t=0: isDue(m, 60000) false at 60000, true at 60001; true for a machine never asked
```

- [ ] **Step 2: Run** `node --test herdr/tests/poller.test.js`. Expected: FAIL, `poller.js` not found.
- [ ] **Step 3: Implement `Poller`.** Key results in a `Map` by machine, so null (this computer) is its own key.
- [ ] **Step 4: Run** `node --test herdr/tests/*.test.js`. Expected: all pass.
- [ ] **Step 5: Commit** with `feat(herdr): keep usage per machine`.

### Task 3: The sidebar section and its README

**Files:**
- Create: `herdr/mods/claude-space-usage/main.js`, `herdr/mods/claude-space-usage/mod.json` (`{ "place": "none", "title": "Plan usage" }`), `herdr/README.md`
- Test: `herdr/tests/view.test.js`, `herdr/tests/stubs.js`, `herdr/tests/loader.js`

**Interfaces:**
- Consumes: `Poller`, `formatRemaining`, `level`.
- Produces: default export `ClaudeSpaceUsage extends View` with `init(props, cx)` and `render(cx)`.

**Behavior**
- The machine is `spaces().find(s => s.active)?.machine`. With no active space, draw an empty `div`.
- On `init`: `cx.timer.every(15_000, …)`. Each tick returns if `window()?.visible` is false; otherwise it refreshes when `isDue(machine, 120_000)` and calls `cx.notify()` so countdowns move.
- In `render`, when the machine differs from the last one drawn, refresh if `isDue(machine, 60_000)`. Refresh through `cx.spawn`, then `cx.notify()`. Do nothing in either place when `checking()`.
- Root `id("usage")` with `on_size_change`; below 160 px wide, draw an empty root. Clicking the root refreshes unless a request is running (`isDue(machine, -1)`).
- Rows: label, 10-cell-equivalent bar drawn as a filled `div` inside a track (fill clamped to 0–100 %), rounded percent (may exceed 100), countdown. Email above, truncated.
- Bar colours from the widget, by `settings().dark`: dark `#5CB85C` `#E0A030` `#E05545`; light `#2E7D32` `#A86200` `#C62828`. Everything else from `theme()`: `foreground`, `dim`, `border` for the track. When `stale`, bars and text use `dim`.

| State | Text |
|---|---|
| `loading` | `Loading…` |
| `stale` | rows, then `Offline — retrying` |
| `unreachable` | `Can't reach this machine` |
| `missing` | `Claude Code not found on this machine` |
| `signed-out` | `Claude isn't logged in here` |
| `no-limits` | `No usage numbers for this account` |
| `format` | `Usage format changed` |

- [ ] **Step 1: Write the stubs and failing tests.** `loader.js` resolves the three Herdr modules to `stubs.js` via `node:module` `register`. Stub elements are chainable and record `id`, children, `on_click` and `on_size_change`; the test's `text(el)` joins all text. Tests:

```js
"shows the selected space's account"   // A active: text has claudeuser_a@example.com, 68%, 1h 51m
"switching spaces switches accounts"   // B active and still loading: "Loading…", no claudeuser_a, no 68%; after it answers: claudeuser_b, 74%
"switching back shows the last numbers at once" // text has 68% before any new answer
"each state has its text"              // table-driven over the table above
"draws nothing on the folded rail"     // on_size_change({ width: 44 }): text is ""
"no active space draws nothing"
"a hidden window does not poll"        // tick at t=121 s with visible false: 0 new calls; visible true: refreshes
"a click refreshes, but not twice at once"
"a check run starts no commands"       // checking() true: 0 exec calls
```

- [ ] **Step 2: Run** `node --test herdr/tests/view.test.js`. Expected: FAIL, `main.js` not found.
- [ ] **Step 3: Implement `main.js`.**
- [ ] **Step 4: Run** `node --test herdr/tests/*.test.js`. Expected: all pass. Then `git diff --stat main -- . ':!herdr' ':!docs/superpowers'` prints nothing.
- [ ] **Step 5: Write `herdr/README.md`.** Cover: what it shows; that it runs the two commands on each space's machine and reads no credentials; that the data format is experimental; that spaces on one machine share an account; how to run the tests; and install and removal:
  1. Copy `mods/claude-space-usage` to `~/.config/herdr-app/mods/` (Windows: `%USERPROFILE%\.config\herdr-app\mods\`).
  2. `herdr-app check` on that folder.
  3. "Duplicate layout" from Herdr's command palette, then in the copy's file under `layouts/` add this just before the `sidebar-footer` block:

     ```json
     { "id": "plan-usage", "type": "block", "size": { "px": 100 }, "min": 60, "content": { "mod": "claude-space-usage" } },
     ```
  4. To remove: switch back to the original layout, then delete the copy and the mod folder.
- [ ] **Step 6: Commit** with `feat(herdr): sidebar section for plan usage`.

### Task 4: Trial on the laptop (with the owner)

**Files:** none, unless the trial finds a defect. A defect gets a failing test in the owning task's test file first.

- [ ] **Step 1:** The owner installs it by the README. Expected: `herdr-app check` exits 0.
- [ ] **Step 2:** Select a Windows space, then a Linux space. Expected: each shows its own email, and percentages matching `/usage` in Claude Code there.
- [ ] **Step 3:** Switch between them quickly several times. Expected: an email never appears with the other account's numbers.
- [ ] **Step 4:** Disconnect the Linux machine. Expected: its numbers turn grey with `Offline — retrying`.
- [ ] **Step 5:** Fold the sidebar. Expected: the section is blank on the rail and returns when unfolded.
