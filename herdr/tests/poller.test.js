// SPDX-License-Identifier: GPL-3.0-or-later
import { test } from "node:test";
import assert from "node:assert/strict";
import { Poller } from "../mods/claude-space-usage/poller.js";
import { auth, held, report, signedOut, usage } from "./fake-claude.js";

const A = "claudeuser_a@example.com", B = "claudeuser_b@example.com";
const isAuth = args => args[0] === "auth";

/** A poller whose exec answers from `answer(cmd, args, opts)`; both can be changed later. */
function setup(answer) {
  const t = { calls: [], time: 0, answer };
  t.poller = new Poller({
    now: () => t.time,
    exec: async (cmd, args, opts) => { t.calls.push([cmd, args, opts]); return t.answer(cmd, args, opts); },
  });
  return t;
}
// Herdr puts the function name before every message.
const fail = message => { throw new Error("`herdr.exec`: " + message); };

test("a machine never asked is loading", () => {
  assert.deepEqual(setup().poller.get("linuxbox"), { state: "loading", email: null, limits: null });
});

test("asks the given machine with the exact commands", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  const opts = { on: "linuxbox", timeout: 30_000 };
  assert.deepEqual(t.calls, [
    ["claude", ["auth", "status"], opts],
    ["claude", ["-p", "/usage", "--safe-mode", "--no-session-persistence", "--max-budget-usd", "0.01", "--output-format", "stream-json", "--verbose"], opts],
    ["claude", ["auth", "status"], opts],
  ]);
  const r = t.poller.get("linuxbox");
  assert.deepEqual([r.state, r.email, r.limits.map(l => l.percent)], ["ok", A, [68, 31]]);
});

test("keeps machines apart when answers arrive out of order", async () => {
  const slow = held();
  const t = setup((_c, args, { on }) => on === null
    ? isAuth(args) ? slow.promise : usage(68, 31)
    : isAuth(args) ? auth(B) : usage(22, 74));
  const first = t.poller.refresh(null);
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get(null).state, "loading");
  assert.equal(t.poller.get("linuxbox").email, B);
  const before = t.poller.get("linuxbox");
  slow.resolve(auth(A));
  await first;
  assert.equal(t.poller.get(null).email, A);
  assert.equal(t.poller.get(null).limits[0].percent, 68);
  assert.deepEqual(t.poller.get("linuxbox"), before);
});

test("greys earlier numbers when the machine drops", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  const { limits } = t.poller.get("linuxbox");
  t.answer = () => fail("connection lost");
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "stale", email: A, limits });
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "stale", "a second failure keeps them");
});

test("greys earlier numbers when only the usage command fails", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  t.answer = (_c, args) => isAuth(args) ? auth(A) : { code: 1, stdout: "", stderr: "x" };
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "stale");
});

test("drops numbers when the account changed and usage fails", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  t.answer = (_c, args) => isAuth(args) ? auth(B) : fail("connection lost");
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "unreachable", email: B, limits: null });
});

test("unreachable without earlier numbers", async () => {
  const t = setup(() => fail("connection lost"));
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "unreachable", email: null, limits: null });
});

test("falls back to claude.cmd", async () => {
  const t = setup((cmd, args) => cmd === "claude" ? fail("program not found") : isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh(null);
  assert.equal(t.poller.get(null).state, "ok");
  assert.deepEqual(t.calls.map(c => c[0]), ["claude", "claude.cmd", "claude.cmd", "claude.cmd"]);
});

test("falls back to claude.cmd on another machine", async () => {
  const t = setup((cmd, args) => cmd === "claude" ? fail("cannot start claude: program not found") : isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("winbox");
  assert.equal(t.poller.get("winbox").state, "ok");
});

test("finds an install that isn't on PATH", async () => {
  const t = setup((cmd, args) => {
    if (cmd !== "sh") fail(`cannot start ${cmd}: No such file or directory (os error 2)`);
    assert.equal(args[0], "-c");
    assert.match(args[1], /\$HOME\/\.local\/bin.*exec claude "\$@"/);
    return args[3] === "auth" ? auth(A) : usage(68, 31);
  });
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "ok");
});

test("finds the native Windows install on this computer", async () => {
  const exe = "C:\\Users\\a/.local/bin/claude.exe";
  const t = setup((cmd, args) => cmd !== exe ? fail(`cannot run ${cmd}: program not found`) : isAuth(args) ? auth(A) : usage(68, 31));
  t.poller.home = "C:\\Users\\a";
  await t.poller.refresh(null);
  assert.equal(t.poller.get(null).state, "ok");
  await t.poller.refresh("linuxbox");
  assert.ok(!t.calls.some(c => c[0] === exe && c[2].on !== null), "this computer's path is never tried elsewhere");
});

test("exit code 127 means not found", async () => {
  const t = setup(() => ({ code: 127, stdout: "", stderr: "not found" }));
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "missing");
});

test("missing when neither starts", async () => {
  const t = setup(cmd => fail(`cannot start ${cmd}: No such file or directory (os error 2)`));
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "missing", email: null, limits: null });
});

test("a local timeout is not a missing program", async () => {
  const t = setup(() => fail("claude took longer than 30 s and was stopped"));
  await t.poller.refresh(null);
  assert.equal(t.poller.get(null).state, "unreachable");
  assert.equal(t.calls.length, 1);
});

test("a failed account command keeps earlier numbers, greyed", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  t.answer = () => ({ code: 1, stdout: "", stderr: "x" });
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "stale");
});

test("drops numbers when the new login has no email", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  t.answer = (_c, args) => isAuth(args) ? auth(undefined) : fail("connection lost");
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "unreachable", email: null, limits: null });
});

test("asks again when the login changes during a request", async () => {
  let login = A;
  const t = setup((_c, args) => {
    if (isAuth(args)) return auth(login);
    login = B; // the switch lands before the numbers are read
    return usage(22, 74);
  });
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").email, B);
});

test("no internet on the machine keeps earlier numbers, greyed", async () => {
  // Claude Code then exits 0 with `limits: null`.
  const t = setup((_c, args) => isAuth(args) ? auth(A) : usage(68, 31));
  await t.poller.refresh("linuxbox");
  t.answer = (_c, args) => isAuth(args) ? auth(A) : report({ limits: null });
  await t.poller.refresh("linuxbox");
  assert.equal(t.poller.get("linuxbox").state, "stale");
  t.answer = (_c, args) => isAuth(args) ? auth(B) : report({ limits: null });
  await t.poller.refresh("linuxbox");
  assert.deepEqual(t.poller.get("linuxbox"), { state: "no-limits", email: B, limits: null });
});

test("signed out skips the usage command", async () => {
  const t = setup(() => signedOut);
  await t.poller.refresh(null);
  assert.deepEqual(t.poller.get(null), { state: "signed-out", email: null, limits: null });
  assert.equal(t.calls.length, 1);
});

test("no limits and changed format", async () => {
  const t = setup((_c, args) => isAuth(args) ? auth(A) : report(null));
  await t.poller.refresh(null);
  assert.deepEqual(t.poller.get(null), { state: "no-limits", email: A, limits: null });
  t.answer = (_c, args) => isAuth(args) ? auth(A) : { code: 0, stdout: "hello", stderr: "" };
  await t.poller.refresh(null);
  assert.deepEqual(t.poller.get(null), { state: "format", email: A, limits: null });
  t.answer = () => ({ code: 0, stdout: "hello", stderr: "" });
  await t.poller.refresh(null);
  assert.deepEqual(t.poller.get(null), { state: "format", email: null, limits: null });
});

test("one request per machine, and isDue", async () => {
  const slow = held();
  const t = setup((_c, args) => isAuth(args) ? slow.promise : usage(68, 31));
  assert.equal(t.poller.isDue("linuxbox", 60_000), true);
  const one = t.poller.refresh("linuxbox"), two = t.poller.refresh("linuxbox");
  assert.equal(one, two);
  assert.equal(t.calls.length, 1);
  assert.equal(t.poller.isDue("linuxbox", -1), false);
  slow.resolve(auth(A));
  await one;
  t.time = 60_000;
  assert.equal(t.poller.isDue("linuxbox", 60_000), false);
  t.time = 60_001;
  assert.equal(t.poller.isDue("linuxbox", 60_000), true);
  assert.equal(t.poller.isDue(null, 60_000), true);
});
