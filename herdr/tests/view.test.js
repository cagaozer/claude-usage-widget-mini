// SPDX-License-Identifier: GPL-3.0-or-later
import { beforeEach, mock, test } from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";
import { fake } from "./stubs.js";
import { auth, held, report, signedOut, usage } from "./fake-claude.js";

register("./loader.js", import.meta.url);
const { default: Usage } = await import("../mods/claude-space-usage/main.js");

const A = "claudeuser_a@example.com", B = "claudeuser_b@example.com";
const T0 = Date.UTC(2026, 11, 31, 12), MIN = 60_000;
const at = { session: new Date(T0 + 111 * MIN).toISOString(), weekly: new Date(T0 + (4 * 1440 + 300) * MIN).toISOString() };
const isAuth = args => args[0] === "auth";
const answers = { // by machine: null is this computer
  a: args => isAuth(args) ? auth(A) : usage(68, 31, at),
  b: args => isAuth(args) ? auth(B) : usage(22, 74, at),
};

let calls;
beforeEach(() => {
  mock.timers.reset();
  mock.timers.enable({ apis: ["Date"], now: T0 });
  calls = 0;
  Object.assign(fake, { dark: true, zoom: 1, visible: true, checking: false });
  select("a");
  respond((args, on) => answers[on === null ? "a" : "b"](args));
});

function select(name) {
  fake.spaces = [{ id: "1", machine: null, active: name === "a" }, { id: "2", machine: "linuxbox", active: name === "b" }];
}
function respond(answer) {
  fake.exec = async (_cmd, args, { on }) => { calls++; return answer(args, on); };
}
/** Lets every started request finish. */
const settle = () => new Promise(done => setImmediate(done));

function mount() {
  let tick;
  const cx = { notified: 0, notify() { this.notified++; }, spawn(body) { body(cx); }, timer: { every(_ms, fn) { tick = () => fn(cx); } } };
  const view = new Usage();
  view.init({}, cx);
  return { cx, render: () => view.render(cx), tick: () => tick() };
}
const text = el => typeof el === "object" ? el.kids.map(text).filter(Boolean).join(" ") : String(el);
const all = el => typeof el === "object" ? [el, ...el.kids.flatMap(all)] : [];

test("shows the selected space's account", async () => {
  const m = mount();
  assert.match(text(m.render()), /Loading…/);
  await settle();
  assert.ok(m.cx.notified > 0, "redraws when the answer arrives");
  assert.equal(text(m.render()), `${A} Session 68% 1h 51m Weekly 31% 4d 5h`);
});

test("switching spaces switches accounts, and back shows the last numbers at once", async () => {
  const m = mount();
  m.render(); await settle();
  const slow = held();
  respond((args, on) => on === "linuxbox" && isAuth(args) ? slow.promise : answers[on === null ? "a" : "b"](args));
  select("b");
  const loading = text(m.render());
  assert.match(loading, /Loading…/);
  assert.doesNotMatch(loading, /claudeuser_a|68%/);
  slow.resolve(auth(B)); await settle();
  assert.match(text(m.render()), /claudeuser_b@example\.com .*22% .*74%/);
  select("a");
  assert.match(text(m.render()), /claudeuser_a@example\.com .*68%/);
});

test("switching back refreshes only numbers over a minute old", async () => {
  const m = mount();
  m.render(); await settle();
  select("b"); m.render(); await settle();
  let before = calls;
  select("a"); m.render(); await settle();
  assert.equal(calls, before);
  select("b"); m.render();
  mock.timers.setTime(T0 + 61_000);
  before = calls;
  select("a"); m.render(); await settle();
  assert.equal(calls, before + 3);
});

test("each state has its text", async () => {
  const fail = message => { throw new Error("`herdr.exec`: " + message); };
  const cases = [
    [() => fail("connection lost"), "Can't reach this machine"],
    [() => fail("cannot start claude: No such file"), "Claude Code not found on this machine"],
    [() => signedOut, "Claude isn't logged in here"],
    [args => isAuth(args) ? auth(B) : report(null), `${B} No usage numbers available`],
    [args => isAuth(args) ? auth(B) : { code: 0, stdout: "", stderr: "" }, `${B} Usage format changed`],
  ];
  select("b");
  for (const [answer, expected] of cases) {
    respond(answer);
    const m = mount();
    m.render(); await settle();
    assert.equal(text(m.render()), expected);
  }
});

test("stale numbers are grey and say so", async () => {
  const m = mount();
  select("b"); m.render(); await settle();
  assert.ok(all(m.render()).some(el => el.styles.bg === "#5CB85C"));
  respond(() => { throw new Error("connection lost"); });
  mock.timers.setTime(T0 + 121_000);
  m.tick(); await settle();
  const root = m.render();
  assert.match(text(root), /22% .*74% .*Offline — retrying$/);
  const colours = all(root).flatMap(el => [el.styles.bg, el.styles.text_color]);
  assert.ok(!colours.includes("#5CB85C") && !colours.includes("#foreground"));
});

test("bars follow the level, the theme and 0 to 100 percent", async () => {
  respond(args => isAuth(args) ? auth(A) : usage(130, 75));
  const bars = root => all(root).filter(el => /^#[0-9A-F]{6}$/.test(el.styles.bg)).map(el => [el.styles.bg, el.styles.w]);
  const m = mount();
  m.render(); await settle();
  assert.deepEqual(bars(m.render()), [["#E05545", "100%"], ["#E0A030", "75%"]]);
  assert.match(text(m.render()), /130%/);
  fake.dark = false;
  assert.deepEqual(bars(m.render()).map(b => b[0]), ["#C62828", "#A86200"]);
});

test("draws nothing on the folded rail, at any zoom", async () => {
  const m = mount();
  const root = m.render(); await settle();
  root.handlers.on_size_change({ width: 44, height: 100 }, m.cx);
  const folded = m.render();
  assert.equal(text(folded), "");
  folded.handlers.on_size_change({ width: 268, height: 100 }, m.cx);
  assert.match(text(m.render()), /68%/);
  fake.zoom = 2;
  m.render().handlers.on_size_change({ width: 268, height: 100 }, m.cx);
  assert.equal(text(m.render()), "", "134 px wide once zoom is taken out");
});

test("no active space draws nothing", async () => {
  fake.spaces = [];
  const m = mount();
  assert.equal(text(m.render()), "");
  m.tick(); await settle();
  assert.equal(calls, 0);
});

test("a hidden window does not poll", async () => {
  const m = mount();
  m.render(); await settle();
  const before = calls;
  mock.timers.setTime(T0 + 121_000);
  fake.visible = false;
  m.tick(); await settle();
  assert.equal(calls, before);
  fake.visible = true;
  m.tick(); await settle();
  assert.equal(calls, before + 3);
});

test("a tick moves the countdowns without asking again", async () => {
  const m = mount();
  m.render(); await settle();
  const before = calls;
  mock.timers.setTime(T0 + MIN);
  m.cx.notified = 0;
  m.tick(); await settle();
  assert.equal(calls, before);
  assert.equal(m.cx.notified, 1);
  assert.match(text(m.render()), /1h 50m/);
});

test("a click refreshes, but not twice at once", async () => {
  const m = mount();
  m.render(); await settle();
  const before = calls, click = m.render().handlers.on_click;
  click({}, m.cx); click({}, m.cx);
  await settle();
  assert.equal(calls, before + 3);
});

test("a check run starts no commands", async () => {
  fake.checking = true;
  const m = mount();
  m.render(); m.tick(); await settle();
  assert.equal(calls, 0);
});
