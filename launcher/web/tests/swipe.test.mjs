import assert from 'node:assert/strict';
import { test } from 'node:test';
import { swipes } from '../page/daemon/swipe.js';

function setup({ slides = null, still = false } = {}) {
  const listeners = {};
  const waiting = [];
  const world = { acted: [], canvasGot: [], passed: 0, now: 0, at: 0, told: [] };
  const native = slides && {
    touched: (finger) => world.told.push(`finger ${finger}`),
    pull_start: (axis, x, y) => { world.told.push(`start ${axis} ${x} ${y}`); return slides.axis === axis; },
    pull_by: (way) => { const from = world.at; world.at = Math.min(slides.most, Math.max(0, from + way)); return world.at !== from; },
    pull_end: () => world.told.push('end'),
  };
  const canvas = { getBoundingClientRect: () => ({ left: 0, top: 30 }), dispatchEvent: (event) => { world.canvasGot.push(event); send(event.type, event); } };
  const send = (type, event) => {
    const e = { type, pointerType: 'touch', pointerId: 7, isPrimary: true, target: canvas, stopImmediatePropagation() { this.stopped = true; }, ...event };
    listeners[type]?.(e);
    if (!e.stopped) world.passed += 1;
    return e;
  };
  swipes({
    listen: (_target, type, fn) => { listeners[type] = fn; },
    window: {
      PointerEvent: class { constructor(type, init) { Object.assign(this, init, { type }); } },
      setTimeout: (fn) => waiting.push(fn),
      clearTimeout: () => { waiting.length = 0; },
      requestAnimationFrame: (fn) => waiting.push(() => { world.now += 16; fn(world.now); }),
      cancelAnimationFrame: () => { waiting.length = 0; },
    },
    now: () => world.now,
    canvas: () => canvas,
    act: (action) => world.acted.push(action),
    native: () => native,
    still: () => still,
  });
  world.touch = (type, x, y, ms = 100, more = {}) => { world.now += ms; return send(type, { clientX: x, clientY: y, ...more }); };
  world.frames = (n) => { for (let i = 0; i < n; i += 1) waiting.shift()?.(); };
  world.settle = () => { while (waiting.length) waiting.shift()(); };
  return world;
}

test('a finger moving up goes down the list, one place for every step, and back again', () => {
  const w = setup();
  w.touch('pointerdown', 100, 500);
  for (let y = 490; y >= 380; y -= 10) w.touch('pointermove', 100, y);
  const down = w.acted.length;
  assert.ok(down >= 2, `${down}`);
  assert.deepEqual(new Set(w.acted), new Set(['down']));
  for (let y = 390; y <= 500; y += 10) w.touch('pointermove', 100, y);
  assert.equal(w.acted.filter((a) => a === 'up').length, down);
});

test('a swipe opens nothing: the interface sees the finger leave outside the picture, then nothing more', () => {
  const w = setup();
  w.touch('pointerdown', 100, 500);
  w.touch('pointermove', 100, 440);
  assert.deepEqual(w.canvasGot.map((e) => [e.type, e.pointerId, e.clientX < 0, e.clientY < 0]), [['pointercancel', 7, true, true]]);
  assert.equal(w.touch('pointermove', 100, 400).stopped, true);
  assert.equal(w.touch('pointerup', 100, 400).stopped, true);
});

test('a tap that trembles is still a tap', () => {
  const w = setup();
  w.touch('pointerdown', 100, 500);
  w.touch('pointermove', 104, 505);
  assert.equal(w.touch('pointerup', 104, 505).stopped, undefined);
  assert.deepEqual([w.acted, w.canvasGot], [[], []]);
});

test('sideways moves along the row, and the direction holds for the whole swipe', () => {
  const w = setup();
  w.touch('pointerdown', 300, 500);
  for (let x = 280; x >= 100; x -= 20) w.touch('pointermove', x, 500 - (300 - x) / 2);
  assert.ok(w.acted.length >= 2);
  assert.deepEqual(new Set(w.acted), new Set(['right']));
});

test('a flick goes on for a few places, and a new touch stops it', () => {
  const w = setup();
  const flick = () => {
    w.touch('pointerdown', 100, 500);
    for (let y = 480; y >= 340; y -= 20) w.touch('pointermove', 100, y, 8);
    w.touch('pointerup', 100, 340, 8);
  };
  flick();
  const during = w.acted.length;
  w.settle();
  assert.ok(w.acted.length > during && w.acted.length <= during + 6);
  flick();
  const before = w.acted.length;
  w.touch('pointerdown', 100, 500);
  w.settle();
  assert.equal(w.acted.length, before);
});

test('a finger that rests before it lifts does not flick', () => {
  const w = setup();
  w.touch('pointerdown', 100, 500);
  for (let y = 480; y >= 340; y -= 20) w.touch('pointermove', 100, y, 8);
  const during = w.acted.length;
  w.touch('pointerup', 100, 340, 300);
  w.settle();
  assert.equal(w.acted.length, during);
});

test('a page follows the finger at once, both ways, and stops at its ends', () => {
  const w = setup({ slides: { axis: 'y', most: 300 } });
  w.touch('pointerdown', 100, 500);
  w.touch('pointermove', 100, 490, 8);
  assert.equal(w.at, 0, 'no jump where the drag begins');
  w.touch('pointermove', 100, 480, 8);
  assert.equal(w.at, 10);
  w.touch('pointermove', 100, 430, 8);
  assert.equal(w.at, 60);
  w.touch('pointermove', 100, 450, 8);
  assert.equal(w.at, 40);
  w.touch('pointerup', 100, 450, 200);
  assert.deepEqual([w.acted, w.told], [[], ['finger true', 'start y 100 470', 'end']]);
});

test('a quick flick glides on, slower and slower, and ends', () => {
  const w = setup({ slides: { axis: 'y', most: 5000 } });
  w.touch('pointerdown', 100, 500);
  for (let y = 485; y >= 440; y -= 15) w.touch('pointermove', 100, y, 8);
  const during = w.at;
  w.touch('pointerup', 100, 440, 4);
  w.settle();
  assert.ok(w.at > during + 200, `${during} ${w.at}`);
  assert.equal(w.told.at(-1), 'end');
});

test('a touch that stops a glide opens nothing; the next one is a tap', () => {
  const w = setup({ slides: { axis: 'y', most: 5000 } });
  w.touch('pointerdown', 100, 500);
  for (let y = 485; y >= 440; y -= 15) w.touch('pointermove', 100, y, 8);
  w.touch('pointerup', 100, 440, 4);
  const before = w.at;
  w.touch('pointerdown', 100, 500);
  assert.equal(w.touch('pointerup', 100, 500).stopped, true);
  w.settle();
  assert.equal(w.at, before);
  w.touch('pointerdown', 100, 500);
  assert.equal(w.touch('pointerup', 100, 500).stopped, undefined);
});

test('a tap while the last of a glide is too slow to see opens what it is on', () => {
  const w = setup({ slides: { axis: 'y', most: 5000 } });
  w.touch('pointerdown', 100, 500);
  for (let y = 485; y >= 440; y -= 15) w.touch('pointermove', 100, y, 8);
  w.touch('pointerup', 100, 440, 4);
  w.frames(95);
  assert.notEqual(w.told.at(-1), 'end', 'it still glides');
  w.touch('pointerdown', 100, 500);
  assert.equal(w.touch('pointerup', 100, 500).stopped, undefined);
});

test('with less movement asked for nothing glides', () => {
  const w = setup({ slides: { axis: 'y', most: 5000 }, still: true });
  w.touch('pointerdown', 100, 500);
  for (let y = 485; y >= 440; y -= 15) w.touch('pointermove', 100, y, 8);
  const during = w.at;
  w.touch('pointerup', 100, 440, 4);
  w.settle();
  assert.equal(w.at, during);
});

test('where nothing slides, a short quick swipe is one step', () => {
  const w = setup({ slides: { axis: 'x', most: 300 } });
  w.touch('pointerdown', 100, 500);
  w.touch('pointermove', 100, 488, 8);
  w.touch('pointermove', 100, 475, 8);
  w.touch('pointerup', 100, 475, 60);
  w.settle();
  assert.deepEqual(w.acted, ['down']);
});

test('a mouse, a second finger and touches outside the picture are left alone', () => {
  const w = setup();
  w.touch('pointerdown', 100, 500, 1, { pointerType: 'mouse' });
  w.touch('pointermove', 100, 300, 1, { pointerType: 'mouse' });
  w.touch('pointerdown', 100, 500, 1, { target: {} });
  w.touch('pointermove', 100, 300, 1, { target: {} });
  w.touch('pointerdown', 100, 500);
  w.touch('pointermove', 100, 300, 1, { pointerId: 8 });
  assert.deepEqual([w.acted, w.canvasGot], [[], []]);
});
