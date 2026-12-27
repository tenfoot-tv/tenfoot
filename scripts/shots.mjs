#!/usr/bin/env node
// Picture check for the UI: builds the launcher UI and the spike 0.1 page,
// serves them locally, opens them in a browser with Playwright, saves
// screenshots to shots/ and runs the shell contract test on every shell in
// full and Lite mode, and the same checks on settings and every setup step
// (scripts/shell-contract.mjs).
// Run it after every UI change (CONTRIBUTING.md) and look at the pictures.
//
// Usage: node scripts/shots.mjs [--no-tour]
//   Uses installed Microsoft Edge if present, otherwise Playwright's Chromium
//   (install it once with: npx playwright install chromium).

import { execSync } from "node:child_process";
import { createReadStream, existsSync, mkdirSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";
import { checkNavigation, runShellContract, runSharedScreens, shellIds, shootLivingRoomExtras } from "./shell-contract.mjs";

const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
const dist = join(root, "spikes", "0.1-home-screen", "ui", "dist");
const launcherDist = join(root, "launcher", "ui", "dist");
const shots = join(root, "shots");
const runTour = !process.argv.includes("--no-tour");

const types = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};

function serve(folder) {
  const server = createServer((req, res) => {
    const url = new URL(req.url ?? "/", "http://localhost");
    const file = normalize(join(folder, url.pathname === "/" ? "index.html" : url.pathname));
    if (!file.startsWith(folder) || !existsSync(file) || !statSync(file).isFile()) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
    createReadStream(file).pipe(res);
  });
  return new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(server)));
}

async function launch() {
  try {
    return await chromium.launch({ channel: "msedge" });
  } catch {
    try {
      return await chromium.launch();
    } catch {
      console.error("No browser for Playwright. Install one with:  npx playwright install chromium");
      process.exit(2);
    }
  }
}

async function main() {
  console.log("Building the spike 0.1 page...");
  execSync("npx vite build --config spikes/0.1-home-screen/ui/vite.config.ts --logLevel warn", { cwd: root, stdio: "inherit" });
  mkdirSync(shots, { recursive: true });
  const server = await serve(dist);
  const { port } = server.address();
  const base = `http://127.0.0.1:${port}/`;
  const browser = await launch();
  const failures = [];

  console.log("Building the launcher UI...");
  execSync("npx vite build --config launcher/ui/vite.config.ts --logLevel warn", { cwd: root, stdio: "inherit" });
  const launcherServer = await serve(launcherDist);
  try {
    console.log("Shell contract test (every shell, full and Lite mode):");
    const url = `http://127.0.0.1:${launcherServer.address().port}/`;
    await checkNavigation(root, failures);
    await runShellContract(browser, { url, shells: shellIds(root) }, shots, failures);
    await shootLivingRoomExtras(browser, { url }, shots, failures);
    console.log("Shared screens (settings, setup wizard), full and Lite mode:");
    await runSharedScreens(browser, { url }, shots, failures);
  } finally {
    launcherServer.close();
  }

  try {
    const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
    page.on("pageerror", (e) => failures.push(`page error: ${e.message}`));
    page.on("console", (m) => m.type() === "error" && failures.push(`console error: ${m.text()}`));

    await page.goto(`${base}?overlay=0`);
    await page.waitForSelector(".tile.is-focused");
    await page.waitForTimeout(400);
    await page.screenshot({ path: join(shots, "spike-0.1-home-1080p.png") });

    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowDown");
    await page.waitForTimeout(400);
    await page.screenshot({ path: join(shots, "spike-0.1-focus-moved-1080p.png") });

    const focusInfo = await page.evaluate(() => {
      const el = document.activeElement;
      return {
        isTile: !!el && el.classList.contains("tile") && el.classList.contains("is-focused"),
        name: el?.textContent ?? "",
        ring: el ? getComputedStyle(el).boxShadow : "",
      };
    });
    if (!focusInfo.isTile) failures.push("keyboard focus is not on the highlighted tile");
    if (!focusInfo.ring || focusInfo.ring === "none") failures.push("the focused tile has no visible focus ring");

    await page.keyboard.press("l");
    await page.waitForTimeout(400);
    await page.screenshot({ path: join(shots, "spike-0.1-lite-1080p.png") });

    const rows = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
    await rows.goto(`${base}?overlay=0&layout=rows`);
    await rows.waitForSelector(".tile.is-focused");
    await rows.waitForTimeout(400);
    await rows.screenshot({ path: join(shots, "spike-0.1-rows-1080p.png") });
    await rows.keyboard.press("ArrowDown");
    await rows.keyboard.press("ArrowRight");
    await rows.waitForTimeout(500);
    await rows.screenshot({ path: join(shots, "spike-0.1-rows-second-row-1080p.png") });

    // Every theme in both layouts; each page is independent, so they run in parallel.
    const shootTheme = async (theme, layout) => {
      const themed = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
      await themed.goto(`${base}?overlay=0&theme=${theme}&layout=${layout}`);
      await themed.waitForSelector(".tile.is-focused");
      await themed.keyboard.press("ArrowRight");
      await themed.waitForTimeout(400);
      const ring = await themed.evaluate(() => getComputedStyle(document.activeElement ?? document.body).boxShadow);
      if (!ring || ring === "none") failures.push(`theme ${theme}: the focused tile has no visible focus ring`);
      await themed.screenshot({ path: join(shots, `spike-0.1-theme-${theme}-${layout}.png`) });
      await themed.close();
    };
    await Promise.all(
      ["console", "desktop", "sunset"].flatMap((theme) => ["grid", "rows"].map((layout) => shootTheme(theme, layout))),
    );

    const small = await browser.newPage({ viewport: { width: 1280, height: 720 } });
    await small.goto(`${base}?overlay=0`);
    await small.waitForSelector(".tile.is-focused");
    await small.waitForTimeout(400);
    await small.screenshot({ path: join(shots, "spike-0.1-home-720p.png") });

    if (runTour) {
      console.log("Running the tile tour (two layouts x full and Lite mode, about 40 seconds)...");
      const tour = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
      await tour.goto(`${base}?tour=1`);
      await tour.waitForFunction(
        () => (window.spikeLog ?? []).some((l) => l.includes("tour-complete")),
        null,
        { timeout: 90_000 },
      );
      const lines = await tour.evaluate(() => window.spikeLog ?? []);
      for (const line of lines.map((l) => JSON.parse(l)).filter((e) => e.type === "tour")) {
        console.log(
          `  ${line.layout.padEnd(4)} ${line.mode.padEnd(4)}  moves ${line.moves}  p50 ${line.p50.toFixed(0)} ms  p95 ${line.p95.toFixed(0)} ms  worst frame ${line.worstFrame.toFixed(0)} ms  (this computer, not the Wyse)`,
        );
      }
      await tour.screenshot({ path: join(shots, "spike-0.1-after-tour.png") });
    }
  } finally {
    await browser.close();
    server.close();
  }

  console.log(`Screenshots saved in ${shots}`);
  if (failures.length) {
    console.error("Picture check found problems:\n  " + failures.join("\n  "));
    process.exit(1);
  }
  console.log("Picture check passed. Open the screenshots and look at them.");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
