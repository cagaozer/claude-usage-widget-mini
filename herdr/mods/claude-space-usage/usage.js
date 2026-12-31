// SPDX-License-Identifier: GPL-3.0-or-later
// Reads Claude Code's output, and formats it as the desktop widget does. Pure.

function json(text) {
  try { return JSON.parse(text); } catch { return null; }
}

/** `claude auth status`: null when it isn't the JSON we know. */
export function parseAuth(stdout) {
  const v = json(stdout);
  if (typeof v?.loggedIn !== "boolean") return null;
  return { loggedIn: v.loggedIn, email: typeof v.email === "string" ? v.email : null };
}

const ORDER = ["session", "weekly_all", "weekly_scoped"];

function label(limit) {
  if (limit.kind === "session") return "Session";
  if (limit.kind === "weekly_all") return "Weekly";
  const model = limit.scope?.model?.display_name;
  return model ? `${model} wk` : null;
}

/** `claude -p /usage --output-format stream-json`: one JSON object per line. */
export function parseUsage(stdout) {
  const report = stdout.split("\n").map(json).find(v => v?.usage_report)?.usage_report;
  if (!report || report.rate_limits === undefined) return { kind: "format" };
  const raw = report.rate_limits?.limits ?? [];
  if (!Array.isArray(raw)) return { kind: "format" };
  if (raw.length === 0) return { kind: "none" };

  const known = raw.filter(l => ORDER.includes(l?.kind));
  if (known.some(l => !Number.isFinite(l.percent))) return { kind: "format" };
  const limits = known
    .sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind))
    .map(l => {
      const at = typeof l.resets_at === "string" ? Date.parse(l.resets_at) : NaN;
      return { label: label(l), percent: l.percent, resetsAt: Number.isNaN(at) ? null : at };
    })
    .filter(l => l.label);
  return limits.length ? { kind: "limits", limits } : { kind: "format" };
}

export function formatRemaining(nowMs, resetsAt) {
  if (resetsAt === null) return "—";
  const secs = Math.floor((resetsAt - nowMs) / 1000);
  if (secs <= 0) return "resetting…";
  const d = Math.floor(secs / 86_400), h = Math.floor(secs % 86_400 / 3600), m = Math.floor(secs % 3600 / 60);
  if (d) return `${d}d ${h}h`;
  if (h) return `${h}h ${m}m`;
  return m ? `${m}m` : "<1m";
}

export function level(percent) {
  return percent >= 90 ? "red" : percent >= 75 ? "amber" : "green";
}
