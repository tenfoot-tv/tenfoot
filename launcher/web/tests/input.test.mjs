import assert from 'node:assert/strict';
import { test } from 'node:test';
import { create } from '../page/daemon/input.js';

class Target {
  listeners = {};
  addEventListener(type, fn) { (this.listeners[type] ??= new Set()).add(fn); }
  removeEventListener(type, fn) { this.listeners[type]?.delete(fn); }
  dispatchEvent(event) { this.fire(event.type, event); return true; }
  fire(type, event = {}) {
    const e = { type, prevented: false, target: this, preventDefault() { this.prevented = true; }, ...event };
    for (const fn of [...(this.listeners[type] ?? [])]) fn(e);
    return e;
  }
}
class Element extends Target {
  style = {};
  value = '';
  attributes = {};
  setAttribute(k, v) { this.attributes[k] = v; }
  setSelectionRange() {}
  focus() { this.document.activeElement = this; }
  blur() { this.document.activeElement = null; }
  remove() { this.removed = true; }
}

function page({ file = null } = {}) {
  const frames = [];
  const pads = [null, null, null, null];
  const window = new Target();
  const document = new Target();
  const element = () => Object.assign(new Element(), { document });
  const canvas = element();
  const typed = [];
  canvas.addEventListener('keydown', (e) => typed.push(e.key));
  const made = [];
  Object.assign(document, {
    visibilityState: 'visible',
    focused: true,
    hasFocus() { return this.focused; },
    querySelector: () => canvas,
    createElement: () => { const e = element(); made.push(e); return e; },
    body: { append() {} },
  });
  const history = {
    entries: ['before', 'page'], at: 1,
    pushState() { this.entries.length = this.at + 1; this.entries.push('guard'); this.at += 1; },
    back() { if (this.at > 0) { this.at -= 1; if (this.at > 0) window.fire('popstate'); } },
  };
  Object.assign(window, {
    history,
    KeyboardEvent: class { constructor(type, init) { Object.assign(this, init, { type }); } },
    requestAnimationFrame: (fn) => frames.push(fn),
    cancelAnimationFrame: () => { frames.length = 0; },
    setTimeout: () => 0,
    clearTimeout() {},
  });
  let now = 0;
  const sent = [];
  const events = {};
  const emitted = [];
  const config = { file, reads: 0 };
  const result = {};
  const ctx = {
    send: (m) => sent.push(m),
    store: { files: { read: (path) => { config.reads += 1; return path === '/config/input.json' ? config.file : null; } } },
    on: (name, fn) => { events[name] = fn; },
    emit: (name, value) => { emitted.push(name); result.onEmit?.(name, value); },
    env: { window, document, navigator: { getGamepads: () => pads }, now: () => now },
  };
  const module = create(ctx);
  module.start();
  return Object.assign(result, {
    ctx, sent, window, document, canvas, history, frames, typed, made, emitted, events, module, config,
    actions: () => sent.splice(0).map((m) => { assert.equal(m.type, 'input'); return m.action; }),
    plug(index = 0, mapping = 'standard') {
      pads[index] = { index, mapping, connected: true, axes: [0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false })) };
      window.fire('gamepadconnected');
      return pads[index];
    },
    unplug(index = 0) { pads[index] = null; window.fire('gamepaddisconnected'); },
    until(time) { while (now < time) { now += 10; for (const fn of frames.splice(0)) fn(now); } },
    key: (key, more = {}) => window.fire('keydown', { key, keyCode: 0, ...more }),
  });
}
const press = (p, pad, button) => {
  pad.buttons[button].pressed = true;
  p.until(p.t = (p.t ?? 0) + 20);
  pad.buttons[button].pressed = false;
  p.until(p.t += 20);
};

test('every pad button does what it does on the desktop', () => {
  const p = page();
  const pad = p.plug();
  for (const b of [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15, 16]) press(p, pad, b);
  assert.deepEqual(p.actions(), ['ok', 'back', 'rowPrev', 'rowNext', 'back', 'menu', 'up', 'down', 'left', 'right', 'home']);
});

test('a held direction waits 400 ms, then steps every 120 ms', () => {
  const p = page();
  const pad = p.plug();
  pad.buttons[13].pressed = true;
  p.until(400);
  assert.deepEqual(p.actions(), ['down']);
  p.until(410);
  assert.deepEqual(p.actions(), ['down']);
  p.until(650);
  assert.equal(p.actions().length, 2);
});

test('OK held acts once', () => {
  const p = page();
  p.plug().buttons[0].pressed = true;
  p.until(3000);
  assert.deepEqual(p.actions(), ['ok']);
});

test('the stick moves past half way and does not flicker at the edge', () => {
  const p = page();
  const pad = p.plug();
  pad.axes = [0.4, 0]; p.until(20);
  assert.deepEqual(p.actions(), []);
  pad.axes = [0.6, 0]; p.until(40);
  pad.axes = [0.4, 0]; p.until(60);
  pad.axes = [0.6, 0]; p.until(80);
  assert.deepEqual(p.actions(), ['right']);
  pad.axes = [0, 0]; p.until(100);
  pad.axes = [0, -1]; p.until(120);
  assert.deepEqual(p.actions(), ['up']);
});

test('Back and Start held together go home, and count as nothing else', () => {
  const p = page();
  const pad = p.plug();
  pad.buttons[8].pressed = pad.buttons[9].pressed = true;
  p.until(1500);
  pad.buttons[8].pressed = pad.buttons[9].pressed = false;
  p.until(1600);
  assert.deepEqual(p.actions(), ['home']);
});

test('Back held for a second goes home, without a Back when let go', () => {
  const p = page();
  const pad = p.plug();
  pad.buttons[8].pressed = true; p.until(1100);
  pad.buttons[8].pressed = false; p.until(1200);
  assert.deepEqual(p.actions(), ['home']);
});

test('nothing polls without a pad, or while the page is hidden', () => {
  const p = page();
  assert.equal(p.frames.length, 0);
  p.plug();
  assert.equal(p.frames.length, 1);
  p.document.visibilityState = 'hidden';
  p.document.fire('visibilitychange');
  assert.equal(p.frames.length, 0);
  p.document.visibilityState = 'visible';
  p.document.fire('visibilitychange');
  assert.equal(p.frames.length, 1);
  p.unplug();
  p.until(20);
  assert.equal(p.frames.length, 0);
});

test('a button pressed while another window is in front does nothing, also on return', () => {
  const p = page();
  const pad = p.plug();
  p.document.focused = false;
  pad.buttons[0].pressed = true; p.until(50);
  p.document.focused = true; p.until(100);
  assert.deepEqual(p.actions(), []);
});

test('input.json changes a pad button, for one pad or all', () => {
  const file = JSON.stringify({ gamepad: [{ button: 'y', action: 'menu' }, { button: 'x', slot: 1, action: 'playPause' }] });
  const p = page({ file });
  const [one, two] = [p.plug(0), p.plug(1)];
  press(p, one, 3); press(p, one, 2); press(p, two, 2);
  assert.deepEqual(p.actions(), ['menu', 'playPause']);
});

test('a pad left without OK gets A back', () => {
  const p = page({ file: JSON.stringify({ gamepad: [{ button: 'a', action: null }] }) });
  press(p, p.plug(), 0);
  assert.deepEqual(p.actions(), ['ok']);
});

test('a broken input.json leaves the buttons as they came', () => {
  const p = page({ file: '{ nope' });
  press(p, p.plug(), 0);
  assert.deepEqual(p.actions(), ['ok']);
});

test('keys the interface reads itself are not sent again', () => {
  const p = page();
  for (const [key, keyCode] of [['ArrowUp', 38], ['Enter', 13], [' ', 32], ['Escape', 27], ['Backspace', 8], ['Home', 36], ['PageUp', 33], ['7', 55], ['q', 81]]) {
    assert.equal(p.key(key, { keyCode }).prevented, false);
  }
  assert.deepEqual(p.actions(), []);
});

test('media and remote keys are sent by name', () => {
  const p = page();
  const keys = ['MediaPlayPause', 'MediaPlay', 'MediaStop', 'MediaTrackNext', 'MediaTrackPrevious', 'BrowserHome', 'ContextMenu'];
  for (const key of keys) p.key(key);
  assert.deepEqual(p.actions(), ['playPause', 'playPause', 'stop', 'fastForward', 'rewind', 'home', 'menu']);
});

test('TV remotes without key names are read by code', () => {
  const p = page();
  for (const keyCode of [415, 413, 417, 412, 10252, 427, 428]) p.key('Unidentified', { keyCode });
  assert.deepEqual(p.actions(), ['playPause', 'stop', 'fastForward', 'rewind', 'playPause', 'rowNext', 'rowPrev']);
});

test('a held Play acts once; a held fast-forward keeps the paced steps', () => {
  const p = page();
  p.key('MediaPlayPause'); p.key('MediaPlayPause', { repeat: true });
  assert.deepEqual(p.actions(), ['playPause']);
});

test('a key changed in input.json is sent, a locked one is not', () => {
  const file = JSON.stringify({ keyboard: [{ vk: 116, action: 'menu' }, { vk: 32, action: 'playPause' }, { vk: 13, action: 'menu' }, { vk: 179, action: null }] });
  const p = page({ file });
  assert.equal(p.key('F5', { keyCode: 116 }).prevented, true);
  p.key(' ', { keyCode: 32 }); p.key('Enter', { keyCode: 13 }); p.key('MediaPlayPause', { keyCode: 179 });
  assert.deepEqual(p.actions(), ['menu', 'playPause']);
});

test('the browser Back leaves from Home', () => {
  const p = page();
  p.history.back();
  assert.equal(p.history.at, 0);
  assert.deepEqual(p.actions(), []);
});

test('after something was opened the browser Back is Tenfoot\'s Back, then leaves', () => {
  const p = page();
  p.key('Enter', { keyCode: 13 }); p.key('Enter', { keyCode: 13 });
  p.history.back(); p.history.back();
  assert.deepEqual(p.actions(), ['back', 'back']);
  p.history.back();
  assert.equal(p.history.at, 0);
});

test('Home forgets what was open: the next Back leaves', () => {
  const p = page();
  p.window.fire('pointerup');
  p.events.home();
  p.history.back();
  assert.equal(p.history.at, 0);
  assert.deepEqual(p.actions(), []);
});

test('a remote whose Back is both a key and the browser Back counts once', () => {
  const p = page();
  for (let i = 0; i < 3; i++) p.key('Enter', { keyCode: 13 });
  p.key('GoBack', { keyCode: 10009 });
  p.history.back();
  assert.deepEqual(p.actions(), ['back']);
});

test('gesture is told once per kind, not on every press', () => {
  const p = page();
  press(p, p.plug(), 0);
  assert.deepEqual(p.emitted.filter((name) => name === 'gesture'), ['gesture']);
  p.key('q'); p.key('q'); p.window.fire('pointerup');
  assert.deepEqual(p.emitted.filter((name) => name === 'gesture'), ['gesture', 'gesture']);
});

test('the canvas keeps touches to itself; the page still zooms elsewhere', () => {
  const p = page();
  assert.equal(p.canvas.style.touchAction, 'none');
  assert.equal(p.canvas.fire('wheel', { ctrlKey: true }).prevented, true);
  assert.equal(p.canvas.fire('wheel', { ctrlKey: false }).prevented, false);
  assert.equal(p.window.fire('wheel', { ctrlKey: true }).prevented, false);
});

test('the phone keyboard opens, types into the interface and closes', () => {
  const p = page();
  p.module.handle({ type: 'systemKeyboard', show: true });
  const input = p.made[0];
  assert.equal(p.document.activeElement, input);
  const empty = input.value;
  input.value = `${empty}hé`; input.fire('input');
  input.value = `${empty}ha`; input.fire('input');
  assert.deepEqual(p.typed, ['h', 'é', 'Backspace', 'a']);
  p.typed.length = 0;
  input.value = empty; input.fire('input');
  input.value = ''; input.fire('input');
  assert.deepEqual(p.typed, ['Backspace', 'Backspace', 'Backspace'], 'Backspace also reaches text typed before');
  p.typed.length = 0;
  assert.equal(input.fire('keydown', { key: 'Enter' }).prevented, true);
  assert.deepEqual(p.typed, ['Enter']);
  p.module.handle({ type: 'systemKeyboard', show: false });
  assert.equal(p.document.activeElement, p.canvas);
});

test('stop lets go of everything', () => {
  const p = page();
  p.plug();
  p.module.stop();
  p.key('MediaPlayPause');
  p.until(50);
  assert.deepEqual(p.actions(), []);
  assert.equal(p.frames.length, 0);
});

test('with a film or picture open, buttons go to the viewer', () => {
  const p = page();
  const told = [];
  p.onEmit = (name, value) => { if (name === 'viewerAction') told.push(value); };
  p.events.viewer(true);
  const pad = p.plug();
  press(p, pad, 0); press(p, pad, 15);
  assert.deepEqual(told, ['ok', 'right']);
  assert.deepEqual(p.actions(), []);
  press(p, pad, 16);
  assert.deepEqual(p.actions(), ['home']);
  p.events.viewer(false);
  press(p, pad, 0);
  assert.deepEqual(p.actions(), ['ok']);
});

test('the Buttons screen hears each press and release; a pad does nothing else meanwhile', () => {
  const p = page();
  const pad = p.plug(1);
  p.until(p.t = 20);
  p.module.handle({ type: 'setup', id: 1, request: { kind: 'inputTest', on: true } });
  press(p, pad, 3); press(p, pad, 12);
  const raw = (deviceId, button, action, released) => (
    { type: 'setupEvent', event: { kind: 'rawPress', press: { deviceId, button, action, ...(released && { released }) } } });
  assert.deepEqual(p.sent.splice(0), [
    raw('xinput-1', 'y', null), raw('xinput-1', 'y', null, true),
    raw('xinput-1', 'dpadUp', 'up'), raw('xinput-1', 'dpadUp', 'up', true),
  ]);
  p.key('F5', { keyCode: 116, ctrlKey: true, altKey: true });
  p.key('Enter', { keyCode: 13 });
  p.window.fire('keyup', { key: 'Enter', keyCode: 13 });
  assert.deepEqual(p.sent.splice(0), [raw('keyboard', 'key:116:3', null), raw('keyboard', 'key:13', 'ok'), raw('keyboard', 'key:13', 'ok', true)]);
  p.module.handle({ type: 'setup', id: 2, request: { kind: 'inputTest', on: false } });
  press(p, pad, 0);
  assert.deepEqual(p.actions(), ['ok']);
});

test('told what is on screen, Back goes by that and not by counting', () => {
  const p = page();
  p.events.atHome(true);
  p.key('Enter', { keyCode: 13 });
  p.history.back();
  assert.equal(p.history.at, 0, 'the press opened nothing, so Back leaves');
  assert.deepEqual(p.actions(), []);
});

test('told it is away from home, Back is Tenfoot\'s Back however deep it is', () => {
  const p = page();
  p.events.atHome(false);
  for (let i = 0; i < 10; i++) p.history.back();
  assert.equal(p.actions().length, 10);
  p.key('GoBack', { keyCode: 10009 });
  assert.deepEqual(p.actions(), ['back']);
  p.events.atHome(true);
  p.until(1000);
  p.history.back();
  assert.equal(p.history.at, 0);
  assert.deepEqual(p.actions(), []);
});

test('a film opened from home is closed by Back', () => {
  const p = page();
  const told = [];
  p.onEmit = (name, value) => { if (name === 'viewerAction') told.push(value); };
  p.events.atHome(true);
  p.events.viewer(true);
  p.history.back();
  assert.deepEqual(told, ['back']);
});

test('Back in a film or picture closes only the viewer', () => {
  const p = page();
  p.events.viewer(true);
  p.onEmit = (name) => { if (name === 'viewerAction') p.events.viewer(false); };
  press(p, p.plug(), 1);
  assert.deepEqual(p.actions(), [], 'the viewer sends the one Back a picture needs');
});

test('the press that wakes a dark page does nothing else, also when held or let go', () => {
  for (const button of [0, 8, 13]) {
    const p = page();
    let dark = true;
    p.ctx.wake = () => { const was = dark; dark = false; return was; };
    // As limits.js: a gesture wakes the page too, so the wake must be asked first.
    p.onEmit = (name) => { if (name === 'gesture') dark = false; };
    const pad = p.plug();
    pad.buttons[button].pressed = true; p.until(1500);
    pad.buttons[button].pressed = false; p.until(1520);
    assert.deepEqual(p.actions(), [], `button ${button}`);
    p.t = 1520;
    press(p, pad, 0);
    assert.deepEqual(p.actions(), ['ok']);
    assert.equal(p.emitted.filter((name) => name === 'press').length, 2);
  }
});

test('a button with no job and the stick also wake the page', () => {
  const p = page();
  let asked = 0;
  p.ctx.wake = () => { asked += 1; return true; };
  const pad = p.plug();
  press(p, pad, 3);
  pad.axes = [1, 0]; p.until(p.t += 1000);
  assert.equal(asked, 2);
});

test('the last input is a controller or a key', () => {
  const p = page();
  press(p, p.plug(), 0);
  assert.equal(p.ctx.lastInput, 'pad');
  p.key('q');
  assert.equal(p.ctx.lastInput, 'key');
  press(p, p.plug(), 0);
  p.window.fire('pointerdown');
  assert.equal(p.ctx.lastInput, 'key');
});

test('input.json is read again only after a change', () => {
  const p = page();
  const pad = p.plug();
  p.until(p.t = 1000);
  assert.equal(p.config.reads, 1);
  p.config.file = JSON.stringify({ gamepad: [{ button: 'y', action: 'menu' }] });
  p.module.handle({ type: 'buttons', action: 'set' });
  press(p, pad, 3);
  assert.deepEqual(p.actions(), ['menu']);
  p.until(p.t += 1000);
  assert.equal(p.config.reads, 2);
});

test('buttons brought back from a backup work, however long the backup took', () => {
  const p = page();
  const pad = p.plug();
  p.module.handle({ type: 'restore', from: '' });
  press(p, pad, 0);
  p.config.file = JSON.stringify({ gamepad: [{ button: 'y', action: 'menu' }] });
  press(p, pad, 3);
  assert.deepEqual(p.actions(), ['ok', 'menu']);
});
