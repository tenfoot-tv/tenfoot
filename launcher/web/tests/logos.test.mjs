import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { APPS } from '../page/daemon/defaults.js';
import { SYMBOLS, drawLogo, logoFor, readLogos, symbolFor } from '../page/daemon/logos.js';
import { create } from '../page/daemon/settings.js';

const packed = readFileSync(new URL('../../../resources/logos/simple-icons.tsv.gz', import.meta.url));
const logos = await readLogos(packed);
const site = (name, url) => ({ name, launch: { kind: 'website', url } });

/** A document whose canvas remembers what was painted. */
function paper() {
  const painted = [];
  const paint = { fillRect: () => painted.push(paint.fillStyle), scale() {}, translate() {}, fill: (p) => painted.push(paint.fillStyle, p.d) };
  return {
    painted,
    defaultView: { Path2D: class { constructor(d) { this.d = d; } } },
    createElement: () => ({ getContext: () => paint, toDataURL: () => `data:image/png;base64,${btoa(String(painted.length))}` }),
  };
}
function setup(document = paper(), assets = {}, before = {}) {
  const map = new Map(Object.entries(before));
  const files = {
    read: (p) => map.get(p) ?? null, write: (p, t) => { map.set(p, t); return true; }, remove: (p) => map.delete(p),
    list: (start = '') => [...map.keys()].filter((k) => k.startsWith(start)).sort(),
  };
  const heard = {};
  const sent = [];
  const ctx = {
    store: { files }, send: (m) => sent.push(m), on: (e, fn) => (heard[e] = fn), emit() {}, limit() {}, native: {}, logos,
    asset: (path) => assets[path] ?? readFileSync(new URL(`../../../resources/${path}`, import.meta.url)),
    env: { window: {}, document, now: () => 1000 },
  };
  const part = create(ctx);
  part.start();
  return { files, heard, part, sent, app: (id) => JSON.parse(files.read(`apps/${id}.json`)) };
}

test('the pack is read, and a broken or missing one gives no logos', async () => {
  assert.equal(logos.get('netflix').title, 'Netflix');
  assert.ok(logos.size > 3000);
  assert.equal((await readLogos(undefined)).size, 0);
  assert.equal((await readLogos(packed, null)).size, 0);
});

test('a site gets its own logo, by name first and then by address', () => {
  assert.equal(logoFor(site('YouTube in the browser', 'https://www.youtube.com'), logos), 'youtube');
  assert.equal(logoFor(site('YouTube Music', 'https://music.youtube.com'), logos), 'youtubemusic');
  assert.equal(logoFor(site('Internet Archive films', 'https://archive.org/details/movies'), logos), 'internetarchive');
});

test('a site without a logo keeps its letters, never another brand', () => {
  for (const app of [
    site('Radio Garden', 'https://radio.garden'), site('My page', 'https://netflix.example.com'),
    site('Mine', 'not an address'), { name: 'Files', launch: { kind: 'builtIn', screen: 'files' } },
  ]) assert.equal(logoFor(app, logos), null, app.name);
});

test('the first start draws the logos it has, white on the dark plate', () => {
  const document = paper();
  const { app, files } = setup(document);
  assert.deepEqual(app('netflix').icon.resolved, { source: 'bundled', file: 'logo-netflix.png' });
  assert.match(files.read('icons/logo-netflix.png'), /^data:image\/png/);
  assert.deepEqual(document.painted.slice(0, 2), ['#171a2b', '#ffffff']);
  const file = (id) => app(id).icon.resolved.file;
  assert.deepEqual(['files', 'games', 'radio-garden', 'pluto-tv'].map(file), ['symbol-folder.svg', 'symbol-game.svg', 'symbol-radio.svg', 'symbol-tv.svg']);
  assert.match(files.read('icons/symbol-game.svg'), /^<svg/);
  assert.deepEqual(APPS.filter((a) => !file(a.id)).map((a) => a.id), ['disney-plus', 'prime-video', 'tunein']);
});

const REAL = {
  'site-icons/index.json': Buffer.from(JSON.stringify({
    netflix: { host: 'netflix.com', source: 'appleTouch', file: 'netflix.png', dominantColor: '#e50914' },
    'archive-films': { host: 'archive.org', source: 'appleTouch', file: 'archive-films.png', dominantColor: null },
  })),
  'site-icons/netflix.png': Buffer.from('red N'),
  'site-icons/archive-films.png': Buffer.from('temple'),
};
const RED = { source: 'appleTouch', file: 'site-netflix.png', dominantColor: '#e50914' };

test('a site shows its own icon and color, as on Windows', () => {
  const { app, files, heard } = setup(paper(), REAL);
  assert.deepEqual(app('netflix').icon.resolved, RED);
  assert.equal(files.read('icons/site-netflix.png'), `data:image/png;base64,${btoa('red N')}`);
  assert.equal(app('spotify').icon.resolved.file, 'logo-spotify.png');
  const added = (id, url) => files.write(`apps/${id}.json`, JSON.stringify({ ...APPS[0], id, name: 'Mine', launch: { ...APPS[0].launch, url } }));
  added('mine', 'https://netflix.com/browse');
  added('fake', 'https://netflix.com.example');
  heard.appSaved();
  assert.deepEqual(app('mine').icon.resolved, RED);
  assert.notEqual(app('fake').icon.resolved.file, RED.file);
});

test('a tile saved before the real icons gets its own, and a picture the person chose stays', () => {
  const old = (id, icon) => ({ [`apps/${id}.json`]: JSON.stringify({ ...APPS.find((a) => a.id === id), icon, ...(id === 'youtube' && { name: 'YouTube in the browser' }) }) });
  const custom = { from: 'bundled', name: 'film' };
  const { app } = setup(paper(), REAL, { ...old('youtube', {}), ...old('netflix', { custom, resolved: { source: 'bundled', file: 'logo-netflix.png' } }) });
  assert.deepEqual(app('netflix').icon, { custom, resolved: RED });
  assert.equal(app('youtube').name, 'YouTube');
});

test('the symbols and their words are the desktop app\'s', () => {
  const rust = readFileSync(new URL('../../../crates/core/src/icons/bundled.rs', import.meta.url), 'utf8');
  const theirs = [...rust.matchAll(/BundledIcon \{ name: "(\w+)", label: "[^"]*", keywords: &\[([^\]]*)\] \}/g)];
  assert.deepEqual(Object.entries(SYMBOLS), theirs.map(([, name, words]) => [name, words.split(', ').map((w) => JSON.parse(w))]));
  assert.equal(symbolFor(site('Tunes', 'https://x.example')), 'music');
});

test('an app added later gets its logo before the interface hears of it', () => {
  const { app, files, heard } = setup();
  files.write('apps/plex.json', JSON.stringify({ ...APPS[0], id: 'plex', name: 'Plex' }));
  heard.appSaved();
  assert.equal(app('plex').icon.resolved.file, 'logo-plex.png');
});

test('a logo chosen on the icon screen is kept and may take the look\'s color', async () => {
  const { app, part, sent, files } = setup();
  await part.handle({ type: 'icons', request: { action: 'set', appId: 'disney-plus', pick: { from: 'logo', name: 'max', ink: '#ffffff', plate: '#171a2b' } } });
  const { custom } = app('disney-plus').icon;
  assert.equal(custom.themable, true);
  assert.match(files.read(`icons/${custom.file}`), /^data:image\/png/);
  assert.ok(sent.some((m) => m.reply?.kind === 'done'));
});

test('a browser that cannot draw leaves the letters', () => {
  assert.equal(drawLogo({ createElement: () => ({}) }, logos.get('netflix')), null);
  assert.deepEqual(setup({}).app('netflix').icon.resolved, { source: 'monogram', file: '' });
});
