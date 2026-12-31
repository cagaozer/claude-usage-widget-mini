// SPDX-License-Identifier: GPL-3.0-or-later
// A sidebar section with the Claude plan usage of the selected space's machine.
import { View, div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { checking, exec, home, settings, spaces, theme, window } from "herdr";
import { Poller } from "./poller.js";
import { formatRemaining, level } from "./usage.js";

const TICK = 15_000; // moves the countdowns, and looks whether a refresh is due
const EVERY = 120_000;
const ON_SELECT = 60_000;
const MIN_WIDTH = 160; // narrower is the folded sidebar's rail

// The desktop widget's colours.
const DARK = { green: "#5CB85C", amber: "#E0A030", red: "#E05545" };
const LIGHT = { green: "#2E7D32", amber: "#A86200", red: "#C62828" };

const MESSAGES = {
  loading: "Loading…",
  unreachable: "Can't reach this machine",
  missing: "Claude Code not found on this machine",
  "signed-out": "Claude isn't logged in here",
  "no-limits": "No usage numbers available",
  format: "Usage format changed",
};

/** The selected space's machine: null is this computer, undefined no space. */
const selected = () => spaces().find(s => s.active)?.machine;

export default class ClaudeSpaceUsage extends View {
  init(_props, cx) {
    this.poller = new Poller({ exec, now: () => Date.now(), home: home() });
    this.shown = undefined; // the machine last drawn
    this.width = null;
    cx.timer.every(TICK, cx => {
      if (window()?.visible === false) return;
      this.refresh(cx, EVERY);
      cx.notify();
    });
  }

  /** Asks the selected machine again if its last answer is older than `maxAge`. */
  refresh(cx, maxAge) {
    const machine = selected();
    if (checking() || machine === undefined || !this.poller.isDue(machine, maxAge)) return;
    cx.spawn(async cx => {
      await this.poller.refresh(machine);
      cx.notify();
    });
  }

  row(limit, stale, t) {
    const colour = stale ? t.dim : (settings().dark ? DARK : LIGHT)[level(limit.percent)];
    const fill = Math.min(100, Math.max(0, limit.percent));
    return h_flex().h(18).gap(8).items_center().text_color(stale ? t.dim : t.foreground)
      .child(div().w(58).flex_none().truncate().child(limit.label))
      .child(div().flex_1().min_w(0).h(5).rounded(2).bg(t.border)
        .child(div().h(5).rounded(2).bg(colour).w(`${fill}%`)))
      .child(div().w(34).flex_none().text_right().child(`${Math.round(limit.percent)}%`))
      .child(div().w(62).flex_none().text_right().text_color(t.dim).child(formatRemaining(Date.now(), limit.resetsAt)));
  }

  render(cx) {
    const machine = selected();
    if (machine !== this.shown) {
      this.shown = machine;
      this.refresh(cx, ON_SELECT);
    }
    const t = theme();
    const root = v_flex().id("usage").size_full().min_h(0).overflow_hidden()
      .on_size_change(({ width }, cx) => {
        this.width = width / (settings().zoom || 1); // sizes come in window pixels
        cx.notify();
      });
    if (machine === undefined || (this.width !== null && this.width < MIN_WIDTH)) return root;

    const { state, email, limits } = this.poller.get(machine);
    const stale = state === "stale";
    const note = text => div().text_color(t.dim).truncate().child(text);
    return root.px(16).py(8).gap(2).text_size(11.5).cursor_pointer()
      .border_t(1).border_color(t.border)
      .on_click((_event, cx) => this.refresh(cx, -1))
      .when(Boolean(email), el => el.child(note(email)))
      .children((limits ?? []).map(l => this.row(l, stale, t)))
      .when(!limits, el => el.child(note(MESSAGES[state])))
      .when(stale, el => el.child(note("Offline — retrying")));
  }
}
