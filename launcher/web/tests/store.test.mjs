import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createStore } from '../page/daemon/store.js';

function fakeStorage(limit = Infinity) {
  const map = new Map();
  return {
    get length() { return map.size; },
    key: (i) => [...map.keys()][i] ?? null,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => { if (v.length > limit) throw new Error('full'); map.set(k, v); },
    removeItem: (k) => map.delete(k),
  };
}
const over = (localStorage) => createStore({ window: { localStorage } });

test('values and files survive a restart', () => {
  const storage = fakeStorage();
  const first = over(storage);
  first.set('seen', { a: 1 });
  first.files.write('apps/tv.json', '{}');
  const second = over(storage);
  assert.deepEqual(second.get('seen'), { a: 1 });
  assert.equal(second.files.read('/config/apps/tv.json'), '{}');
  second.remove('seen');
  assert.equal(second.get('seen'), null);
});

test('list gives sorted names under a prefix and none of the plain values', () => {
  const store = over(fakeStorage());
  store.set('apps/x', 1);
  store.files.write('apps/b.json', 'b');
  store.files.write('/config/apps/a.json', 'a');
  store.files.write('rows.json', '{}');
  assert.deepEqual(store.files.list('apps/'), ['apps/a.json', 'apps/b.json']);
  assert.deepEqual(store.files.list('/config/apps/'), ['apps/a.json', 'apps/b.json']);
  store.files.remove('apps/a.json');
  assert.deepEqual(store.files.list('apps/'), ['apps/b.json']);
  assert.equal(store.files.read('apps/a.json'), null);
});

test('blocked storage falls back to memory', () => {
  const store = createStore({ window: { get localStorage() { throw new Error('blocked'); } } });
  store.set('a', 1);
  store.files.write('rows.json', 'x');
  assert.equal(store.get('a'), 1);
  assert.deepEqual(store.files.list(''), ['rows.json']);
});

test('a full storage keeps the new value for this visit, not the old one', () => {
  const store = over(fakeStorage(5));
  store.files.write('a.json', 'old');
  assert.equal(store.files.write('a.json', 'much longer'), false);
  assert.equal(store.files.read('a.json'), 'much longer');
  assert.equal(store.files.write('a.json', 'new'), true);
  assert.equal(store.files.read('a.json'), 'new');
});

test('a damaged value reads as null', () => {
  const storage = fakeStorage();
  storage.setItem('tenfoot:value:a', '{oops');
  assert.equal(over(storage).get('a'), null);
});
