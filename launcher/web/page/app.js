// The page: joins the interface (wasm) and the daemon, and shows the first picture.
// CONTRACT.md in the folder above says how the parts fit.

const GET_APP = "https://tenfoot.derpasticous.com/#download";
const MAX_RATIO = 2; // a 3x phone draws less than half the pixels, and nobody sees it at arm's length
const LINK_MS = 10000;
const FIRST_FRAME_MS = 4000;
const TRIES = 3;
const TRY_AGAIN_MS = 600;
const TRIED = "tenfoot-tried"; // sessionStorage: how often this window has failed to start in a row
// Limits the app would not help with (CONTRACT.md): their sentence says enough.
const NO_LINK = new Set([
  "closePage", "desktop", "updates", "updateOffline", "signIn", "screenOnly", "popupBlocked", "controllerPress",
  "appLink", "storageBlocked",
]);

const $ = (id) => document.getElementById(id);
const canvas = $("canvas");
const cover = $("cover");
const limitRow = $("limit");
const limitLink = limitRow.querySelector("a");

/** Caps the pixel ratio the interface sees. Its window code reads these three browser values. */
function capPixelRatio(win) {
  const own = Object.getOwnPropertyDescriptor(win, "devicePixelRatio");
  if (!own?.get || !own.configurable) return;
  const real = () => own.get.call(win);
  const capped = () => Math.min(real(), MAX_RATIO);
  Object.defineProperty(win, "devicePixelRatio", { configurable: true, get: capped });
  // Without this value it multiplies the size on the page by devicePixelRatio, as it does in Safari.
  if (win.ResizeObserverEntry) delete win.ResizeObserverEntry.prototype.devicePixelContentBoxSize;
  // It watches for zoom and a move to another monitor with a query for the ratio it was told.
  const query = win.matchMedia.bind(win);
  win.matchMedia = (text) => {
    const asked = /^\(resolution: [\d.]+dppx\)/.test(text);
    return query(asked && real() > MAX_RATIO ? `(resolution: ${real()}dppx)` : text);
  };
}

class NoWebGl extends Error {}

function hasWebGl() {
  const context = document.createElement("canvas").getContext("webgl2");
  context?.getExtension("WEBGL_lose_context")?.loseContext();
  return Boolean(context);
}

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** One of the app's own files, asked for again when the network or the server drops it. */
async function fetchFile(address) {
  for (let left = TRIES; left > 0; left -= 1) {
    const answer = await fetch(address).catch(() => null);
    if (answer?.ok) return answer;
    if (left > 1) await pause(TRY_AGAIN_MS);
  }
  return null;
}

/** Bundled files by path, as `/assets/...`. assets.json is a list of paths inside `assets/`. */
async function loadAssets() {
  const files = new Map();
  const answer = await fetchFile("./assets.json");
  if (!answer) return files;
  const names = await answer.json();
  await Promise.all(
    names.map(async (name) => {
      const path = name.replace(/^\.?\/?(assets\/)?/, "");
      const file = await fetchFile(`./assets/${path}`);
      if (file) files.set(`/assets/${path}`, new Uint8Array(await file.arrayBuffer()));
    }),
  );
  return files;
}

/**
 * Loads the page again after a failed start, at most twice in a row. A module that did not arrive can't be asked
 * for again in the same page: some browsers keep the failure.
 */
function tryAgain(error) {
  if (error instanceof NoWebGl || started) return false;
  try {
    const tried = Number(sessionStorage.getItem(TRIED)) + 1;
    if (tried >= TRIES) {
      sessionStorage.removeItem(TRIED);
      return false;
    }
    sessionStorage.setItem(TRIED, tried);
  } catch {
    return false; // without the count it could go on forever
  }
  setTimeout(() => location.reload(), TRY_AGAIN_MS);
  return true;
}

function fail(error) {
  console.error(error);
  if (tryAgain(error)) return;
  limitRow.hidden = true;
  const link = Object.assign(document.createElement("a"), { href: GET_APP, textContent: "Get the Tenfoot app" });
  const sentence = error instanceof NoWebGl
    ? "This browser can't show Tenfoot. "
    : "Tenfoot could not load. Check your connection and reload the page. ";
  $("failed").replaceChildren(sentence, link);
  document.querySelector("main").inert = true;
  cover.hidden = false;
  cover.classList.remove("gone");
}

// The link under the interface when a browser can't do something

let linkTimer = 0;
let focusBefore = null;

function backToInterface() {
  (focusBefore?.isConnected ? focusBefore : canvas).focus({ preventScroll: true });
}

function hideLink() {
  if (limitLink.matches(":focus, :hover")) {
    linkTimer = setTimeout(hideLink, LINK_MS);
    return;
  }
  limitRow.hidden = true;
}

function onLimit({ key }) {
  clearTimeout(linkTimer);
  if (NO_LINK.has(key)) {
    hideLink(); // one from an earlier limit would seem to belong to this one
    return;
  }
  limitRow.hidden = false;
  linkTimer = setTimeout(hideLink, LINK_MS);
}

// The interface keeps Tab for itself, so the way to the link and back is made here, before it sees the key.
window.addEventListener(
  "keydown",
  (event) => {
    if (limitRow.hidden) return;
    const onLink = document.activeElement === limitLink;
    if (!onLink && event.key === "Tab") {
      focusBefore = document.activeElement;
      limitLink.focus();
    } else if (onLink && (event.key === "Tab" || event.key === "Escape" || event.key.startsWith("Arrow"))) {
      backToInterface();
    } else if (onLink) {
      event.stopImmediatePropagation(); // Enter opens the link and nothing in the interface
      return;
    } else return;
    event.preventDefault();
    event.stopImmediatePropagation();
  },
  true,
);

let started = false;

async function run() {
  if (!hasWebGl()) throw new NoWebGl("WebGL 2 is missing");
  capPixelRatio(window);

  const [{ createDaemon }, { readLogos }, { renewer }, wasm, assets] = await Promise.all([
    import("./daemon/index.js"),
    import("./daemon/logos.js"),
    import("./renew.js"),
    import("./pkg/tenfoot_web.js"),
    loadAssets(),
  ]);

  // Messages wait here until the interface has started. The daemon never answers during a send.
  const waiting = [];
  const toInterface = (json) => (started ? wasm.receive(json) : waiting.push(json));

  let interfaceReady;
  const ready = new Promise((resolve) => (interfaceReady = resolve));

  const env = {
    window,
    document,
    navigator,
    fetch: window.fetch.bind(window),
    now: () => Date.now(),
  };
  const asset = (path) => assets.get(`/assets/${path}`) ?? null;
  const logos = await readLogos(asset("logos/simple-icons.tsv.gz"));
  const daemon = createDaemon({ env, toInterface, native: () => (started ? wasm : null), logos, asset });
  daemon.ctx.on("limit", onLimit);
  renewer({ window, events: daemon.ctx.on, worker: offline });
  let picture = null; // the newest one from the person's own files; only one is on screen
  daemon.ctx.on("filePicture", (value) => (picture = value));

  const text = new TextEncoder();
  window.tenfoot = {
    send(json) {
      if (JSON.parse(json).type === "ready") interfaceReady();
      daemon.send(json);
    },
    readFile(path) {
      if (path.startsWith("/assets/")) return assets.get(path) ?? null;
      if (path.endsWith("/")) return text.encode(JSON.stringify(daemon.ctx.store.files.list(path)));
      if (picture?.path === path) return picture.bytes;
      // A damaged file is never overwritten: what replaces it lives for this visit only.
      const content = daemon.ctx.visitFiles?.get(path.replace(/^\/config\//, "")) ?? daemon.ctx.store.files.read(path);
      if (content == null) return null;
      // The store holds text only, so settings.js keeps saved pictures as data addresses.
      const picture64 = /^data:image\/[\w.+-]+;base64,/.exec(content)?.[0];
      if (picture64) return Uint8Array.from(atob(content.slice(picture64.length)), (c) => c.charCodeAt(0));
      return text.encode(content);
    },
    atHome: (value) => daemon.ctx.emit("atHome", value),
  };

  await wasm.default();
  daemon.start();
  wasm.start(JSON.stringify({ reducedMotion: matchMedia("(prefers-reduced-motion: reduce)").matches }));
  started = true;
  try { sessionStorage.removeItem(TRIED); } catch {}
  for (const json of waiting.splice(0)) wasm.receive(json);

  await Promise.race([ready, new Promise((resolve) => setTimeout(resolve, FIRST_FRAME_MS))]);
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  if (document.activeElement === document.body) canvas.focus({ preventScroll: true });
  cover.classList.add("gone");
  setTimeout(() => (cover.hidden = cover.classList.contains("gone")), 400);
}

// Registers sw.js. The browser's own install button stays.
const offline = import("./install.js").then(({ create }) => create(window).startOffline()).catch(console.warn);

run().catch(fail);
