// SPDX-License-Identifier: GPL-3.0-or-later
// Runs install.sh, and install.ps1 where PowerShell is found (or $PWSH names it).
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url)), root = join(here, "..");
const pwsh = [process.env.PWSH, "pwsh"].find(p => p && spawnSync(p, ["-NoProfile", "-c", "1"]).status === 0);
const scripts = [["install.sh", ["sh", join(root, "install.sh")], process.platform === "win32"],
  ["install.ps1", [pwsh, "-NoProfile", "-File", join(root, "install.ps1")], !pwsh]];

const LAYOUT = JSON.stringify({ id: "root", type: "row", children: [
  { id: "sidebar", type: "column", children: [
    { id: "agents", type: "block", content: { mod: "sheet-side" } },
    { id: "sidebar-footer", type: "block", size: { px: 32 }, content: { mod: "sheet-side", props: { part: "foot" } } },
  ] },
] }, null, 2);

for (const [name, [command, ...args], skip] of scripts) {
  const it = (title, body) => test(`${name}: ${title}`, { skip }, t => {
    const dir = mkdtempSync(join(tmpdir(), "herdr mod ")), home = join(dir, "home"), bin = join(dir, "bin");
    t.after(() => rmSync(dir, { recursive: true }));
    mkdirSync(join(home, "layouts"), { recursive: true });
    mkdirSync(bin);
    symlinkSync(join(here, "fake-herdr.js"), join(bin, "herdr-app"));
    const layout = n => join(home, "layouts", `${n}.json`);
    const put = (n, text = LAYOUT) => writeFileSync(layout(n), text);
    put("mine");
    const show = n => writeFileSync(join(home, "shown"), n);
    show("mine");
    body({
      home, put, show, layout,
      read: n => readFileSync(layout(n), "utf8"),
      shown: () => readFileSync(join(home, "shown"), "utf8"),
      ids: n => JSON.parse(readFileSync(layout(n), "utf8")).children[0].children.map(c => c.id),
      run: (env = {}, path = bin) => {
        const r = spawnSync(command, args, { encoding: "utf8", env: { ...process.env, PATH: `${path}:${process.env.PATH}`, HERDR_APP_HOME: home, ...env } });
        return { code: r.status, out: r.stdout + r.stderr };
      },
    });
  });

  it("adds the section to a copy and leaves the layout alone", h => {
    const r = h.run();
    assert.equal(r.code, 0, r.out);
    assert.deepEqual(h.ids("mine-usage"), ["agents", "plan-usage", "sidebar-footer"]);
    const added = JSON.parse(h.read("mine-usage")).children[0].children[1];
    assert.deepEqual(added, { id: "plan-usage", type: "block", size: { px: 116 }, min: 60, content: { mod: "claude-space-usage" } });
    assert.equal(h.read("mine"), LAYOUT);
    assert.equal(h.shown(), "mine-usage");
    for (const f of ["main.js", "poller.js", "usage.js", "mod.json"]) assert.ok(existsSync(join(h.home, "mods/claude-space-usage", f)), f);
    assert.match(r.out, /mine-usage/);
  });

  it("finds the footer whatever the order of its fields", h => {
    const tree = JSON.parse(LAYOUT), list = tree.children[0].children;
    const { id, ...rest } = list[1];
    list[1] = { content: rest.content, ...rest, id };
    h.put("mine", JSON.stringify(tree, null, 2));
    const r = h.run();
    assert.equal(r.code, 0, r.out);
    assert.deepEqual(h.ids("mine-usage"), ["agents", "plan-usage", "sidebar-footer"]);
  });

  it("run again only updates the mod", h => {
    h.run();
    const before = h.read("mine-usage"), old = join(h.home, "mods/claude-space-usage/old.js");
    writeFileSync(old, "");
    const r = h.run();
    assert.equal(r.code, 0, r.out);
    assert.equal(h.read("mine-usage"), before);
    assert.ok(!existsSync(h.layout("mine-usage-usage")) && !existsSync(old));
  });

  it("run from the original layout goes back to the earlier copy", h => {
    h.run();
    h.show("mine");
    assert.equal(h.run().code, 0);
    assert.equal(h.shown(), "mine-usage");
    assert.ok(!existsSync(h.layout("mine-usage-2")));
  });

  it("does not take a name that is in use", h => {
    h.put("mine-usage", "{}");
    assert.equal(h.run().code, 0);
    assert.equal(h.read("mine-usage"), "{}");
    assert.equal(h.shown(), "mine-usage-2");
  });

  it("stops before copying a layout it doesn't know", h => {
    h.put("mine", LAYOUT.replace("sidebar-footer", "bottom"));
    const r = h.run();
    assert.equal(r.code, 1);
    assert.match(r.out, /sidebar-footer/);
    assert.match(r.out, /"mod": "claude-space-usage"/, "shows the line to add by hand");
    assert.equal(h.shown(), "mine");
    assert.ok(!existsSync(h.layout("mine-usage")));
  });

  it("says when Herdr is closed, missing, or refuses the mod or layout", h => {
    let r = h.run({ FAKE_CLOSED: "1" });
    assert.equal(r.code, 1);
    assert.match(r.out, /Open Herdr/);
    r = h.run({ FAKE_CHECK_FAILS: "1" });
    assert.equal(r.code, 1);
    assert.match(r.out, /broken mod/);
    r = h.run({}, join(h.home, "nowhere"));
    assert.equal(r.code, 1);
    assert.match(r.out, /herdr-app .*not found/i);
    r = h.run({ FAKE_REJECTS: "1" });
    assert.equal(r.code, 1);
    assert.match(r.out, /was not applied: bad/);
  });
}
