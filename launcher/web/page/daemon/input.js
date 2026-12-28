// The buttons the interface can't read from its canvas: controllers, media and TV remote keys, the browser's Back
// and a phone's keyboard. The rules are the desktop's (crates/core/src/buttons.rs, crates/launcherd/src/input).

import { swipes } from './swipe.js';

const INPUT_FILE = '/config/input.json';
const HOLD_FOR_HOME_MS = 1000;
const STICK_PRESS = 16000 / 32768;
const STICK_RELEASE = 11000 / 32768;
const MOVES = new Set(['up', 'down', 'left', 'right', 'rowPrev', 'rowNext']);
const REPEATS = new Set([...MOVES, 'fastForward', 'rewind', 'volumeUp', 'volumeDown']);
// The daemon acts on `desktop` itself and never sends it; a page has no desktop to go to.
const NEVER_SENT = new Set(['desktop']);

// The order of the Gamepad API's standard mapping. The triggers (6, 7) mean nothing on the desktop either.
const PAD_BUTTONS = ['a', 'b', 'x', 'y', 'lb', 'rb', null, null, 'back', 'start', 'ls', 'rs', null, null, null, null, 'guide'];
const DPAD = [[12, 'up'], [13, 'down'], [14, 'left'], [15, 'right']];
const PAD_DEFAULTS = { a: 'ok', b: 'back', lb: 'rowPrev', rb: 'rowNext', guide: 'home', back: 'back', start: 'menu' };

// Windows virtual-key codes, which `keyCode` also uses: what input.json is written in.
const LOCKED_KEYS = new Set([37, 38, 39, 40, 13, 27, 36]);
const KEY_DEFAULTS = {
  32: 'ok', 8: 'back', 166: 'back', 172: 'home', 93: 'menu', 33: 'rowPrev', 34: 'rowNext', 179: 'playPause',
  250: 'playPause', 178: 'stop', 176: 'fastForward', 177: 'rewind', 175: 'volumeUp', 174: 'volumeDown', 173: 'mute',
  170: 'voice',
};
for (let digit = 0; digit <= 9; digit += 1) KEY_DEFAULTS[48 + digit] = KEY_DEFAULTS[96 + digit] = `digit${digit}`;
const INTERFACE_READS = new Set([32, 8, 33, 34]);
for (let digit = 0; digit <= 9; digit += 1) INTERFACE_READS.add(48 + digit).add(96 + digit);

const LOCKED_DEFAULTS = { 37: 'left', 38: 'up', 39: 'right', 40: 'down', 13: 'ok', 27: 'back', 36: 'home' };
const MODIFIER_KEYS = new Set([16, 17, 18, 91, 92]);

// Browsers disagree on `keyCode` for these, so the name decides.
const KEY_NAMES = {
  GoBack: 166, BrowserBack: 166, XF86Back: 166, BrowserHome: 172, GoHome: 172, ContextMenu: 93,
  MediaPlayPause: 179, MediaPlay: 250, MediaPause: 179, MediaStop: 178, MediaTrackNext: 176, MediaTrackPrevious: 177,
  MediaFastForward: 176, MediaRewind: 177, AudioVolumeUp: 175, AudioVolumeDown: 174, AudioVolumeMute: 173,
  BrowserSearch: 170,
};
// Remote buttons with no Windows key. TV remotes rarely have Menu, and the TV keeps Home for itself.
const REMOTE_NAMES = {
  ChannelUp: 'rowNext', ChannelDown: 'rowPrev',
  ColorF0Red: 'rowPrev', ColorF1Green: 'rowNext', ColorF2Yellow: 'menu', ColorF3Blue: 'home',
};
// Tizen and webOS often give only a code.
const REMOTE_CODES = {
  10009: 'back', 461: 'back', 415: 'playPause', 10252: 'playPause', 413: 'stop', 417: 'fastForward', 412: 'rewind',
  427: 'rowNext', 428: 'rowPrev', 403: 'rowPrev', 404: 'rowNext', 405: 'menu', 406: 'home',
  447: 'volumeUp', 448: 'volumeDown', 449: 'mute',
};

// Some presses open nothing, so what is open is only an upper bound. The limit keeps Back from trapping anyone.
const MOST_OPEN = 6;
const SAME_PRESS_MS = 500;
// A phone's Backspace in an empty field sends no event, so the field is never empty.
const KEEP = '\u200b';

const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);

function mods(b) {
  return `${b.ctrl ? 'c' : ''}${b.alt ? 'a' : ''}${b.shift ? 's' : ''}${b.win ? 'w' : ''}`;
}

/** input.json's name for a key, such as `key:116` or `key:68:3`. */
function keyButton(vk, event) {
  const held = (event.ctrlKey ? 1 : 0) | (event.altKey ? 2 : 0) | (event.shiftKey ? 4 : 0) | (event.metaKey ? 8 : 0);
  return held ? `key:${vk}:${held}` : `key:${vk}`;
}

function readMap(text) {
  let file = {};
  try {
    file = JSON.parse(text ?? '{}') ?? {};
  } catch {
    // As on the desktop: a broken file means the buttons as they came.
  }
  const list = (value) => (Array.isArray(value) ? value : []);
  const time = (value, normal) => (Number.isFinite(value) && value >= 20 ? value : normal);
  const keys = new Map();
  for (const b of list(file.keyboard)) {
    if (mods(b) || !LOCKED_KEYS.has(b.vk)) keys.set(`${b.vk}:${mods(b)}`, b.action ?? null);
  }
  const pads = [0, 1, 2, 3].map((slot) => {
    const pad = { ...PAD_DEFAULTS };
    const bindings = list(file.gamepad);
    for (const b of bindings.filter((one) => one.slot == null)) pad[b.button] = b.action ?? null;
    for (const b of bindings.filter((one) => one.slot === slot)) pad[b.button] = b.action ?? null;
    const missing = ['ok', 'back'].filter((action) => !Object.values(pad).includes(action));
    for (const action of missing) pad[action === 'ok' ? 'a' : 'b'] = action;
    return pad;
  });
  return {
    keys,
    pads,
    delay: time(file.repeatDelayMs, 400),
    interval: time(file.repeatIntervalMs, 120),
    chord: time(file.chordHoldMs, 500),
    holdForHome: file.holdForHome !== false,
  };
}

/** The Buttons screen's view of a controller: every button pressed or let go since the last look. */
function padTest(pad) {
  const look = () => new Set(pad.buttons.flatMap((button, index) => {
    const move = DPAD.find(([at]) => at === index)?.[1];
    const name = move ? `dpad${move[0].toUpperCase()}${move.slice(1)}` : PAD_BUTTONS[index];
    return button.pressed && name ? [name] : [];
  }));
  let before = look();
  return function changes(now) {
    pad = now;
    const down = look();
    const list = [
      ...[...down].filter((name) => !before.has(name)).map((button) => ({ button, released: false })),
      ...[...before].filter((name) => !down.has(name)).map((button) => ({ button, released: true })),
    ];
    before = down;
    return list;
  };
}

/** What is held on a controller, with or without a job: a press is anything new in it. */
function heldOn(pad) {
  const held = new Set();
  pad.buttons.forEach((button, index) => { if (button.pressed) held.add(index); });
  const [x = 0, y = 0] = pad.axes;
  const push = Math.max(Math.abs(x), Math.abs(y));
  if (push >= STICK_PRESS) held.add('stick');
  return { held, resting: held.size === 0 && push < STICK_RELEASE };
}

/** One controller: `update` gives the actions since the last look. */
function controller() {
  let before = new Set();
  let stick = null;
  let held = null;
  let next = 0;
  let chordSince = null;
  let chordTouched = false;
  let backSince = null;
  let wentHome = false;

  function direction(pad, standard) {
    const [x = 0, y = 0] = pad.axes;
    const along = { left: -x, right: x, up: -y, down: y };
    const across = stick === 'left' || stick === 'right' ? Math.abs(y) : Math.abs(x);
    const keeps = stick && along[stick] >= STICK_RELEASE && !(across >= STICK_PRESS && across > along[stick]);
    if (!keeps) {
      if (Math.max(Math.abs(x), Math.abs(y)) < STICK_PRESS) stick = null;
      else if (Math.abs(x) > Math.abs(y)) stick = x > 0 ? 'right' : 'left';
      else stick = y > 0 ? 'down' : 'up';
    }
    const cross = standard && DPAD.find(([index]) => pad.buttons[index]?.pressed);
    return cross ? cross[1] : stick;
  }

  return function update(pad, now, inFront, map) {
    const out = [];
    const standard = pad.mapping === 'standard';
    const means = map.pads[pad.index] ?? map.pads[0];
    const down = new Set();
    pad.buttons.forEach((button, index) => {
      // Without the standard mapping only the first two buttons are where they are expected.
      if (button.pressed && PAD_BUTTONS[index] && (standard || index < 2)) down.add(PAD_BUTTONS[index]);
    });
    const act = (button) => { if (means[button]) out.push(means[button]); };

    const [back, start] = [down.has('back'), down.has('start')];
    if (back && start) {
      chordTouched = true;
      chordSince ??= now;
      if (!wentHome && now - chordSince >= map.chord) {
        wentHome = true;
        out.push('home');
      }
    } else {
      chordSince = null;
    }
    if (back && !start && !chordTouched && map.holdForHome) {
      backSince ??= now;
      if (!wentHome && now - backSince >= HOLD_FOR_HOME_MS) {
        wentHome = true;
        out.push('home');
      }
    } else {
      backSince = null;
    }
    if (!back && !start) {
      // Alone they count when let go: until then they could become the chord.
      if (!chordTouched && !wentHome) for (const b of ['back', 'start']) if (before.has(b)) act(b);
      chordTouched = false;
      wentHome = false;
    }
    for (const button of down) if (!before.has(button) && button !== 'back' && button !== 'start') act(button);
    before = down;

    const move = direction(pad, standard);
    if (move !== held) {
      held = move;
      next = now + map.delay;
      if (move) out.push(move);
    } else if (move && now >= next) {
      out.push(move);
      // After a slow frame count again rather than burst.
      next = next + map.interval <= now ? now + map.interval : next + map.interval;
    }
    return inFront ? out : [];
  };
}

export function create(ctx) {
  const { env } = ctx;
  const { window, document } = env;
  const listening = [];
  const controllers = new Map();
  const forwarded = new WeakSet();
  let map = null;
  // A backup is unpacked at its own pace and nothing tells when: from then on every press looks again.
  let restored = false;
  let frame = null;
  let canvas = null;
  let field = null;
  let typed = KEEP;
  let composing = false;
  let open = 0;
  // What the interface says, once it has said it; until then `open` is counted.
  let atHome = null;
  let guarded = false;
  let backKeyAt = -Infinity;
  let started = false;
  let viewer = false;
  let testing = false;
  const tests = new Map();
  const heldKeys = new Map();
  const told = { pad: false, person: false };

  function listen(target, event, fn, options) {
    target.addEventListener(event, fn, options);
    listening.push(() => target.removeEventListener(event, fn, options));
  }

  function buttons() {
    map ??= readMap((ctx.visitFiles?.get('input.json') ?? ctx.store.files.read(INPUT_FILE)));
    return map;
  }

  // Browsers unlock sound for a key or a tap but not for a controller, so the first of each is told.
  function gesture(kind) {
    if (told[kind]) return;
    told[kind] = true;
    ctx.emit('gesture');
  }

  // ----- The browser's Back -----

  function away() {
    return viewer || (atHome === null ? open > 0 : !atHome);
  }

  function guard() {
    if (guarded) return;
    guarded = true;
    window.history.pushState({ tenfoot: 'back' }, '');
  }

  function track(action) {
    if (action === 'ok' || action === 'menu') {
      open = Math.min(open + 1, MOST_OPEN);
      if (atHome === null) guard();
    } else if (action === 'back') {
      open = Math.max(open - 1, 0);
    } else if (action === 'home') {
      open = 0;
    }
  }

  function wentBack() {
    if (!guarded) return;
    guarded = false;
    if (env.now() - backKeyAt < SAME_PRESS_MS) {
      backKeyAt = -Infinity;
      if (away()) guard();
      return;
    }
    if (!away()) {
      window.history.back();
      return;
    }
    act('back');
    if (away()) guard();
  }

  function act(action) {
    if (NEVER_SENT.has(action)) return;
    track(action);
    // The viewer closes during the emit, and the same press must not reach the interface as well.
    const inViewer = viewer;
    if (inViewer) ctx.emit('viewerAction', action);
    if (!inViewer || action === 'home') ctx.send({ type: 'input', action });
  }

  /** While the Buttons screen or the setup's button test listens, it hears every press by name. */
  function rawPress(deviceId, button, action, released) {
    const press = { deviceId, button, action: action ?? null };
    if (released) press.released = true;
    ctx.send({ type: 'setupEvent', event: { kind: 'rawPress', press } });
  }

  function rawKey(event) {
    const vk = KEY_NAMES[event.key] ?? event.keyCode;
    if (!vk || MODIFIER_KEYS.has(vk) || event.repeat) return;
    const { action } = keyAction(event);
    const plain = !(event.ctrlKey || event.altKey || event.shiftKey || event.metaKey);
    const today = action ?? (plain ? LOCKED_DEFAULTS[vk] ?? KEY_DEFAULTS[vk] : null);
    const off = buttons().keys.get(`${vk}:`) === null && plain;
    rawPress('keyboard', keyButton(vk, event), off ? null : today, event.type === 'keyup');
  }

  function keyUp(event) {
    if (testing && !forwarded.has(event)) rawKey(event);
  }

  // ----- Keys -----

  function keyAction(event) {
    const vk = KEY_NAMES[event.key] ?? event.keyCode;
    const held = mods({ ctrl: event.ctrlKey, alt: event.altKey, shift: event.shiftKey, win: event.metaKey });
    const changed = buttons().keys.get(`${vk}:${held}`);
    if (changed !== undefined) return { action: changed, changed: true };
    if (held) return { action: null };
    const remote = REMOTE_NAMES[event.key] ?? REMOTE_CODES[event.keyCode];
    if (remote) return { action: remote };
    // `keyCode` alone is not trusted for the rest: 173 is a minus sign in Firefox.
    if (has(KEY_NAMES, event.key)) return { action: KEY_DEFAULTS[vk] };
    return { action: null, own: INTERFACE_READS.has(vk) ? KEY_DEFAULTS[vk] : null };
  }

  /** A held key steps at the controller's pace, or acts once. */
  function repeats(event, action) {
    const { delay, interval } = buttons();
    const now = env.now();
    const id = `${event.key}:${event.keyCode}`;
    if (!event.repeat || !heldKeys.has(id)) {
      heldKeys.clear();
      heldKeys.set(id, now + delay);
      return true;
    }
    if (!REPEATS.has(action) || now < heldKeys.get(id)) return false;
    heldKeys.set(id, now + interval);
    return true;
  }

  function keyDown(event) {
    if (forwarded.has(event)) return;
    ctx.lastInput = 'key';
    if (restored) map = null;
    gesture('person');
    if (testing) rawKey(event);
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(event.target?.tagName ?? '');
    const { action, changed, own } = keyAction(event);
    if (!action) {
      if (event.repeat || typing) return;
      if (event.key === 'Enter') track('ok');
      else if (event.key === 'Escape') track('back');
      else if (event.key === 'Home') track('home');
      else if (own === 'ok' || own === 'back') track(own);
      return;
    }
    if (typing && changed) return;
    // At Home the remote's Back is left to the browser, which leaves the page.
    if (action === 'back' && !changed && !away()) return;
    if (action !== 'volumeUp' && action !== 'volumeDown' && action !== 'mute') event.preventDefault();
    if (!repeats(event, action)) return;
    if (action === 'back') backKeyAt = env.now();
    act(action);
  }

  // ----- Controllers -----

  function connected() {
    return [...(env.navigator.getGamepads?.() ?? [])].filter((pad) => pad?.connected);
  }

  function poll() {
    frame = null;
    const pads = connected();
    for (const index of controllers.keys()) if (!pads.some((pad) => pad.index === index)) controllers.delete(index);
    const inFront = document.hasFocus();
    for (const pad of pads) {
      if (!controllers.has(pad.index)) {
        controllers.set(pad.index, { update: controller(), held: new Set(), waking: false });
      }
      const known = controllers.get(pad.index);
      const { held, resting } = heldOn(pad);
      if (inFront && [...held].some((button) => !known.held.has(button))) pressed(known);
      known.held = held;
      const actions = known.update(pad, env.now(), inFront && !testing && !known.waking, buttons());
      if (testing) testPad(pad, known.waking);
      if (resting) known.waking = false;
      for (const action of actions) {
        gesture('pad');
        act(action);
      }
    }
    if (pads.length) schedule();
  }

  /** Asked before anything else hears of the press: `gesture` wakes the page too. */
  function pressed(known) {
    ctx.lastInput = 'pad';
    if (restored) map = null;
    // The waking press stays without effect until everything is let go.
    if (ctx.wake?.() === true) known.waking = true;
    ctx.emit('press');
  }

  function testPad(pad, waking) {
    if (!tests.has(pad.index)) tests.set(pad.index, padTest(pad));
    for (const { button, released } of tests.get(pad.index)(pad)) {
      if (waking) continue;
      const move = button.startsWith('dpad') ? button.slice(4).toLowerCase() : null;
      rawPress(`xinput-${pad.index}`, button, move ?? (buttons().pads[pad.index] ?? buttons().pads[0])[button], released);
    }
  }

  function test(on) {
    testing = on;
    tests.clear();
    // What is held now was pressed before the test.
    if (on) for (const pad of connected()) tests.set(pad.index, padTest(pad));
  }

  function schedule() {
    if (started && frame === null && document.visibilityState === 'visible') frame = window.requestAnimationFrame(poll);
  }

  function rest() {
    if (frame !== null) window.cancelAnimationFrame(frame);
    frame = null;
  }

  function visibility() {
    if (document.visibilityState !== 'visible') rest();
    else if (connected().length) schedule();
  }

  // ----- A phone's keyboard -----

  // The interface has no message for text: it types from the canvas's key events, so the text arrives as those.
  function type(key) {
    for (const name of ['keydown', 'keyup']) {
      const event = new window.KeyboardEvent(name, { key, cancelable: true });
      forwarded.add(event);
      canvas.dispatchEvent(event);
    }
  }

  function fieldChanged() {
    const [before, after] = [[...typed], [...field.value]];
    let same = 0;
    while (same < before.length && before[same] === after[same]) same += 1;
    for (let i = same; i < before.length; i += 1) type('Backspace');
    for (const character of after.slice(same)) if (character !== KEEP) type(character);
    typed = field.value;
    if (!composing && !typed.startsWith(KEEP)) clearField();
  }

  function clearField() {
    field.value = KEEP;
    typed = KEEP;
    field.setSelectionRange(KEEP.length, KEEP.length);
  }

  function fieldKey(event) {
    if (event.isComposing || !/^(Enter|Escape|Tab|Arrow)/.test(event.key)) return;
    event.preventDefault();
    type(event.key);
  }

  function makeField() {
    field = document.createElement('input');
    const attributes = {
      type: 'text', 'aria-label': 'Text', tabindex: '-1', autocomplete: 'off', autocapitalize: 'none',
      autocorrect: 'off', spellcheck: 'false', enterkeyhint: 'done',
    };
    for (const [name, value] of Object.entries(attributes)) field.setAttribute(name, value);
    // 16px: a phone zooms the page into anything smaller.
    Object.assign(field.style, {
      position: 'fixed', left: '0', bottom: '0', width: '1px', height: '1px', padding: '0', border: '0',
      opacity: '0', fontSize: '16px', pointerEvents: 'none',
    });
    listen(field, 'input', fieldChanged);
    listen(field, 'keydown', fieldKey);
    listen(field, 'compositionstart', () => { composing = true; });
    listen(field, 'compositionend', () => { composing = false; });
    document.body.append(field);
  }

  function keyboard(show) {
    if (!findCanvas()) return;
    if (show) {
      if (!field) makeField();
      clearField();
      field.focus({ preventScroll: true });
    } else if (field) {
      field.blur();
      canvas.focus({ preventScroll: true });
    }
  }

  function wantsStill() {
    try {
      return JSON.parse(ctx.store.files.read('config.json') ?? '{}').reduceMotion === true;
    } catch {
      return false; // a damaged file: session.js tells the person
    }
  }

  // ----- The canvas -----

  function findCanvas() {
    if (canvas) return canvas;
    canvas = document.querySelector('#canvas');
    if (!canvas) return null;
    canvas.style.touchAction = 'none';
    canvas.style.overscrollBehavior = 'none';
    // A pinch on a touchpad arrives as Ctrl and the wheel; Safari has its own event.
    listen(canvas, 'wheel', (event) => { if (event.ctrlKey) event.preventDefault(); }, { passive: false });
    listen(canvas, 'gesturestart', (event) => event.preventDefault());
    listen(canvas, 'contextmenu', (event) => event.preventDefault());
    return canvas;
  }

  ctx.on('home', () => track('home'));
  ctx.on('viewer', (shown) => {
    viewer = shown;
    if (away()) guard();
  });
  ctx.on('atHome', (value) => {
    atHome = value;
    if (away()) guard();
  });

  return {
    // The settings part answers `setup`; this one only listens for the button test.
    // It comes first in index.js, so what `buttons` and `saveInputMap` change is already saved.
    handles: ['systemKeyboard', 'setup', 'buttons', 'restore'],
    handle(message) {
      if (message.type !== 'systemKeyboard') map = null;
      if (message.type === 'restore') restored = true;
      if (message.type === 'setup' && message.request?.kind === 'inputTest') test(message.request.on);
      if (message.type === 'systemKeyboard') keyboard(message.show);
    },
    start() {
      if (started) return;
      started = true;
      findCanvas();
      // Capture: the canvas may stop its own events.
      listen(window, 'keydown', keyDown, true);
      listen(window, 'keyup', keyUp, true);
      listen(window, 'pointerdown', () => { ctx.lastInput = 'key'; }, true);
      // Before the next one: a swipe is no press.
      swipes({
        listen, window, now: env.now, canvas: findCanvas, act,
        native: () => (ctx.native?.pull_start ? ctx.native : null),
        still: () => env.window.matchMedia?.('(prefers-reduced-motion: reduce)').matches || wantsStill(),
      });
      listen(window, 'pointerup', (event) => {
        findCanvas();
        gesture('person');
        if (!event.target || event.target === canvas || event.target === window) track('ok');
      }, true);
      listen(window, 'popstate', wentBack);
      listen(window, 'gamepadconnected', schedule);
      listen(document, 'visibilitychange', visibility);
      visibility();
    },
    stop() {
      started = false;
      rest();
      for (const remove of listening.splice(0)) remove();
      controllers.clear();
      heldKeys.clear();
      field?.remove();
      field = null;
      canvas = null;
    },
  };
}
