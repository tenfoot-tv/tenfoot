// What a browser can't do, said in one plain sentence at the moment someone picks it, and the
// answers to every message that only the desktop app can carry out. Opening a screen never says
// anything: a status question gets a quiet answer.

/** This interface's version (launcher/slint/Cargo.toml; a test compares them). */
export const VERSION = "0.3.0";

const CONFIG = "/config/config.json";
const REPEAT_MS = 5000;
const TICK_MS = 15_000;

export const LIMITS = {
  // Limits part
  powerOff: "Turning off the PC needs the Tenfoot app.",
  restart: "Restarting the PC needs the Tenfoot app.",
  sleep: "Putting the PC to sleep needs the Tenfoot app.",
  closePage: "Close this browser tab to leave Tenfoot.",
  desktop: "Switch to another window or tab to see the desktop.",
  screenOnly: "In a browser, the sleep timer only darkens the page. The PC stays on.",
  homeAfterWake: "Opening Home when the PC wakes needs the Tenfoot app.",
  phoneRemote: "Using your phone as a remote needs the Tenfoot app.",
  eject: "Ejecting a drive needs the Tenfoot app. You can eject it from your PC's settings.",
  autolaunch: "Starting Tenfoot with the PC needs the Tenfoot app.",
  signIn: "Change automatic sign-in in your PC's settings.",
  shellMode: "TV-only mode needs the Tenfoot app.",
  tvBox: "Staying in front of other windows needs the Tenfoot app.",
  updates: "The browser version updates itself when you open it.",
  updateOffline: "Connect to the internet to check for a new version.",
  help: "Sending a help request needs the Tenfoot app.",
  wifi: "Change Wi-Fi in your PC's settings, or use the Tenfoot app.",
  voice: "Typing with your voice needs the Tenfoot app.",
  // Other parts
  popupBlocked: "Allow pop-ups for this page in your browser, then choose it again.",
  controllerPress: "Press OK on a keyboard or tap the screen to open this.",
  needsApp: "{name} needs the Tenfoot app on this PC.",
  appLink: "If {name} did not open, install it on this device first.",
  notPlayable: "This browser can't play {name}. The Tenfoot app can.",
  visualiserRadio: "Moving to radio sound needs the Tenfoot app. Your own music files work here.",
  storageBlocked: "Allow this page to store data in your browser to keep your changes.",
};

const MAX_NAME = 32;

/** The sentence for `key`, with `values.name` filled in. */
export function sentence(key, values = {}) {
  const text = LIMITS[key];
  if (!text) throw new Error(`limits.js has no sentence called ${key}`);
  let name = String(values?.name ?? "").trim();
  if (name.length > MAX_NAME) name = `${name.slice(0, MAX_NAME - 1).trimEnd()}…`;
  if (!name) name = text.startsWith("{name}") ? "This" : "it";
  return text.replace("{name}", () => name);
}

/** `limit(key, values?)`: the sentence on screen, and `limit` for the page's link to the app. */
export function createLimit(ctx) {
  const told = new Map();
  return function limit(key, values = {}) {
    const message = sentence(key, values);
    const now = ctx.env.now();
    if (told.has(message) && now - told.get(message) < REPEAT_MS) return;
    told.set(message, now);
    ctx.send({ type: "notice", message });
    ctx.emit("limit", { key, values, message });
  };
}

export function create(ctx) {
  const { env, send } = ctx;
  const limit = createLimit(ctx); // ctx.limit calls this one (index.js).

  /** For screens with their own line for a refusal: no second notice. */
  function inPlace(key, answer) {
    const message = sentence(key);
    send(answer(message));
    ctx.emit("limit", { key, values: {}, message });
  }

  // ----- Sleep timer: stops the sound and darkens the page -----
  let endsAt = null; // milliseconds
  let ticker = null;
  let shade = null;
  const wakeEvents = ["keydown", "pointerdown"];

  function sendTimer() {
    send({ type: "sleepTimer", endsAt: endsAt === null ? null : Math.floor(endsAt / 1000) });
  }

  function wake(event) {
    if (!shade) return false;
    event?.stopImmediatePropagation?.();
    shade.remove();
    shade = null;
    for (const type of wakeEvents) env.window.removeEventListener(type, wake, true);
    return true;
  }
  ctx.wake = () => wake(); // input.js drops a controller press that only woke the page.

  function darken() {
    if (shade) return;
    shade = env.document.createElement("div");
    shade.setAttribute("aria-hidden", "true");
    Object.assign(shade.style, {
      position: "fixed", inset: "0", zIndex: "2147483647", background: "black", cursor: "none",
    });
    (env.document.fullscreenElement ?? env.document.body).append(shade);
    for (const type of wakeEvents) env.window.addEventListener(type, wake, true);
  }

  function setTimer(minutes) {
    if (ticker !== null) env.window.clearInterval(ticker);
    ticker = null;
    endsAt = minutes ? env.now() + minutes * 60_000 : null;
    // A clock check, not one long timeout: browsers slow timers down in a hidden tab.
    if (endsAt !== null) ticker = env.window.setInterval(tick, TICK_MS);
    sendTimer();
  }

  function tick() {
    if (env.now() < endsAt) return sendTimer(); // The interface counts the minutes from this.
    setTimer(null);
    ctx.emit("sound", { owner: "sleepTimer" });
    darken();
  }

  // ----- Leaving -----
  function leaveFullscreen() {
    if (!env.document.fullscreenElement) return false;
    env.document.exitFullscreen()?.catch?.(() => {});
    return true;
  }

  function closePage() {
    leaveFullscreen();
    env.window.close(); // Works for an installed window; a normal tab stays, so say how.
    limit("closePage");
  }

  // ----- Screen mode: a browser page is always "shared PC" -----
  /** The settings file, `{}` when there is none, or null when it can't be read (then it is never overwritten). */
  function readConfig() {
    const text = ctx.store.files.read(CONFIG);
    if (text === null) return {};
    try {
      const value = JSON.parse(text);
      return value && typeof value === "object" && !Array.isArray(value) ? value : null;
    } catch {
      return null;
    }
  }

  function screenMode(mode) {
    const saved = readConfig();
    const config = { ...saved, screenMode: "sharedPc" };
    if (saved) ctx.store.files.write(CONFIG, JSON.stringify(config, null, 2));
    const answer = {
      type: "uiSettings",
      onScreenKeyboard: config.onScreenKeyboard ?? "tenfoot",
      homeWidgets: config.homeWidgets ?? {},
      showNowPlaying: config.showNowPlaying ?? false,
      uiSounds: config.uiSounds ?? false,
      screenMode: "sharedPc",
    };
    if (config.codeAsks) answer.codeAsks = config.codeAsks;
    send(answer);
    if (mode === "tvBox") limit("tvBox");
  }

  // ----- Status answers -----
  const autolaunchOff = () =>
    send({ type: "autolaunch", status: { enabled: false, method: "none", autoSignIn: null } });
  const shellModeOff = () => send({ type: "shellMode", status: { state: "off" } });

  let lastCheck;
  function updateStatus(state = { kind: "upToDate" }) {
    const status = { current: VERSION, automatic: true, canUpdate: true, state };
    if (lastCheck !== undefined) status.lastCheck = lastCheck;
    send({ type: "updateStatus", status });
  }

  function checkForUpdate() {
    if (env.navigator.onLine === false) {
      return updateStatus({ kind: "failed", message: sentence("updateOffline") });
    }
    // Fetches a newer page in the background; it is used the next time Tenfoot opens.
    env.navigator.serviceWorker?.getRegistration?.().then((r) => r?.update()).catch(() => {});
    lastCheck = Math.floor(env.now() / 1000);
    updateStatus();
  }

  const voiceStatus = () =>
    send({
      type: "voiceStatus",
      status: { enabled: false, engine: false, model: { kind: "missing" }, modelMb: 0, microphones: [] },
    });

  const answers = {
    ready() {
      voiceStatus();
      updateStatus();
      send({ type: "sleepScreenOnly", on: true });
    },
    power({ action }) {
      if (action === "close") closePage();
      else limit({ sleep: "sleep", restart: "restart" }[action] ?? "powerOff");
    },
    sleepTimer: ({ minutes }) => setTimer(minutes),
    sleepScreenOnly({ on }) {
      send({ type: "sleepScreenOnly", on: true });
      if (!on) limit("screenOnly");
    },
    homeAfterWake({ on }) {
      send({ type: "homeAfterWake", on: false });
      if (on) limit("homeAfterWake");
    },
    phoneRemote({ on }) {
      send({ type: "phoneRemote", url: "", code: "" });
      if (on) limit("phoneRemote");
    },
    phoneField() {}, // Only a connected phone needs it.
    eject: () => limit("eject"),
    autolaunch({ action }) {
      autolaunchOff();
      if (action === "enable") limit("autolaunch");
      if (action === "openSignInSettings") limit("signIn");
    },
    shellMode({ action }) {
      if (action === "selfCheck") {
        return inPlace("shellMode", (message) => ({
          type: "selfCheck",
          items: [{ id: "browser", ok: false, message }],
        }));
      }
      shellModeOff();
      if (action === "enable") limit("shellMode");
    },
    update({ action, automatic }) {
      if (action === "check") return checkForUpdate();
      updateStatus();
      if (action === "install" || action === "rollback" || (action === "settings" && !automatic)) limit("updates");
    },
    exitToDesktop: closePage,
    goToDesktop() {
      if (!leaveFullscreen()) limit("desktop");
    },
    screenMode: ({ mode }) => screenMode(mode),
    callForHelp: () => inPlace("help", (message) => ({ type: "helpFailed", message })),
    wifi({ action }) {
      if (action === "scan") return send({ type: "wifiNetworks", networks: [] });
      inPlace("wifi", (message) => ({ type: "wifiResult", ok: false, message }));
    },
    voice({ action, enabled }) {
      if (action === "start") {
        return inPlace("voice", (message) => ({ type: "voice", state: { kind: "failed", message } }));
      }
      if (action === "stop" || action === "cancel") return send({ type: "voice", state: { kind: "idle" } });
      voiceStatus();
      if (action === "download" || (action === "settings" && enabled)) limit("voice");
    },
  };

  return {
    limit,
    handles: Object.keys(answers),
    handle: (message) => answers[message.type]?.(message),
    start() {
      // index.js hears a key or tap first. A controller press has no event and goes through ctx.wake.
      ctx.on("gesture", (event) => {
        if (event?.stopImmediatePropagation) wake(event);
      });
    },
    stop() {
      if (ticker !== null) env.window.clearInterval(ticker);
      ticker = null;
      wake();
    },
  };
}
