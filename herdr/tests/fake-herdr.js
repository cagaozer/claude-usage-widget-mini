#!/usr/bin/env node
// SPDX-License-Identifier: GPL-3.0-or-later
// Stands in for the `herdr-app` program in the installer tests. State is in $HERDR_APP_HOME.
import { appendFileSync, copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
const home = process.env.HERDR_APP_HOME, args = process.argv.slice(2);
appendFileSync(`${home}/calls`, args.join(" ") + "\n");
const file = name => `${home}/layouts/${name}.json`;
const fail = error => { console.log(JSON.stringify({ error }, null, 2)); process.exit(1); };

if (args[0] === "check") {
  if (process.env.FAKE_CHECK_FAILS) { console.error("broken mod"); process.exit(1); }
  console.log("check passed");
} else if (process.env.FAKE_CLOSED) {
  console.error("no Herdr window"); process.exit(1);
} else if (args[0] === "status") {
  console.log(JSON.stringify({ focus: null, layout: readFileSync(`${home}/shown`, "utf8"), errors: [] }, null, 2));
} else if (args[1] === "layout.clone") {
  const [, , , from, , to] = args;
  if (existsSync(file(to))) fail("exists");
  copyFileSync(file(from), file(to));
  writeFileSync(`${home}/shown`, to);
  if (process.env.FAKE_REJECTS) writeFileSync(`${home}/layout.error`, `layouts/${to}.json was not applied: bad\n`);
  console.log("null");
} else if (args[1] === "layout.switch") {
  writeFileSync(`${home}/shown`, args[3]);
  console.log("null");
} else fail("unknown");
