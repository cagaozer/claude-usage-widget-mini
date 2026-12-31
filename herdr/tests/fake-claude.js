// SPDX-License-Identifier: GPL-3.0-or-later
// Stand-ins for what Claude Code prints. Made-up accounts only.
export const auth = email => ({ code: 0, stdout: JSON.stringify({ loggedIn: true, email }), stderr: "" });
export const signedOut = { code: 1, stdout: '{"loggedIn":false}', stderr: "" };
export const report = rate_limits => ({ code: 0, stdout: JSON.stringify({ type: "assistant", usage_report: { session: {}, rate_limits } }), stderr: "" });
export const usage = (session, weekly, at = {}) => report({ limits: [
  { kind: "session", percent: session, resets_at: at.session ?? null },
  { kind: "weekly_all", percent: weekly, resets_at: at.weekly ?? null },
] });

/** A promise to settle by hand. */
export function held() {
  let resolve, reject;
  const promise = new Promise((a, b) => { resolve = a; reject = b; });
  return { promise, resolve, reject };
}
