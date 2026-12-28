// Keeps the app's own files on the device, so it starts without a network.
// A new version is fetched in the background and takes over at once: a tab on a phone is never closed, so one that
// waited for that never came. The page loads again when nobody is busy in it (renew.js).

// The build writes the files here, as { url, hash }: url from this folder ("index.html"), hash of the content.
const PRECACHE = [/* PRECACHE */];

const PREFIX = 'tenfoot-app-';
const LIST = 'precache-list.json';
const scope = self.registration.scope;
const cacheName = PREFIX + fingerprint(JSON.stringify(PRECACHE));
const files = new Set(PRECACHE.map(({ url }) => address(url)));

/** The full address of a file. The start page is kept under the folder's own address. */
function address(url) {
  const full = new URL(url, scope);
  const path = full.origin + full.pathname;
  return path === `${scope}index.html` ? scope : path;
}

function fingerprint(text) {
  let hash = 0xcbf29ce484222325n;
  for (let i = 0; i < text.length; i += 1) {
    hash = BigInt.asUintN(64, (hash ^ BigInt(text.charCodeAt(i))) * 0x100000001b3n);
  }
  return hash.toString(16);
}

self.addEventListener('install', (event) => event.waitUntil(store().then(() => self.skipWaiting())));
self.addEventListener('activate', (event) => event.waitUntil(takeOver()));
self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET' || !files.has(address(request.url))) return;
  event.respondWith(answer(request));
});

async function store() {
  const known = await storedFiles();
  const cache = await caches.open(cacheName);
  await Promise.all(PRECACHE.map(async ({ url, hash }) => {
    const at = address(url);
    const old = known.get(`${at} ${hash}`);
    const response = (old && await old.match(at)) || await download(at);
    await cache.put(at, response);
  }));
  // Written last: a cache without its list is an unfinished download.
  await cache.put(scope + LIST, new Response(JSON.stringify(PRECACHE)));
}

/** Files that finished versions already hold, so an update fetches only what changed. */
async function storedFiles() {
  const known = new Map();
  for (const name of await caches.keys()) {
    if (!name.startsWith(PREFIX)) continue;
    const cache = await caches.open(name);
    const list = await cache.match(scope + LIST);
    if (!list) continue;
    for (const { url, hash } of await list.json()) known.set(`${address(url)} ${hash}`, cache);
  }
  return known;
}

async function download(at) {
  const response = await fetch(at, { cache: 'no-cache' });
  if (response.status !== 200) throw new Error(`${at}: ${response.status}`);
  // Browsers refuse a redirected answer for a page, so keep only its content.
  return response.redirected ? new Response(response.body, { headers: response.headers }) : response;
}

async function takeOver() {
  for (const name of await caches.keys()) {
    if (name.startsWith(PREFIX) && name !== cacheName) await caches.delete(name);
  }
  await self.clients.claim();
}

async function answer(request) {
  const cache = await caches.open(cacheName);
  const stored = await cache.match(address(request.url));
  if (!stored) return fetch(request);
  const range = request.headers.get('range');
  return range ? part(stored, range) : stored;
}

/** Audio and video ask for pieces of a file; the cache only holds whole ones. */
async function part(response, range) {
  const [, first, last] = /^bytes=(\d*)-(\d*)$/.exec(range.trim()) ?? [];
  if (!first && !last) return response;
  if (first && last && Number(last) < Number(first)) return response;
  const blob = await response.blob();
  const from = first ? Number(first) : Math.max(0, blob.size - Number(last));
  const to = first && last ? Math.min(Number(last) + 1, blob.size) : blob.size;
  if (from >= to) {
    return new Response(null, { status: 416, headers: { 'content-range': `bytes */${blob.size}` } });
  }
  const headers = new Headers(response.headers);
  headers.delete('content-encoding');
  headers.set('accept-ranges', 'bytes');
  headers.set('content-range', `bytes ${from}-${to - 1}/${blob.size}`);
  headers.set('content-length', String(to - from));
  return new Response(blob.slice(from, to), { status: 206, headers });
}
