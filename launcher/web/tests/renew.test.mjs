import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renewer } from '../page/renew.js';

function page({ controller = 'old' } = {}) {
  const heard = {};
  const hear = (type, fn) => { (heard[type] ??= []).push(fn); };
  const w = { loads: 0, asked: 0, time: 0, tell: (type, value) => { for (const fn of heard[type] ?? []) fn(value); } };
  const document = { visibilityState: 'visible', addEventListener: hear };
  const serviceWorker = { controller, addEventListener: hear };
  const window = { document, navigator: { serviceWorker }, location: { reload: () => { w.loads += 1; } }, addEventListener: hear };
  w.arrives = () => { serviceWorker.controller = 'new'; w.tell('controllerchange'); };
  w.look = (state) => { document.visibilityState = state; w.tell('visibilitychange'); };
  const worker = Promise.resolve({ update: async () => { w.asked += 1; } });
  renewer({ window, events: hear, worker, now: () => w.time });
  return w;
}

test('a new version shows at once when nobody has pressed anything yet', () => {
  const w = page();
  w.arrives();
  assert.equal(w.loads, 1);
});

test('the first visit has the newest version already', () => {
  const w = page({ controller: null });
  w.arrives();
  assert.equal(w.loads, 0);
});

test('someone who is busy gets it when they look away, once', () => {
  const w = page();
  w.tell('pointerdown');
  w.arrives();
  assert.equal(w.loads, 0);
  w.look('hidden');
  w.look('visible');
  w.look('hidden');
  assert.equal(w.loads, 1);
});

test('music and a half-finished screen are never cut off', () => {
  for (const [event, value] of [['sound', {}], ['atHome', false]]) {
    const w = page();
    w.tell('keydown');
    w.tell(event, value);
    w.arrives();
    w.look('hidden');
    assert.equal(w.loads, 0, event);
  }
});

test('a tab left open asks for a new version when it is looked at again, at most once an hour', async () => {
  const w = page();
  w.look('hidden');
  w.look('visible');
  w.time = 4_000_000;
  w.look('visible');
  w.look('visible');
  await new Promise(setImmediate);
  assert.equal(w.asked, 1);
});
