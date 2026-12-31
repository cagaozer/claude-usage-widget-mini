// SPDX-License-Identifier: GPL-3.0-or-later
// Resolves Herdr's built-in modules to the stand-ins in stubs.js.
const STUBS = new URL("./stubs.js", import.meta.url).href;

export async function resolve(specifier, context, next) {
  if (["gpui-kit", "gpui-base", "herdr"].includes(specifier)) return { url: STUBS, shortCircuit: true };
  return next(specifier, context);
}
