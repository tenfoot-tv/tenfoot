// The page in headless Chrome, with stand-ins for the wasm and the daemon. Skipped when Chrome is not installed.
// SHOTS=<folder> also writes a picture of every size.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const chromePath = [process.env.CHROME, "C:/Program Files/Google/Chrome/Application/chrome.exe", "/usr/bin/google-chrome", "/usr/bin/chromium"]
  .find((path) => path && existsSync(path));
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".json": "application/json", ".png": "image/png" };
const STAND_INS = {
  "/pkg/tenfoot_web.js": () => readFile(join(here, "page-stub/pkg.js")),
  "/daemon/index.js": () => readFile(join(here, "page-stub/daemon.js")),
  "/assets.json": () => '["a.txt"]',
  "/assets/a.txt": () => "hello",
  "/sw.js": () => "",
  "/fonts/atkinson-450.ttf": () => readFile(join(here, "../../../site/fonts/atkinson-450.ttf")),
};
const SIZES = [
  ["phone", 390, 844, 3], ["phone-side", 844, 390, 3], ["small", 320, 568, 2], ["fold-closed", 344, 882, 3],
  ["fold-open", 768, 884, 2.5], ["tablet", 1024, 1366, 2], ["laptop", 1440, 900, 1], ["tv", 1920, 1080, 1], ["tv-4k", 3840, 2160, 1],
];

let server, base, chrome, profile, socket;
let nextId = 0;
const broken = new Map(); // path: how many more times the server fails to send it
const answers = new Map();

const call = (method, params = {}, sessionId) =>
  new Promise((resolve, reject) => {
    const id = ++nextId;
    answers.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });

async function openPage(query = "", script = "") {
  const { targetId } = await call("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await call("Target.attachToTarget", { targetId, flatten: true });
  const page = (method, params) => call(method, params, sessionId);
  const run = async (expression) => {
    const { result, exceptionDetails } = await page("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };
  const until = async (expression) => {
    for (let i = 0; i < 100; i++) {
      if (await run(expression)) return;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
    assert.fail(`never true: ${expression}`);
  };
  const press = async (key) => {
    await page("Input.dispatchKeyEvent", { type: "keyDown", key, code: key });
    await page("Input.dispatchKeyEvent", { type: "keyUp", key, code: key });
  };
  await page("Page.enable");
  if (script) await page("Page.addScriptToEvaluateOnNewDocument", { source: script });
  const size = (width, height, ratio) =>
    page("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: ratio, mobile: false });
  await size(1280, 720, 1);
  await page("Page.navigate", { url: base + query });
  return { run, until, press, size, page };
}

before(async () => {
  if (!chromePath) return;
  server = createServer(async (request, response) => {
    const path = new URL(request.url, "http://x").pathname;
    if (broken.get(path) > 0) {
      broken.set(path, broken.get(path) - 1);
      response.writeHead(503).end();
      return;
    }
    try {
      const body = STAND_INS[path] ? await STAND_INS[path]() : await readFile(join(here, "../page", path === "/" ? "index.html" : path));
      response.writeHead(200, { "content-type": TYPES[extname(path)] ?? (path === "/" ? "text/html" : "application/octet-stream") }).end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  base = `http://127.0.0.1:${server.address().port}/`;
  profile = mkdtempSync(join(tmpdir(), "page-test-"));
  chrome = spawn(chromePath, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--enable-unsafe-swiftshader", "about:blank"]);
  const address = await new Promise((resolve) => {
    let text = "";
    chrome.stderr.on("data", (part) => {
      text += part;
      const found = /ws:\/\/\S+/.exec(text);
      if (found) resolve(found[0]);
    });
  });
  socket = new WebSocket(address);
  await new Promise((resolve) => (socket.onopen = resolve));
  socket.onmessage = ({ data }) => {
    const { id, result, error } = JSON.parse(data);
    if (!id) return;
    const { resolve, reject } = answers.get(id);
    answers.delete(id);
    if (error) reject(new Error(error.message));
    else resolve(result);
  };
});

after(async () => {
  if (!chromePath) return;
  const gone = new Promise((resolve) => chrome.once("exit", resolve));
  await call("Browser.close").catch(() => {});
  await gone;
  socket.close();
  server.close();
  server.closeAllConnections();
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 5 }); } catch {}
});

const options = { skip: !chromePath && "Chrome is not installed", timeout: 60000 };

test("fills the window at every size, live, with a capped pixel ratio", options, async () => {
  const { run, until, size, page } = await openPage();
  await until("document.getElementById('cover').hidden");
  for (const [name, width, height, ratio] of SIZES) {
    await size(width, height, ratio);
    const drawn = Math.min(ratio, 2);
    await until(`canvas.width === ${Math.round(width * drawn)} && canvas.height === ${Math.round(height * drawn)}`);
    assert.deepEqual(await run("(({x,y,width,height}) => [x,y,width,height])(canvas.getBoundingClientRect())"), [0, 0, width, height], name);
    assert.equal(await run("document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight"), false, name);
    await run("say({type:'limitMe'})");
    await until("!document.getElementById('limit').hidden && canvas.getBoundingClientRect().bottom <= document.querySelector('#limit a').getBoundingClientRect().top");
    if (process.env.SHOTS) {
      await new Promise((resolve) => setTimeout(resolve, 400));
      const { data } = await page("Page.captureScreenshot");
      writeFileSync(join(process.env.SHOTS, `${name}.png`), Buffer.from(data, "base64"));
    }
    await run("document.getElementById('limit').hidden = true");
  }
});

test("one file that does not arrive does not stop Tenfoot: it tries again by itself", options, async () => {
  broken.set("/daemon/index.js", 1);
  broken.set("/assets/a.txt", 1);
  const { run, until } = await openPage();
  await until("document.getElementById('cover')?.hidden");
  assert.equal(await run("document.getElementById('failed').textContent"), "");
  assert.equal(await run("new TextDecoder().decode(tenfoot.readFile('/assets/a.txt'))"), "hello");
});

test("a file that never arrives ends in the message, not in a page that keeps reloading", options, async (t) => {
  broken.set("/daemon/index.js", 1000);
  t.after(() => broken.clear());
  const { until } = await openPage();
  await until("document.getElementById('failed')?.textContent.startsWith('Tenfoot could not load')");
  assert.equal(1000 - broken.get("/daemon/index.js"), 3);
  await new Promise((resolve) => setTimeout(resolve, 1500));
  assert.equal(1000 - broken.get("/daemon/index.js"), 3);
});

test("messages go both ways, and never into the interface while it is sending", options, async () => {
  const { run, until } = await openPage();
  await until("window.received?.length === 2");
  await run("say({type:'home'})");
  await until("received.length === 3");
  assert.equal(await run("received[2].of"), "home");
  assert.equal(await run("window.reentered ?? false"), false);
  assert.equal(await run("new TextDecoder().decode(tenfoot.readFile('/assets/a.txt'))"), "hello");
  assert.equal(await run("new TextDecoder().decode(tenfoot.readFile('/config/a.json'))"), "{}");
  assert.equal(await run("tenfoot.readFile('/config/none.json')"), null);
});

test("the link never takes the focus; Tab reaches it and arrows go back", options, async () => {
  const { run, until, press } = await openPage();
  await until("document.activeElement === canvas");
  await run("say({type:'limitMe'})");
  assert.equal(await run("document.activeElement === canvas"), true);
  await press("Tab");
  assert.equal(await run("document.activeElement.textContent"), "Get the Tenfoot app");
  await press("ArrowUp");
  assert.equal(await run("document.activeElement === canvas"), true);
  assert.deepEqual(await run("keys"), []);
  await press("ArrowUp");
  assert.deepEqual(await run("keys"), ["ArrowUp"]);
});

test("no link for a limit the app would not help with", options, async () => {
  const { run, until } = await openPage();
  const hidden = "document.getElementById('limit').hidden";
  await until("window.received?.length === 2");
  await run("say({type:'limitMe', key:'closePage'})");
  assert.equal(await run(hidden), true);
  await run("say({type:'limitMe', key:'phoneRemote'})");
  assert.equal(await run(hidden), false);
  for (const key of ["popupBlocked", "controllerPress"]) {
    await run("say({type:'limitMe', key:'phoneRemote'})");
    await run(`say({type:'limitMe', key:'${key}'})`);
    assert.equal(await run(hidden), true, key);
  }
});

test("the link opens in a new tab, so music keeps playing", options, async () => {
  const { run, until } = await openPage();
  await until("document.querySelector('#limit a')");
  assert.deepEqual(await run("(({ target, rel }) => [target, rel])(document.querySelector('#limit a'))"), ["_blank", "noopener"]);
});

for (const [name, query, script, sentence] of [
  ["no WebGL", "", "HTMLCanvasElement.prototype.getContext = () => null", "This browser can't show Tenfoot."],
  ["the interface can't start", "?broken", "", "Tenfoot could not load. Check your connection and reload the page."],
]) {
  test(`one sentence and a link when ${name}`, options, async () => {
    const { run, until } = await openPage(query, script);
    await until("document.querySelector('#failed a')");
    assert.equal(await run("document.getElementById('failed').innerText"), `${sentence} Get the Tenfoot app`);
    assert.equal(await run("getComputedStyle(document.getElementById('cover')).opacity"), "1");
  });
}
