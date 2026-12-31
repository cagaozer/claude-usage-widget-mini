// SPDX-License-Identifier: GPL-3.0-or-later
// Asks Claude Code on a machine for its account and plan usage, and keeps the latest
// result per machine. An answer is stored under the machine that was asked, so it can't
// show up under another space. In memory only.
import { parseAuth, parseUsage } from "./usage.js";

const TIMEOUT = 30_000;
const AUTH = ["auth", "status"];
// --safe-mode skips the user's hooks, plugins and MCP servers. The budget is a guard in
// case a version of Claude Code takes /usage for a prompt.
const USAGE = ["-p", "/usage", "--safe-mode", "--no-session-persistence", "--max-budget-usd", "0.01",
  "--output-format", "stream-json", "--verbose"];

const EMPTY = { state: "loading", email: null, limits: null };

// Herdr may run programs without the PATH a terminal has, so look where installers put it.
const SHELL = `PATH="$HOME/.local/bin:$HOME/.claude/local:/opt/homebrew/bin:/usr/local/bin:$PATH"; exec claude "$@"`;

/** Ways to start Claude Code, in order: a program and its leading arguments. */
function launchers(machine, home) {
  const list = [["claude", []], ["claude.cmd", []]]; // .cmd: npm's launcher on Windows
  if (machine === null && home) list.push([`${home}/.local/bin/claude.exe`, []]);
  list.push(["sh", ["-c", SHELL, "sh"]]);
  return list;
}

/** Herdr only gives a message. On this computer anything but a timeout means it didn't start. */
function cannotStart(machine, error) {
  const message = String(error?.message ?? error);
  return message.includes("cannot start ") || (machine === null && !message.includes("took longer"));
}

export class Poller {
  constructor({ exec, now, home = null }) {
    this.exec = exec;
    this.home = home; // this computer's home folder
    this.now = now;
    this.results = new Map(); // machine (null: this computer) → Result
    this.finished = new Map(); // machine → when the last attempt ended
    this.running = new Map(); // machine → its promise
  }

  get(machine) {
    return this.results.get(machine) ?? EMPTY;
  }

  isDue(machine, maxAgeMs) {
    if (this.running.has(machine)) return false;
    const at = this.finished.get(machine);
    return at === undefined || this.now() - at > maxAgeMs;
  }

  refresh(machine) {
    const running = this.running.get(machine);
    if (running) return running;
    const request = this.ask(machine).then(result => {
      this.results.set(machine, result);
      this.finished.set(machine, this.now());
      this.running.delete(machine);
    });
    this.running.set(machine, request);
    return request;
  }

  /** Starts Claude Code the first way that works: its answer and that way, or null. */
  async start(machine, args) {
    for (const [command, leading] of launchers(machine, this.home)) {
      const run = args => this.exec(command, [...leading, ...args], { on: machine, timeout: TIMEOUT });
      try {
        const answer = await run(args);
        if (answer.code !== 127) return { answer, run }; // 127: a shell or env didn't find it
      } catch (error) {
        if (!cannotStart(machine, error)) throw error;
      }
    }
    return null;
  }

  /** Never rejects: every failure is a Result. */
  async ask(machine) {
    let account; // undefined until the machine has said who is logged in
    try {
      const started = await this.start(machine, AUTH);
      if (!started) return { ...EMPTY, state: "missing" };
      const { answer, run } = started;
      // Logged out exits 1 but still prints its JSON.
      const first = parseAuth(answer.stdout);
      if (!first) return answer.code === 0 ? { ...EMPTY, state: "format" } : this.failed(machine);
      if (!first.loggedIn) return { ...EMPTY, state: "signed-out" };
      account = first;

      const report = await run(USAGE);
      if (report.code !== 0) return this.failed(machine, account);
      // The numbers carry no name, so make sure the login didn't change meanwhile.
      const second = parseAuth((await run(AUTH)).stdout);
      if (!second) return this.failed(machine, account);
      if (!second.loggedIn || second.email !== account.email) return this.ask(machine);

      const { email } = account;
      const usage = parseUsage(report.stdout);
      if (usage.kind === "limits") return { state: "ok", email, limits: usage.limits };
      if (usage.kind === "format") return { state: "format", email, limits: null };
      // Also what Claude Code says when it can't reach the internet.
      const last = this.failed(machine, account);
      return last.limits ? last : { state: "no-limits", email, limits: null };
    } catch {
      return this.failed(machine, account);
    }
  }

  /** Keeps earlier numbers, unless they belong to another account. No `account`: unknown. */
  failed(machine, account) {
    const last = this.get(machine);
    if (last.limits && (!account || account.email === last.email)) return { ...last, state: "stale" };
    return { state: "unreachable", email: account ? account.email : last.email, limits: null };
  }
}
