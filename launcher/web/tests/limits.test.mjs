import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { create, createLimit, LIMITS, sentence, VERSION } from "../page/daemon/limits.js";

function fakeTarget() {
  const listeners = new Map();
  return {
    addEventListener: (type, fn) => listeners.set(type, [...(listeners.get(type) ?? []), fn]),
    removeEventListener: (type, fn) => listeners.set(type, (listeners.get(type) ?? []).filter((f) => f !== fn)),
    fire(type) {
      const event = { type, stopped: false, preventDefault() {}, stopImmediatePropagation() { this.stopped = true; } };
      for (const fn of listeners.get(type) ?? []) fn(event);
      return event;
    },
  };
}

function setup({ config, onLine = true } = {}) {
  const sent = [];
  const emitted = [];
  const files = new Map(config ? [["/config/config.json", JSON.stringify(config)]] : []);
  const heard = new Map();
  let time = 1_000_000_000;
  let tick = null;
  const window = {
    ...fakeTarget(),
    setInterval: (fn) => ((tick = fn), 1),
    clearInterval: () => (tick = null),
    close: () => (window.closed = true),
  };
  const document = {
    fullscreenElement: null,
    exitFullscreen() { this.fullscreenElement = null; return Promise.resolve(); },
    createElement: () => ({ style: {}, setAttribute() {}, remove() { document.body.children = []; } }),
    body: { children: [], append(node) { this.children.push(node); } },
  };
  const ctx = {
    send: (m) => sent.push(m),
    emit: (event, value) => { emitted.push({ event, value }); for (const fn of heard.get(event) ?? []) fn(value); },
    on: (event, fn) => heard.set(event, [...(heard.get(event) ?? []), fn]),
    store: { files: { read: (p) => files.get(p) ?? null, write: (p, t) => files.set(p, t) } },
    env: { window, document, navigator: { onLine }, now: () => time },
  };
  const part = create(ctx);
  const ask = (message) => { sent.length = 0; emitted.length = 0; part.handle(message); return [...sent]; };
  const pass = (ms) => { time += ms; tick?.(); };
  return { part, ctx, ask, sent, emitted, files, window, document, pass, ticking: () => tick !== null };
}
const notices = (sent) => sent.filter((m) => m.type === "notice").map((m) => m.message);

test("every sentence is short, plain and calm", () => {
  for (const key of Object.keys(LIMITS)) {
    const text = sentence(key, { name: "Netflix" });
    assert.ok(text.length <= 90, `${key}: ${text.length}`);
    assert.doesNotMatch(text, /[!—{}]|sorry|oops|please/i, key);
    assert.match(text, /\.$/, key);
  }
});

test("a sentence without a name still reads whole", () => {
  for (const key of ["needsApp", "appLink", "notPlayable"]) assert.doesNotMatch(sentence(key), /undefined|\{/);
  assert.equal(sentence("needsApp", { name: "Kodi" }), "Kodi needs the Tenfoot app on this PC.");
});

test("the same limit is told once in a few seconds, another at once", () => {
  const { ctx, sent, emitted, pass } = setup();
  const limit = createLimit(ctx);
  limit("needsApp", { name: "Kodi" });
  limit("needsApp", { name: "Kodi" });
  assert.equal(sent.length, 1);
  limit("needsApp", { name: "Steam" });
  assert.equal(sent.length, 2);
  pass(6000);
  limit("needsApp", { name: "Kodi" });
  assert.equal(sent.length, 3);
  assert.deepEqual(emitted[0], {
    event: "limit",
    value: { key: "needsApp", values: { name: "Kodi" }, message: "Kodi needs the Tenfoot app on this PC." },
  });
});

test("power needs the app", () => {
  const { ask } = setup();
  assert.deepEqual(ask({ type: "power", action: "shutDown" }), [
    { type: "notice", message: "Turning off the PC needs the Tenfoot app." },
  ]);
  assert.equal(notices(ask({ type: "power", action: "restart" })).length, 1);
  assert.equal(notices(ask({ type: "power", action: "sleep" })).length, 1);
});

test("status questions get a quiet answer", () => {
  const { ask, emitted } = setup();
  const cases = [
    [{ type: "autolaunch", action: "status" }, "autolaunch"],
    [{ type: "shellMode", action: "status" }, "shellMode"],
    [{ type: "update", action: "status" }, "updateStatus"],
    [{ type: "voice", action: "status" }, "voiceStatus"],
    [{ type: "wifi", action: "scan" }, "wifiNetworks"],
  ];
  for (const [question, answer] of cases) {
    assert.deepEqual(ask(question).map((m) => m.type), [answer]);
    assert.equal(emitted.length, 0);
  }
});

test("a refused switch goes back to where it was", () => {
  const { ask } = setup();
  assert.deepEqual(ask({ type: "autolaunch", action: "enable" })[0], {
    type: "autolaunch", status: { enabled: false, method: "none", autoSignIn: null },
  });
  assert.deepEqual(ask({ type: "shellMode", action: "enable" })[0], { type: "shellMode", status: { state: "off" } });
  assert.deepEqual(ask({ type: "homeAfterWake", on: true })[0], { type: "homeAfterWake", on: false });
  assert.deepEqual(ask({ type: "sleepScreenOnly", on: false })[0], { type: "sleepScreenOnly", on: true });
  assert.deepEqual(ask({ type: "phoneRemote", on: true })[0], { type: "phoneRemote", url: "", code: "" });
  assert.equal(ask({ type: "phoneRemote", on: false }).length, 1);
});

test("Wi-Fi and voice answer on their own screens", () => {
  const { ask, emitted } = setup();
  for (const action of ["connect", "forget", "disconnect"]) {
    const [answer, ...rest] = ask({ type: "wifi", action, ssid: "Home" });
    assert.equal(answer.type, "wifiResult");
    assert.equal(answer.ok, false);
    assert.equal(rest.length, 0);
  }
  const [voice] = ask({ type: "voice", action: "start" });
  assert.deepEqual(voice, { type: "voice", state: { kind: "failed", message: sentence("voice") } });
  assert.equal(emitted[0].event, "limit");
  assert.deepEqual(ask({ type: "voice", action: "cancel" }), [{ type: "voice", state: { kind: "idle" } }]);
});

test("the page is the newest version", () => {
  const { ask } = setup();
  const [{ status }] = ask({ type: "update", action: "check" });
  assert.deepEqual(status.state, { kind: "upToDate" });
  assert.equal(status.lastCheck, 1_000_000);
  assert.equal(status.previous, undefined);
  const cargo = readFileSync(new URL("../../slint/Cargo.toml", import.meta.url), "utf8");
  assert.equal(VERSION, cargo.match(/^version = "(.+)"/m)[1]);
});

test("a check without internet says so on the Updates screen", () => {
  const [{ status }] = setup({ onLine: false }).ask({ type: "update", action: "check" });
  assert.equal(status.state.kind, "failed");
});

test("the sleep timer darkens the page and the first press only wakes it", () => {
  const { ask, pass, sent, emitted, document, window, ticking } = setup();
  assert.deepEqual(ask({ type: "sleepTimer", minutes: 30 }), [{ type: "sleepTimer", endsAt: 1_001_800 }]);
  pass(29 * 60_000);
  assert.equal(document.body.children.length, 0);
  pass(60_000);
  assert.equal(document.body.children.length, 1);
  assert.deepEqual(sent.at(-1), { type: "sleepTimer", endsAt: null });
  assert.deepEqual(emitted.at(-1), { event: "sound", value: { owner: "sleepTimer" } });
  assert.equal(ticking(), false);
  assert.equal(window.fire("keydown").stopped, true);
  assert.equal(document.body.children.length, 0);
  assert.equal(window.fire("keydown").stopped, false);
});

test("the sleep timer can be turned off", () => {
  const { ask, pass, document } = setup();
  ask({ type: "sleepTimer", minutes: 30 });
  assert.deepEqual(ask({ type: "sleepTimer", minutes: null }), [{ type: "sleepTimer", endsAt: null }]);
  pass(60 * 60_000);
  assert.equal(document.body.children.length, 0);
});

test("screen mode: shared is saved, TV box is explained, other settings stay", () => {
  const { ask, files } = setup({ config: { uiSounds: true, onScreenKeyboard: "system", other: 1 } });
  const sent = ask({ type: "screenMode", mode: "tvBox" });
  const answer = sent.find((m) => m.type === "uiSettings");
  assert.equal(answer.screenMode, "sharedPc");
  assert.equal(answer.uiSounds, true);
  assert.equal(answer.onScreenKeyboard, "system");
  assert.equal(notices(sent).length, 1);
  assert.equal(JSON.parse(files.get("/config/config.json")).other, 1);
  assert.equal(notices(ask({ type: "screenMode", mode: "sharedPc" })).length, 0);
});

test("the desktop: leaves full screen, else says how to leave", () => {
  const { ask, document } = setup();
  document.fullscreenElement = {};
  assert.equal(ask({ type: "goToDesktop" }).length, 0);
  assert.equal(document.fullscreenElement, null);
  assert.equal(notices(ask({ type: "goToDesktop" })).length, 1);
  assert.equal(notices(ask({ type: "exitToDesktop" })).length, 1);
});

test("help, eject and phone fields are answered or need no answer", () => {
  const { ask } = setup();
  assert.equal(ask({ type: "callForHelp" })[0].type, "helpFailed");
  assert.equal(notices(ask({ type: "eject", drive: "E:" })).length, 1);
  assert.equal(ask({ type: "phoneField" }).length, 0);
});

test("the part handles every message the contract gives it", () => {
  const row = readFileSync(new URL("../CONTRACT.md", import.meta.url), "utf8").match(/\| Limits \|.*?\| (.+?) \|/)[1];
  assert.deepEqual([...setup().part.handles].sort(), ["ready", ...row.split(", ")].sort());
});

test("ctx.limit may point back at this part", () => {
  const { ctx, sent } = setup();
  const part = create(ctx);
  ctx.limit = (key, values) => part.limit(key, values);
  const again = create(ctx);
  ctx.limit = (key, values) => again.limit(key, values);
  again.handle({ type: "eject", drive: "E:" });
  assert.equal(notices(sent).length, 1);
  const own = create({ ...ctx, limit: () => assert.fail("asked itself") });
  own.limit("eject");
});

test("a press that also counts as a gesture still only wakes the page", () => {
  const { part, ask, pass, ctx, window, document } = setup();
  window.addEventListener("keydown", (event) => ctx.emit("gesture", event)); // index.js listens first.
  part.start();
  ask({ type: "sleepTimer", minutes: 1 });
  pass(60_000);
  assert.equal(window.fire("keydown").stopped, true);
  assert.equal(document.body.children.length, 0);
});

test("ready brings the voice, update and sleep answers without a notice", () => {
  const { ask, emitted } = setup();
  assert.deepEqual(ask({ type: "ready", protocol: 1, shell: "x" }).map((m) => m.type), [
    "voiceStatus", "updateStatus", "sleepScreenOnly",
  ]);
  assert.equal(emitted.length, 0);
});

test("a controller press wakes the dark page once, whatever else it is announced as", () => {
  const { part, ctx, ask, pass, document } = setup();
  part.start();
  assert.equal(ctx.wake(), false);
  ask({ type: "sleepTimer", minutes: 1 });
  pass(60_000);
  ctx.emit("gesture", undefined);
  assert.equal(ctx.wake(), true);
  assert.equal(document.body.children.length, 0);
  assert.equal(ctx.wake(), false);
});

test("the controller sentence is the agreed one", () => {
  assert.equal(sentence("controllerPress"), "Press OK on a keyboard or tap the screen to open this.");
});

test("an unreadable config file is left alone, and the interface still gets its answer", () => {
  for (const broken of ['{"uiSounds": tr', "null", "[]"]) {
    const { ask, files } = setup();
    files.set("/config/config.json", broken);
    const [answer] = ask({ type: "screenMode", mode: "sharedPc" });
    assert.equal(answer.type, "uiSettings");
    assert.equal(files.get("/config/config.json"), broken);
  }
});

test("no sentence is kept that nothing uses", () => {
  for (const key of ["radioInsecure", "folderPicker", "offline"]) assert.equal(key in LIMITS, false, key);
});
