import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = readFileSync(new URL('../page/sw.js', import.meta.url), 'utf8');
const SCOPE = 'https://tv.test/app/';
const V1 = [
  { url: 'index.html', hash: 'a1' },
  { url: 'app.js', hash: 'b1' },
  { url: 'assets/sound.mp3', hash: 'c1' },
];
const V2 = [{ url: 'index.html', hash: 'a2' }, { url: 'app.js', hash: 'b1' }, V1[2]];

/** Cache storage shared by several versions of the worker. */
function fakeCaches() {
  const all = new Map();
  const key = (r) => (typeof r === 'string' ? r : r.url);
  return {
    all,
    async open(name) {
      if (!all.has(name)) all.set(name, new Map());
      const entries = all.get(name);
      return {
        async match(r) { return entries.get(key(r))?.clone(); },
        async put(r, response) { entries.set(key(r), response); },
      };
    },
    async keys() { return [...all.keys()]; },
    async delete(name) { return all.delete(name); },
  };
}

function worker(list, caches, network) {
  const listeners = {};
  const fetched = [];
  const self = {
    registration: { scope: SCOPE },
    skipped: false,
    skipWaiting() { this.skipped = true; },
    clients: { claim: async () => {} },
    addEventListener: (type, fn) => { listeners[type] = fn; },
  };
  const fetch = async (r) => {
    const url = typeof r === 'string' ? r : r.url;
    fetched.push(url);
    return network(url, r);
  };
  const filled = source.replace('/* PRECACHE */', JSON.stringify(list).slice(1, -1));
  new Function('self', 'caches', 'fetch', filled)(self, caches, fetch);
  const run = async (type) => {
    let work;
    listeners[type]({ waitUntil: (p) => { work = p; } });
    await work;
  };
  const get = (url, { mode = 'cors', method = 'GET', headers = {} } = {}) => {
    let answer;
    const request = { url: new URL(url, SCOPE).href, mode, method, headers: new Headers(headers) };
    listeners.fetch({ request, respondWith: (p) => { answer = p; } });
    return answer;
  };
  return { self, fetched, run, get };
}

const online = async (url) => new Response(`body of ${url}`, { headers: { 'content-type': 'text/plain' } });
const offline = async () => { throw new TypeError('offline'); };

async function started(caches = fakeCaches()) {
  const w = worker(V1, caches, online);
  await w.run('install');
  await w.run('activate');
  return { caches, w };
}

test('starts offline after one visit, with or without a query', async () => {
  const { caches } = await started();
  const w = worker(V1, caches, offline);
  for (const url of ['./', 'index.html', './?source=pwa']) {
    assert.equal(await (await w.get(url, { mode: 'navigate' })).text(), `body of ${SCOPE}`);
  }
  assert.equal(await (await w.get('app.js')).text(), `body of ${SCOPE}app.js`);
});

test('one file that cannot be fetched stops the install', async () => {
  const w = worker(V1, fakeCaches(), async (url) => (url.endsWith('app.js') ? new Response('', { status: 404 }) : online(url)));
  await assert.rejects(w.run('install'));
  assert.equal(w.self.skipped, false);
});

test('a new version takes over once it is complete, and the running one keeps its own files till then', async () => {
  const { caches, w: old } = await started();
  const next = worker(V2, caches, async () => new Response('new'));
  await next.run('install');
  assert.equal(next.self.skipped, true);
  assert.equal(await (await old.get('./', { mode: 'navigate' })).text(), `body of ${SCOPE}`);
  assert.equal(await (await next.get('./', { mode: 'navigate' })).text(), 'new');
});

test('a new version fetches only the files that changed', async () => {
  const { caches } = await started();
  const next = worker(V2, caches, online);
  await next.run('install');
  assert.deepEqual(next.fetched, [SCOPE]);
});

test('starting a new version deletes only old caches of this app', async () => {
  const { caches } = await started();
  await caches.open('website');
  const next = worker(V2, caches, online);
  await next.run('install');
  await next.run('activate');
  const names = await caches.keys();
  assert.equal(names.length, 2);
  assert.ok(names.includes('website'));
});

test('leaves the website, other origins, sends and unlisted files to the browser', async () => {
  const { w } = await started();
  assert.equal(w.get('https://tv.test/'), undefined);
  assert.equal(w.get('https://tv.test/app.js'), undefined);
  assert.equal(w.get('https://radio.test/app/app.js'), undefined);
  assert.equal(w.get('app.js', { method: 'POST' }), undefined);
  assert.equal(w.get('other.txt'), undefined);
  assert.equal(w.get('other.html', { mode: 'navigate' }), undefined);
});

test('goes to the network when the browser dropped a stored file', async () => {
  const w = worker(V1, fakeCaches(), online);
  assert.equal(await (await w.get('app.js')).text(), `body of ${SCOPE}app.js`);
});

test('answers part requests', async () => {
  const { w } = await started();
  const full = `body of ${SCOPE}assets/sound.mp3`;
  const ask = (range, more) => w.get('assets/sound.mp3', { headers: { range, ...more } });
  for (const [range, from, to] of [['bytes=0-3', 0, 4], ['bytes=5-', 5, full.length], ['bytes=-4', full.length - 4, full.length], ['bytes=5-9999', 5, full.length]]) {
    const r = await ask(range);
    assert.equal(r.status, 206, range);
    assert.equal(r.headers.get('content-range'), `bytes ${from}-${to - 1}/${full.length}`);
    assert.equal(r.headers.get('content-length'), String(to - from));
    assert.equal(r.headers.get('content-type'), 'text/plain');
    assert.equal(await r.text(), full.slice(from, to));
  }
  const beyond = await ask('bytes=9999-');
  assert.equal(beyond.status, 416);
  assert.equal(beyond.headers.get('content-range'), `bytes */${full.length}`);
  for (const range of ['bytes=0-1,3-4', 'bytes=4-2', 'bytes=-', 'lines=1-2']) {
    assert.equal((await ask(range)).status, 200, range);
  }
});

test('does nothing before the build has filled the list', async () => {
  const w = worker([], fakeCaches(), online);
  await w.run('install');
  assert.equal(w.get('./', { mode: 'navigate' }), undefined);
});
