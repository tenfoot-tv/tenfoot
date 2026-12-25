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
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(html.replaceAll("{base}", "/0341").replaceAll("{name}", "Living room"));
  } else if (name === "state") res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(state));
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
await page.close();

const sizes = [[390, 760], [360, 560], [320, 568], [430, 860], [820, 1180], [1280, 800], [780, 360]];
for (const [w, h] of sizes) {
  for (const playing of [null, { ...film }]) {
    state = { field: null, playing };
    const p = await open(w, h);
    await p.screenshot({ path: join(shots, `${w}x${h}${playing ? "-film" : ""}.png`) });
    await check(`${w}x${h}${playing ? " with a film" : ""}: fits, and every button can be hit`, async () => {
      const wrong = await p.evaluate(() => {
        const out = [];
        const doc = document.documentElement;
        if (doc.scrollWidth > innerWidth) out.push(`wider than the screen by ${doc.scrollWidth - innerWidth}`);
        if (doc.scrollHeight > innerHeight + 1) out.push(`taller than the screen by ${doc.scrollHeight - innerHeight}`);
        for (const b of document.querySelectorAll("button")) {
          if (!b.checkVisibility({ visibilityProperty: true })) continue;
          const r = b.getBoundingClientRect();
          const name = b.id || b.dataset.key;
          if (r.width < 44 || r.height < 44) out.push(`${name} is ${Math.round(r.width)}x${Math.round(r.height)}`);
          if (b.scrollWidth > b.clientWidth + 1) out.push(`the words of ${name} do not fit`);
          const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          if (r.bottom <= innerHeight && !b.contains(hit)) out.push(`${name} is covered`);
        }
        return out;
      });
      assert.deepEqual(wrong, []);
    });
    await p.close();
  }
}

await browser.close();
server.close();
for (const e of errors) console.log(`FAILED: ${e}`);
console.log(`${passed} phone page checks passed, ${errors.length} failed. Pictures: ${shots}`);
process.exit(errors.length ? 1 : 0);
