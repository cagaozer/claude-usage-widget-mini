// SPDX-License-Identifier: GPL-3.0-or-later
import { test } from "node:test";
import assert from "node:assert/strict";
import { formatRemaining, level, parseAuth, parseUsage } from "../mods/claude-space-usage/usage.js";

const report = rate_limits => JSON.stringify({ type: "assistant", usage_report: { session: {}, rate_limits } });
const line = limits => report({ limits });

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

test("skips a scoped limit without a model name, and an unreadable reset time", () => {
  const out = line([{ kind: "weekly_scoped", percent: 1, scope: null }, { kind: "session", percent: 5, resets_at: "soon" }]);
  assert.deepEqual(parseUsage(out).limits, [{ label: "Session", percent: 5, resetsAt: null }]);
});

test("tells no limits from a changed format", () => {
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
  assert.equal(parseAuth("null"), null);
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
