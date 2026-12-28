#!/usr/bin/env node
// The phone remote's page (crates/launcherd/assets/phone.html) in a hidden
// browser against a pretend TV: every gesture sends what it should, and
// pictures of the page at several sizes go to shots/phone/.
//
//   node scripts/phone-page.mjs

import assert from "node:assert/strict";
import { mkdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const shots = join(root, "shots", "phone");
const fonts = { "lexend.ttf": "lexend-450.ttf", "atkinson.ttf": "atkinson-450.ttf", "atkinson-bold.ttf": "atkinson-650.ttf" };
const film = { title: "Night Train", artist: null, app: "Jellyfin", art: null, playing: false, canPlayPause: true, canNext: true, canPrevious: true, canSeek: true, duration: 7_200_000, position: 1_800_000 };

let said = [];
let state = { field: null, playing: null };
let front = null;
let look = "";
// A light home screen, as the daemon would send it.
const paper =
  "--bg:#f8df72;--sheet:#fffdf5;--field:#fffdf5;--raised:#fffdf5;--pressed:#d6d3d0;--line:#1a162540;--text:#1a1625;--muted:#3b334d;--text-2:#2a2439;--rail:#87785c;--accent:#1a1625;--ink:#fffdf5;--accent-low:#3c3944;--accent-2:#4e4a54;--indigo:#cdcac7;--bad:#8a1c0c;--r-in:6px;--r-s:12px;--r-m:16px;--r-l:24px;--logo-edge:#1a1625;--keys-gap:10px;--stick:0 0 0 2px #1a1625,3px 4px 0 2px #1a1625;color-scheme:light;";
let answer = { n: 0, text: "" };
const app = (id, name, icon = null) => ({ id, name, icon });
const shelves = {
  rows: [
    { title: "Watch", mostUsed: false, apps: [app("tube", "YouTube", "app-tube-1"), app("jellyfin", "Jellyfin"), app("long", "The Very Long Name Of A Streaming Service")] },
    { title: "Play", mostUsed: true, apps: [app("steam", "Steam"), app("retro", "RetroArch")] },
    { title: "Listen", mostUsed: false, apps: [app("spotify", "Spotify")] },
  ],
  hidden: [app("news", "News")],
  locked: false,
};
const server = createServer((req, res) => {
  const name = req.url.replace("/0341", "").slice(1);
  if (req.method === "POST") {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      said.push(body);
      const at = /^seek:(\d+)$/.exec(body);
      if (at && state.playing) state.playing.position = Number(at[1]);
      res.writeHead(204).end();
    });
  } else if (name === "") {
    const html = readFileSync(join(root, "crates/launcherd/assets/phone.html"), "utf8");
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(html.replaceAll("{base}", "/0341").replaceAll("{name}", "Living room").replaceAll("{look}", look));
  } else if (name === "state") res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ front, apps: 1, said: answer, look, ...state }));
  else if (name === "apps") res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(shelves));
  else if (name === "app-tube-1") res.writeHead(200, { "content-type": "image/svg+xml" }).end('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="5" fill="#c33"/></svg>');
  else if (fonts[name]) res.writeHead(200, { "content-type": "font/ttf" }).end(readFileSync(join(root, "launcher/slint/ui/fonts", fonts[name])));
  else res.writeHead(404).end();
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const url = `http://127.0.0.1:${server.address().port}/0341`;

const browser = await chromium.launch({ channel: "msedge" }).catch(() => chromium.launch()).catch(() => null);
if (!browser) {
  console.log("MISSING: a browser for the phone page check  How to fix: npx playwright install chromium");
  process.exit(1);
}
mkdirSync(shots, { recursive: true });

const errors = [];
async function open(width, height, options = {}) {
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 2, ...options });
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(url);
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(650);
  said = [];
  return page;
}
const settle = (page) => page.waitForTimeout(350);
async function heard(page) {
  await settle(page);
  const all = said;
  said = [];
  return all;
}
const box = (page, what = "#pad") => page.locator(what).boundingBox();
const middle = (b) => [b.x + b.width / 2, b.y + b.height / 2];

let passed = 0;
async function check(name, run) {
  try {
    await run();
    passed++;
  } catch (e) {
    errors.push(`${name}: ${e.message}`);
  }
}

const page = await open(390, 760);
const m = page.mouse;
const [cx, cy] = middle(await box(page));
async function drag(from, to, steps = 12) {
  await m.move(...from);
  await m.down();
  await m.move(...to, { steps });
}
async function circle(turns, ms, r = 100) {
  await m.move(cx + r, cy);
  await m.down();
  const steps = Math.round(Math.abs(turns) * 48);
  for (let i = 1; i <= steps; i++) {
    const a = (i / steps) * turns * 2 * Math.PI;
    await m.move(cx + r * Math.cos(a), cy + r * Math.sin(a));
    await page.waitForTimeout(ms / steps);
  }
}

await check("a tap on each part of the pad is its button, once", async () => {
  const b = await box(page);
  for (const [x, y, want] of [[cx, cy, "ok"], [cx, b.y + 30, "up"], [cx, b.y + b.height - 30, "down"], [b.x + 30, cy, "left"], [b.x + b.width - 30, cy, "right"]]) {
    await m.click(x, y);
    assert.deepEqual(await heard(page), [want]);
  }
  await m.click(b.x + 20, b.y + b.height - 60);
  assert.equal((await heard(page)).length, 1, "a corner still means one arrow");
});
await check("the keyboard presses the pad's buttons too", async () => {
  await page.locator("[data-key=up]").focus();
  await page.keyboard.press("Enter");
  await page.locator("[data-key=ok]").focus();
  await page.keyboard.press("Space");
  assert.deepEqual(await heard(page), ["up", "ok"]);
});
await check("a swipe steps along the way it went, and a flick is one step", async () => {
  await drag([cx - 60, cy + 90], [cx + 100, cy + 95]);
  await m.up();
  assert.deepEqual(await heard(page), ["right", "right", "right"]);
  await drag([cx, cy + 60], [cx, cy + 25]);
  await m.up();
  assert.deepEqual(await heard(page), ["up"]);
});
await check("holding an arrow repeats it and holding OK goes back once", async () => {
  await m.move(cx, (await box(page)).y + 30);
  await m.down();
  await page.waitForTimeout(1000);
  await m.up();
  const up = await heard(page);
  assert.ok(up.length >= 2 && up.every((k) => k === "up"), String(up));
  await m.move(cx, cy);
  await m.down();
  await page.waitForTimeout(430);
  await page.screenshot({ path: join(shots, "hold.png") });
  await page.waitForTimeout(400);
  await m.up();
  assert.deepEqual(await heard(page), ["back"]);
});
await check("nothing to wind: a circle is no dial", async () => {
  await circle(1, 400);
  assert.equal(await page.locator("#dial").isVisible(), false);
  await m.up();
  assert.ok(!(await heard(page)).some((k) => k.startsWith("seek")));
});

state.playing = { ...film };
await page.waitForTimeout(700);
await page.screenshot({ path: join(shots, "film.png") });
await check("a circle winds the film, both ways, and presses nothing", async () => {
  await circle(1, 1600);
  assert.equal(await page.locator("#dial").isVisible(), true);
  await page.screenshot({ path: join(shots, "dial.png") });
  await m.up();
  let all = await heard(page);
  assert.ok(all.length && all.every((k) => k.startsWith("seek:")), String(all));
  const forward = Number(all.at(-1).slice(5));
  assert.ok(forward > film.position + 15_000 && forward < film.position + 400_000, `${forward}`);
  assert.equal(await page.locator("#dial").isVisible(), false);
  await circle(-1, 1600);
  await m.up();
  all = await heard(page);
  assert.ok(Number(all.at(-1).slice(5)) < forward, String(all));
});
await check("a straight swipe past the middle still steps while a film plays", async () => {
  await drag([cx - 130, cy + 80], [cx + 130, cy + 80]);
  await m.up();
  const all = await heard(page);
  assert.ok(all.length >= 4 && all.every((k) => k === "right"), String(all));
});

for (const off of [-80, -70, 70, 80]) {
  await check(`a straight swipe ${off} from OK steps and never winds`, async () => {
    await drag([cx - 130, cy + off], [cx + 130, cy + off]);
    await m.up();
    const all = await heard(page);
    assert.ok(all.length >= 4 && all.every((k) => k === "right"), String(all));
  });
}
await check("OK stays in its place when a film starts, stops or the pointer comes on", async () => {
  const spot = async () => middle(await box(page, "#pad .ok")).map(Math.round);
  const was = await spot();
  state.playing = null;
  await page.waitForTimeout(700);
  assert.deepEqual(await spot(), was);
  state.playing = { ...film };
  await page.waitForTimeout(700);
  assert.deepEqual(await spot(), was);
});
await check("no made-up cover: a picture shows only when what plays has one", async () => {
  assert.equal(await page.locator("#now .cover").isVisible(), false);
  await page.locator("#tab-playing").click();
  assert.equal(await page.locator("#cover").isVisible(), false);
  state.playing.art = "cover-1";
  await page.waitForTimeout(700);
  assert.equal(await page.locator("#cover").isVisible(), true);
  state.playing = null;
  await page.waitForTimeout(700);
  assert.equal(await page.locator("#playing .cover:visible").count(), 0);
  state.playing = { ...film };
  await page.waitForTimeout(700);
  await page.locator("#tab-remote").click();
});
await check("the tabs stay in one spot on every page", async () => {
  const at = async (tab) => {
    await page.locator(tab).click();
    return Math.round((await box(page, "#tab-remote")).y);
  };
  const spots = [await at("#tab-apps"), await at("#tab-playing"), await at("#tab-remote")];
  assert.equal(new Set(spots).size, 1, String(spots));
});
await check("the 10-second buttons skip, and stop at both ends", async () => {
  await page.locator("#tab-playing").click();
  state.playing.position = 1_800_000;
  await page.waitForTimeout(2300);
  said = [];
  await page.locator("[data-skip='10000']").click();
  assert.deepEqual(await heard(page), ["seek:1810000"]);
  state.playing.position = 4_000;
  await page.waitForTimeout(2300);
  await page.locator("[data-skip='-10000']").click();
  assert.deepEqual(await heard(page), ["seek:0"]);
  state.playing.canSeek = false;
  await page.waitForTimeout(2300);
  assert.equal(await page.locator("[data-skip='10000']").isVisible(), false);
  state.playing = { ...film };
  await page.locator("#tab-remote").click();
  await page.waitForTimeout(700);
});
await check("Settings is a page with a slider as wide as the page", async () => {
  await page.locator("#about").click();
  assert.equal(await page.locator("#pad").isVisible(), false);
  assert.ok((await box(page, "#speed")).width > 300);
  await page.screenshot({ path: join(shots, "settings.png") });
  await page.locator("#close").click();
  assert.equal(await page.locator("#pad").isVisible(), true);
});
await check("without the TV, the remote says so and its buttons rest", async () => {
  const p = await open(390, 760);
  await p.route("**/state", (r) => r.abort());
  await p.waitForTimeout(2200);
  assert.equal(await p.locator("#gone").isVisible(), true);
  assert.equal(await p.locator("#status").textContent(), "Not connected");
  assert.equal(await p.locator(".cat .sun").evaluate((e) => getComputedStyle(e).fill), "none", "the cat is an outline");
  assert.equal(await p.evaluate(() => [...document.querySelectorAll("[data-key]")].every((b) => !b.checkVisibility() || b.closest("[inert]"))), true);
  await p.unroute("**/state");
  await p.waitForTimeout(900);
  assert.equal(await p.locator("#gone").isVisible(), false);
  await p.close();
});

await check("a TV that went away without a word is noticed too, and comes back by itself", async () => {
  const p = await open(390, 760);
  await p.route("**/0341/state", () => {}); // never answered, as when the TV's plug is pulled
  await p.waitForTimeout(2500);
  assert.equal(await p.locator("#status").textContent(), "Connected", "a short pause is no lost TV");
  await p.locator("#gone").waitFor({ state: "visible", timeout: 12_000 });
  assert.equal(await p.locator("#status").textContent(), "Not connected");
  await p.unroute("**/0341/state");
  await p.locator("#gone").waitFor({ state: "hidden", timeout: 5000 });
  assert.equal(await p.locator("#status").textContent(), "Connected");
  await p.close();
});

await check("the pointer follows a drag, a tap clicks, a hold goes back", async () => {
  await page.locator("#point").click();
  assert.deepEqual(await heard(page), [], "switching it on presses nothing");
  await drag([cx - 50, cy], [cx + 50, cy + 25]);
  await m.up();
  const moves = (await heard(page)).map((k) => /^move:(-?\d+),(-?\d+)$/.exec(k));
  assert.ok(moves.every(Boolean));
  const sum = (n) => moves.reduce((a, k) => a + Number(k[n]), 0);
  assert.ok(Math.abs(sum(1) - 240) <= 45 && Math.abs(sum(2) - 60) <= 20, `${sum(1)},${sum(2)}`);
  await m.click(cx, cy);
  assert.deepEqual(await heard(page), ["click"]);
  await m.move(cx, cy);
  await m.down();
  await page.waitForTimeout(700);
  await m.up();
  assert.deepEqual(await heard(page), ["back"]);
  await page.screenshot({ path: join(shots, "pointer.png") });
});
await check("two fingers scroll the page under the pointer", async () => {
  await page.evaluate(([x, y]) => {
    const pad = document.getElementById("pad");
    const at = (type, id, dy) => pad.dispatchEvent(new PointerEvent(type, { pointerId: id, clientX: x + id * 40, clientY: y + dy, bubbles: true }));
    at("pointerdown", 5, 0);
    at("pointerdown", 6, 0);
    for (let i = 1; i <= 5; i++) { at("pointermove", 5, -i * 10); at("pointermove", 6, -i * 10); }
    at("pointerup", 5, -50);
    at("pointerup", 6, -50);
  }, [cx, cy]);
  const all = await heard(page);
  assert.ok(all.length && all.every((k) => /^scroll:0,\d+$/.test(k)), String(all));
  assert.equal(all.reduce((a, k) => a + Number(k.split(",")[1]), 0), 160);
});
await check("the volume buttons", async () => {
  await page.locator("#point").click();
  for (const key of ["louder", "quieter", "mute"]) await page.locator(`[data-key=${key}]`).click();
  assert.deepEqual(await heard(page), ["louder", "quieter", "mute"]);
});

await check("a tap opens an app and goes back to the remote", async () => {
  await page.locator("#tab-apps").click();
  await page.screenshot({ path: join(shots, "apps.png") });
  await page.locator('[data-act="open:tube"]').click();
  assert.deepEqual(await heard(page), ["open:tube"]);
  assert.equal(await page.locator("#pad").isVisible(), true);
});
await check("Edit moves, hides and shows apps, and leaves the TV's own order alone", async () => {
  await page.locator("#tab-apps").click();
  await page.locator("#edit").click();
  await page.screenshot({ path: join(shots, "apps-edit.png"), fullPage: true });
  for (const act of ["later:tube", "earlier:spotify", "hide:jellyfin", "show:news"]) await page.locator(`[data-act="${act}"]`).click();
  assert.deepEqual(await heard(page), ["later:tube", "earlier:spotify", "hide:jellyfin", "show:news"]);
  for (const act of ["earlier:tube", "later:spotify"]) assert.equal(await page.locator(`[data-act="${act}"]`).isDisabled(), true, act);
  assert.equal(await page.locator('[data-act$=":steam"], [data-act$=":retro"]').count(), 2, "only Hide in the row the TV sorts");
  answer = { n: 1, text: "YouTube moved." };
  await page.waitForTimeout(700);
  assert.equal(await page.locator("#said").textContent(), "YouTube moved.");
});
await check("a website is added with its address and name", async () => {
  await page.locator("#more").click();
  await page.locator("#site .go").click();
  assert.match(await page.locator("#wrong").textContent(), /Type an address/);
  await page.locator("#url").fill("example.com/tv");
  await page.locator("#name").fill("My news");
  await page.screenshot({ path: join(shots, "add.png") });
  await page.locator("#site .go").click();
  assert.deepEqual(await heard(page), ["site:example.com/tv My news"]);
  assert.equal(await page.locator("#site").isVisible(), false);
});
await check("with a settings code, apps are changed on the TV only", async () => {
  shelves.locked = true;
  const p = await open(390, 760);
  await p.locator("#tab-apps").click();
  await p.locator("#edit").click();
  assert.match(await p.locator("#said").textContent(), /settings code/);
  assert.equal(await p.locator('[data-act^="hide:"]').count(), 0);
  await p.close();
  shelves.locked = false;
});
await check("in an app, Type sends the words when they are ready", async () => {
  await page.locator("#tab-remote").click();
  front = "YouTube";
  await page.waitForTimeout(700);
  await page.locator("#type").click();
  assert.equal(await page.locator("#where").textContent(), "Type in YouTube");
  await page.locator("#words").fill("slow tv");
  await page.screenshot({ path: join(shots, "write.png") });
  assert.deepEqual(await heard(page), []);
  await page.locator("#put").click();
  await page.locator("#words").fill("train");
  await page.locator("#words").press("Enter");
  await page.locator("[data-key=erase]").click();
  assert.deepEqual(await heard(page), ["write:slow tv", "write:train", "enter", "erase"]);
  front = null;
  await page.waitForTimeout(700);
  assert.equal(await page.locator("#write").isVisible(), false, "the app closed");
  assert.equal(await page.locator("#pad").isVisible(), true);
});
await check("in the Android app, turning the phone points and a finger holds it still", async () => {
  const p = await browser.newPage({ viewport: { width: 390, height: 760 }, userAgent: "Mozilla/5.0 (Linux; Android 16)" });
  await p.goto(url);
  assert.equal(await p.locator("#app").getAttribute("href"), `tenfoot://${new URL(url).host}/0341`);
  await p.addInitScript(() => {
    window.asked = [];
    window.TenfootPhone = { canAim: () => true, aim: (on) => window.asked.push(on), leave: () => window.asked.push("leave") };
  });
  await p.reload();
  await p.waitForTimeout(650);
  said = [];
  await p.evaluate(() => tilt(30, 30));
  assert.deepEqual(await heard(p), [], "not before Pointer is on");
  await p.locator("#point").click();
  await p.evaluate(() => tilt(30, -12));
  assert.deepEqual(await heard(p), ["move:30,-12"]);
  await p.mouse.move(195, 400);
  await p.mouse.down();
  await p.evaluate(() => tilt(30, 30));
  await p.mouse.up();
  assert.deepEqual(await heard(p), ["click"]);
  await p.locator("#point").click();
  await p.locator("#about").click();
  assert.equal(await p.locator("#app").isVisible(), false);
  await p.locator("#bye").click();
  assert.deepEqual(await heard(p), ["bye"]);
  assert.deepEqual(await p.evaluate(() => window.asked), [true, false, "leave"]);
  await p.close();
});
await check("in the Android app, the phone asks once to connect by itself", async () => {
  state.door = 47811;
  const p = await browser.newPage({ viewport: { width: 390, height: 760 }, userAgent: "Mozilla/5.0 (Linux; Android 16)" });
  await p.addInitScript(() => {
    window.asked = [];
    window.TenfootPhone = { canAim: () => false, aim() {}, leave() {}, paired: () => false, pair: (port) => window.asked.push(port), lost() {} };
  });
  await p.goto(url);
  await p.waitForTimeout(1300);
  assert.deepEqual(await p.evaluate(() => window.asked), [47811], "once, not at every look");
  // The page is not encrypted: the number and the question are the app's own.
  assert.equal(await p.evaluate(() => typeof window.pairing), "undefined");
  assert.equal(await p.locator("#pad").isVisible(), true);
  await p.locator("#about").click();
  await p.locator("#stay").click();
  assert.deepEqual(await p.evaluate(() => window.asked), [47811, 47811]);
  await p.close();
});
await check("a browser, or a phone that knows a TV, is not asked", async () => {
  const p = await open(390, 760);
  await p.locator("#about").click();
  assert.equal(await p.locator("#stay").isVisible(), false);
  await p.close();
  const q = await browser.newPage({ viewport: { width: 390, height: 760 } });
  await q.addInitScript(() => {
    window.asked = [];
    window.TenfootPhone = { canAim: () => false, aim() {}, leave() {}, paired: () => true, pair: (port) => window.asked.push(port), lost() {} };
  });
  await q.goto(url);
  await q.waitForTimeout(900);
  assert.deepEqual(await q.evaluate(() => window.asked), []);
  await q.close();
});
await check("a phone that the TV forgot is asked again, as soon as the app knows", async () => {
  state.door = 47811;
  const p = await browser.newPage({ viewport: { width: 390, height: 760 } });
  await p.addInitScript(() => {
    window.asked = [];
    window.known = true;
    window.TenfootPhone = { canAim: () => false, aim() {}, leave() {}, paired: () => window.known, pair: (port) => window.asked.push(port), lost() {} };
  });
  await p.goto(url);
  await p.waitForTimeout(900);
  assert.deepEqual(await p.evaluate(() => window.asked), []);
  await p.evaluate(() => (window.known = false));
  await p.waitForTimeout(1300);
  assert.deepEqual(await p.evaluate(() => window.asked), [47811]);
  await p.close();
});
await check("a paired phone says it is encrypted, looks for a lost TV and can forget it", async () => {
  const p = await browser.newPage({ viewport: { width: 390, height: 760 } });
  await p.addInitScript(() => {
    window.asked = [];
    window.TenfootPhone = { canAim: () => false, aim() {}, leave: (base) => window.asked.push("leave " + base), paired: () => true, pair: () => window.asked.push("pair"), lost: () => window.asked.push("lost") };
  });
  // The encrypted page, without a certificate: the browser never leaves this script.
  const sealed = "https://192.168.1.20:47811/0341";
  let gone = false;
  await p.route("https://192.168.1.20:47811/**", async (r) => {
    if (gone) return r.abort();
    const q = r.request();
    const got = await fetch(q.url().replace(sealed, url), { method: q.method(), body: q.postData() ?? undefined });
    await r.fulfill({ status: got.status, contentType: got.headers.get("content-type") ?? "text/plain", body: Buffer.from(await got.arrayBuffer()) });
  });
  await p.goto(sealed);
  await p.waitForTimeout(700);
  await p.locator("#about").click();
  assert.match(await p.locator("#safe").textContent(), /encrypted\. Passwords are still typed on the TV/);
  assert.equal(await p.locator("#stay").isVisible(), false);
  assert.equal(await p.locator("#bye").textContent(), "Forget this TV");
  await p.evaluate(() => document.fonts.ready);
  await p.screenshot({ path: join(shots, "settings-paired.png") });
  gone = true;
  await p.waitForTimeout(2300);
  assert.ok((await p.evaluate(() => window.asked)).every((a) => a === "lost"));
  assert.ok((await p.evaluate(() => window.asked)).length > 0);
  gone = false;
  await p.waitForTimeout(900);
  said = [];
  await p.locator("#bye").click();
  assert.deepEqual(await heard(p), ["bye"]);
  assert.equal(await p.evaluate(() => window.asked.at(-1)), "leave " + new URL(sealed).pathname);
  await p.close();
  delete state.door;
});
await page.close();

/** Runs in the page: what does not fit or cannot be hit. */
function measure(whole) {
  const out = [];
  const doc = document.documentElement;
  if (doc.scrollWidth > innerWidth) out.push(`wider than the screen by ${doc.scrollWidth - innerWidth}`);
  if (whole && doc.scrollHeight > innerHeight + 1) out.push(`taller than the screen by ${doc.scrollHeight - innerHeight}`);
  for (const b of document.querySelectorAll("button")) {
    if (!b.checkVisibility({ visibilityProperty: true })) continue;
    const r = b.getBoundingClientRect();
    const name = b.id || b.dataset.key || b.dataset.act;
    if (r.width < 44 || r.height < 44) out.push(`${name} is ${Math.round(r.width)}x${Math.round(r.height)}`);
    if (b.scrollWidth > b.clientWidth + 1) out.push(`the words of ${name} do not fit`);
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    if (r.bottom <= innerHeight && !b.contains(hit)) out.push(`${name} is covered`);
  }
  return out;
}

await check("the page takes the TV's look, at once when it changes, and the logo stays yellow", async () => {
  state = { field: null, playing: { ...film } };
  for (const [w, h] of [[390, 760], [320, 568]]) {
    look = "";
    const p = await open(w, h);
    const ground = () => p.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
    const own = await ground();
    look = paper;
    await p.waitForTimeout(700);
    assert.equal(await ground(), "rgb(248, 223, 114)");
    assert.equal(await p.locator("meta[name=theme-color]").getAttribute("content"), "#f8df72");
    assert.equal(await p.locator(".cat .sun").evaluate((e) => getComputedStyle(e).fill), "rgb(255, 201, 77)");
    assert.deepEqual(await p.evaluate(measure, true), []);
    await p.screenshot({ path: join(shots, `${w}x${h}-paper.png`) });
    await p.reload();
    assert.equal(await ground(), "rgb(248, 223, 114)", "from the first moment");
    look = "";
    await p.waitForTimeout(700);
    assert.equal(await ground(), own);
    await p.close();
  }
});

const sizes = [[390, 760], [360, 560], [320, 568], [430, 860], [820, 1180], [1280, 800], [780, 360]];
for (const [w, h] of sizes) {
  for (const playing of [null, { ...film }]) {
    state = { field: null, playing };
    const p = await open(w, h);
    await p.screenshot({ path: join(shots, `${w}x${h}${playing ? "-film" : ""}.png`) });
    await check(`${w}x${h}${playing ? " with a film" : ""}: fits, and every button can be hit`, async () => {
      const wrong = await p.evaluate(measure, true);
      assert.deepEqual(wrong, []);
    });
    for (const edit of playing ? [] : [false, true]) {
      await check(`${w}x${h} apps${edit ? ", editing" : ""}: every button can be hit`, async () => {
        await p.locator(edit ? "#edit" : "#tab-apps").click();
        await p.waitForTimeout(100);
        await p.screenshot({ path: join(shots, `${w}x${h}-apps${edit ? "-edit" : ""}.png`) });
        assert.deepEqual(await p.evaluate(measure, false), []);
      });
    }
    await p.close();
  }
}

await browser.close();
server.close();
for (const e of errors) console.log(`FAILED: ${e}`);
console.log(`${passed} phone page checks passed, ${errors.length} failed. Pictures: ${shots}`);
process.exit(errors.length ? 1 : 0);
