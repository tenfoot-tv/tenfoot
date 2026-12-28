// The page's daemon: loads every part and hands each message of the interface to the parts that answer it.

import { createStore } from './store.js';
import * as session from './session.js';
import * as settings from './settings.js';
import * as sites from './sites.js';
import * as games from './games.js';
import * as radio from './radio.js';
import * as weather from './weather.js';
import * as media from './media.js';
import * as levels from './levels.js';
import * as input from './input.js';
import * as limits from './limits.js';
import * as letters from './letters.js';
import * as reader from './reader.js';

// Settings first: it fills the config folder that the others read.
const MODULES = [settings, session, sites, games, radio, weather, media, levels, input, limits, letters, reader];

const GESTURES = ['pointerdown', 'keydown', 'touchend'];

/**
 * `toInterface(json)` gets one `DaemonMessage` as JSON text (the wasm export `receive`).
 * `logos` are the bundled app logos (logos.js); `asset(path)` gives a bundled file's bytes, or null.
 * `native` may be the wasm exports, or a function that gives them once they have started.
 */
export function createDaemon({ env, toInterface, native = null, logos = new Map(), asset = () => null, modules = MODULES }) {
  const { window, document } = env;
  const listeners = new Map();
  const outbox = [];
  const parts = [];
  let flushing = false;
  let running = false;

  const report = (error) => (env.reportError ?? ((e) => console.error(e)))(error);

  function guard(fn) {
    try {
      const result = fn();
      if (typeof result?.then === 'function') result.then(null, report);
      return result;
    } catch (error) {
      report(error);
      return undefined;
    }
  }

  function flush() {
    flushing = false;
    for (const message of outbox.splice(0)) {
      const json = JSON.stringify(message);
      guard(() => toInterface(json));
      ctx.emit('told', json);
    }
  }

  // Opening the page also writes files; only what the person does is worth a sentence, once.
  let touched = false;
  let toldUnsaved = false;
  function tellUnsaved() {
    if (!touched || toldUnsaved) return;
    toldUnsaved = true;
    ctx.limit('storageBlocked');
  }

  const ctx = {
    // Never during `tenfoot.send`: the interface is still inside its own call then and can't take an answer.
    send(message) {
      outbox.push(message);
      if (flushing) return;
      flushing = true;
      queueMicrotask(flush);
    },
    store: createStore(env, tellUnsaved),
    on(event, fn) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(fn);
      return () => listeners.get(event).delete(fn);
    },
    emit(event, value) {
      for (const fn of [...(listeners.get(event) ?? [])]) guard(() => fn(value));
    },
    limit: (key, values) => guard(() => tellLimit(key, values)),
    get native() {
      return typeof native === 'function' ? native() : native;
    },
    logos,
    asset,
    env,
  };
  ctx.on('gesture', () => (touched = true));
  const { createLimit } = modules.find((module) => module.createLimit) ?? {};
  const tellLimit = createLimit?.(ctx) ?? (() => {});

  for (const module of modules) {
    if (typeof module.create !== 'function') continue;
    const part = guard(() => module.create(ctx));
    if (part) parts.push(part);
  }

  const onVisibility = () => ctx.emit('visible', document.visibilityState !== 'hidden');
  const onGesture = (event) => ctx.emit('gesture', event);

  function start() {
    if (running) return;
    running = true;
    document.addEventListener('visibilitychange', onVisibility);
    for (const name of GESTURES) window.addEventListener(name, onGesture, { capture: true, passive: true });
    for (const part of parts) guard(() => part.start?.());
  }

  function stop() {
    if (!running) return;
    running = false;
    document.removeEventListener('visibilitychange', onVisibility);
    for (const name of GESTURES) window.removeEventListener(name, onGesture, { capture: true });
    for (const part of parts) guard(() => part.stop?.());
  }

  /** One `UiMessage`, as JSON text or an object. Runs at once, so a key press may still open a tab. */
  function send(json) {
    const message = typeof json === 'string' ? guard(() => JSON.parse(json)) : json;
    if (!message?.type) return;
    for (const part of parts) {
      if (part.handles?.includes(message.type)) guard(() => part.handle(message));
    }
  }

  return { send, start, stop, ctx };
}
