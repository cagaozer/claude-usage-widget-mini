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

/** Herdr only gives a message. On this computer anything but a timeout means it didn't start. */
function cannotStart(machine, error) {
  const message = String(error?.message ?? error);
  return message.startsWith("cannot start ") || (machine === null && !message.includes("took longer"));
}

export class Poller {
  constructor({ exec, now }) {
    this.exec = exec;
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

  /** Never rejects: every failure is a Result. */
  async ask(machine) {
    const options = { on: machine, timeout: TIMEOUT };
    let command = "claude", answer;
    try {
      try {
        answer = await this.exec(command, AUTH, options);
      } catch (error) {
        if (!cannotStart(machine, error)) throw error;
        command = "claude.cmd"; // npm's launcher on Windows
        answer = await this.exec(command, AUTH, options);
      }
    } catch (error) {
      return cannotStart(machine, error) ? { ...EMPTY, state: "missing" } : this.failed(machine, null);
    }

    // Logged out exits 1 but still prints its JSON.
    const account = parseAuth(answer.stdout);
    if (!account) return { ...EMPTY, state: "format" };
    if (!account.loggedIn) return { ...EMPTY, state: "signed-out" };

    const { email } = account;
    try {
      answer = await this.exec(command, USAGE, options);
    } catch {
      return this.failed(machine, email);
    }
    if (answer.code !== 0) return this.failed(machine, email);
    const usage = parseUsage(answer.stdout);
    if (usage.kind === "limits") return { state: "ok", email, limits: usage.limits };
    return { state: usage.kind === "none" ? "no-limits" : "format", email, limits: null };
  }

  /** Keeps earlier numbers, unless they belong to another account. `email` null: unknown. */
  failed(machine, email) {
    const last = this.get(machine);
    if (last.limits && (email === null || email === last.email)) return { ...last, state: "stale" };
    return { state: "unreachable", email: email ?? last.email, limits: null };
  }
}
