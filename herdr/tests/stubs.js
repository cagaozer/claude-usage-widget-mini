// SPDX-License-Identifier: GPL-3.0-or-later
// Stand-ins for Herdr's modules. Elements record what the tests look at.
export const fake = {};

function element() {
  const node = { kids: [], styles: {}, handlers: {} };
  const el = new Proxy(node, {
    get(target, key) {
      if (key in target) return target[key];
      if (key === "then" || typeof key === "symbol") return undefined;
      return (...args) => {
        if (key === "child") target.kids.push(args[0]);
        else if (key === "children") target.kids.push(...args[0]);
        else if (key === "when") { if (args[0]) args[1](el); }
        else if (key.startsWith("on_")) target.handlers[key] = args.at(-1);
        else target.styles[key] = args[0];
        return el;
      };
    },
  });
  return el;
}

export class View {}
export const div = element, h_flex = element, v_flex = element;
export const theme = () => ({ foreground: "#foreground", dim: "#dim", border: "#border", chrome: "#chrome" });
export const settings = () => ({ dark: fake.dark, zoom: fake.zoom });
export const spaces = () => fake.spaces;
export const window = () => ({ visible: fake.visible });
export const checking = () => fake.checking;
export const exec = (...args) => fake.exec(...args);
export const home = () => "/home/a";
