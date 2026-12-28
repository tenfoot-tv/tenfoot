import assert from 'node:assert/strict';
import { test } from 'node:test';
import { create, fontsFor } from '../page/daemon/letters.js';

const files = (text) => fontsFor(text).map(({ file }) => file.split('.')[0]);

test('each writing system asks for its own font, and Latin, Greek and Cyrillic for none', () => {
  assert.deepEqual(files('YouTube, Çınar, Ελλάδα, Кино, “quotes” … €'), []);
  assert.deepEqual(files('© Tenfoot ™'), []);
  assert.deepEqual(files('电影 アニメ'), ['chinese-japanese']);
  assert.deepEqual(files('한국 TV'), ['korean']);
  assert.deepEqual(files('سينما'), ['arabic']);
  assert.deepEqual(files('סרטים'), ['hebrew']);
  assert.deepEqual(files('ภาพยนตร์'), ['thai']);
  assert.deepEqual(files('फ़िल्में'), ['hindi']);
  assert.deepEqual(files('🎵 Music'), ['emoji']);
  assert.deepEqual(files('★ Films 🇨🇦'), ['emoji']);
});

const settle = async () => { for (let i = 0; i < 12; i += 1) await new Promise((resolve) => setImmediate(resolve)); };

function setup({ online = true } = {}) {
  const world = { online, fetched: [], given: [], timers: [], told: null, keys: null, native: null };
  const kept = new Map();
  const window = {
    Response,
    caches: { open: async () => ({ match: async (at) => kept.get(at)?.clone(), put: async (at, answer) => kept.set(at, answer) }) },
    setTimeout: (fn) => world.timers.push(fn),
    addEventListener: (_, fn) => { world.keys = fn; },
    removeEventListener() {},
  };
  const fetch = async (at) => {
    world.fetched.push(at.split('/').at(-1));
    if (!world.online) throw new TypeError('no network');
    return new Response(new Uint8Array([1, 2, 3]));
  };
  const ctx = { env: { window, fetch }, on: (event, fn) => { if (event === 'words') world.told = fn; }, get native() { return world.native; } };
  world.native = { add_letters: (bytes, scripts) => world.given.push(`${bytes.length} ${scripts}`) };
  world.open = () => create(ctx).start();
  world.open();
  return world;
}

test('a name fetches its font once, and the next visit has it already', async () => {
  const w = setup();
  w.told('{"title":"电影"}');
  w.told('{"title":"电视"}');
  await settle();
  assert.deepEqual([w.fetched, w.given], [['chinese-japanese.otf'], ['3 Hani Hira Kana Bopo']]);
  w.open();
  w.told('{"title":"电影"}');
  await settle();
  assert.deepEqual([w.fetched.length, w.given.length], [1, 2]);
});

test('typing an emoji fetches it too; other keys do nothing', async () => {
  const w = setup();
  w.keys({ key: 'Enter' });
  w.keys({ key: 'a' });
  w.keys({ key: '🎬' });
  await settle();
  assert.deepEqual(w.given, ['3 Zsye']);
});

test('without a network it tries again later, and it waits for the interface to start', async () => {
  const w = setup({ online: false });
  w.told('עברית');
  await settle();
  assert.deepEqual(w.given, []);
  w.online = true;
  const { native } = w;
  w.native = null;
  w.timers.shift()();
  await settle();
  assert.deepEqual(w.given, []);
  w.native = native;
  w.timers.shift()();
  assert.deepEqual(w.given, ['3 Hebr']);
});
