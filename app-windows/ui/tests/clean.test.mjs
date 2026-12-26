// What a clean-up does to what's on screen, with a stand-in app and nothing
// drawn. `node --test app-windows/ui/tests/*.test.mjs`.

import assert from "node:assert/strict";
import { test } from "node:test";

const PATH = "C:\\Users\\me\\source\\repos\\app\\target";
const DAY = 86_400;
const now = Math.floor(Date.now() / 1000);

const action = { kind: "delete", label: "Delete", paths: [PATH], confirm: null, done: null };
const breakdown = (measured, cleaned) => ({
  measured,
  partial: false,
  old_files: [],
  kinds: [{ id: "build", items: cleaned ? [] : [{ path: PATH, action }] }],
});

// The stand-in app: `mdif space --refresh` ends when it's told to.
let cleaned = false;
let measured = null;
const answers = {
  clean: () => {
    cleaned = true;
    return { done: [{ path: PATH, how: "deleted", to: null, size: null, note: null }], failed: [], freed: 1e9, in_trash: 0 };
  },
  space: (args) => (args.includes("--cached")
    ? breakdown(now - DAY, cleaned)
    : new Promise((resolve) => { measured = resolve; })),
  suggest: () => [],
  tweaks: () => [],
};
globalThis.window = {
  __TAURI__: {
    core: {
      invoke: async (command, payload) => {
        if (command !== "mdif") return null;
        const answer = answers[payload.args[0]];
        if (!answer) throw new Error("not here");
        return JSON.stringify(await answer(payload.args));
      },
    },
    event: { listen() {} },
    app: { getVersion: async () => "0" },
  },
};
globalThis.location = { search: "", hash: "" };
const element = () => ({
  dataset: {}, children: [], classList: { add() {}, remove() {}, toggle() {} }, remove() {}, style: { setProperty() {} }, setAttribute() {}, addEventListener() {}, append() {}, replaceChildren() {},
});
globalThis.Node = class {};
// Every text put on the page, in order.
let said = [];
globalThis.document = {
  getElementById: element, createElement: element, createElementNS: element,
  createTextNode: (text) => { said.push(text); return element(); }, createDocumentFragment: element, querySelectorAll: () => [],
  addEventListener() {},
};
Object.defineProperty(globalThis, "localStorage", { value: { getItem: () => null, setItem() {} } });
globalThis.requestAnimationFrame = () => {};
globalThis.setInterval = () => 0;
// A notice closes after a while: the test doesn't wait for it.
const later = globalThis.setTimeout;
globalThis.setTimeout = (f, ms) => (ms > 1000 ? 0 : later(f, ms));

const { act, store } = await import("../js/app.js");
const listed = () => store.space.kinds[0].items.length;
const settled = () => new Promise((resolve) => setTimeout(resolve, 20));

test("what a clean-up took is gone at once, though the disk is still being measured", async () => {
  await settled();
  store.space = breakdown(now - DAY, false);
  const measuring = act.loadSpace(true);
  await settled();
  assert.ok(store.spaceBusy && measured, "a measurement is under way");

  await act.clean(action);
  assert.ok(store.spaceBusy, "it still is");
  assert.equal(listed(), 0, "gone from the breakdown");
  assert.equal(store.cleaning.size, 0);

  // One that listed it before it went, and ends after: never shown, the
  // kept one says.
  let relisted = false;
  let shown = store.space;
  Object.defineProperty(store, "space", {
    configurable: true,
    get: () => shown,
    set: (r) => {
      shown = r;
      if (listed()) relisted = true;
    },
  });
  answers.space = () => breakdown(now, true);
  measured(breakdown(now, false));
  await measuring;
  await settled();
  Object.defineProperty(store, "space", { configurable: true, writable: true, enumerable: true, value: shown });
  assert.equal(relisted, false, "it never comes back");
  assert.equal(listed(), 0);
  assert.equal(store.space.measured, now, "what was measured shows");
  assert.equal(store.spaceBusy, false);
});

test("of two reads of the breakdown, the one started last counts", async () => {
  store.space = breakdown(now, false);
  const reads = [];
  answers.space = () => new Promise((resolve) => reads.push(resolve));
  const first = act.showKeptSpace();
  const second = act.showKeptSpace();
  await settled();
  reads[1](breakdown(now, true));
  await second;
  reads[0](breakdown(now, false));
  await first;
  assert.equal(listed(), 0);
});

test("a clean-up that did only part of it says so, and why, until it's closed", async () => {
  const why = "Quit app first: it runs from C:\\Users\\me\\source\\repos\\app\\target.";
  const done = { path: PATH, how: "deleted", to: null, size: null, note: null };
  const clean = (done, failed) => () => ({ done, failed, freed: 0, in_trash: 0, held: 0, snapshots: 0 });
  answers.space = () => breakdown(now, true);
  answers.clean = clean([done], [{ path: "x", why }]);
  said = [];
  await act.clean(action);
  assert.ok(said.includes("Partly done"), said.join(" | "));
  assert.ok(!said.includes("Done"));
  assert.ok(said.join("").includes(why));

  answers.clean = clean([], [{ path: "x", why }]);
  said = [];
  await act.clean(action);
  assert.ok(said.includes("Nothing was cleaned"), said.join(" | "));

  answers.clean = clean([done], []);
  said = [];
  await act.clean(action);
  assert.ok(said.includes("Done"), said.join(" | "));
});
