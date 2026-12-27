import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { create, mediaKind } from '../page/daemon/media.js';

class El extends EventTarget {
  constructor(tag) { super(); this.tag = tag; this.children = []; this.attrs = {}; this.style = {}; this.dataset = {}; this.paused = true; this.currentTime = 0; this.duration = 100; }
  append(...c) { for (const x of c) { x.parent = this; this.children.push(x); } }
  remove() { this.parent.children = this.parent.children.filter((c) => c !== this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  removeAttribute(k) { delete this.attrs[k]; delete this[k]; }
  focus() { this.doc.activeElement = this; }
  contains(e) { return e === this || this.children.some((c) => c.contains(e)); }
  load() {}
  click() { this.dispatchEvent(new Event('click')); }
  play() { this.paused = false; this.dispatchEvent(new Event('play')); return Promise.resolve(); }
  pause() { if (!this.paused) { this.paused = true; this.dispatchEvent(new Event('pause')); } }
}
const file = (name) => ({ name, size: 5 });
const dir = (name, kids) => ({
  kind: 'directory', name,
  async *values() { yield* kids; },
  async getDirectoryHandle(n) { return kids.find((k) => k.name === n && k.kind === 'directory'); },
  async getFileHandle(n) { const k = kids.find((x) => x.name === n); if (!k) throw new Error('gone'); return k; },
});
const handle = (name) => ({ kind: 'file', name, getFile: async () => file(name) });
const settle = () => new Promise((r) => setTimeout(r, 15));

async function setup() {
  const sent = [], limits = [], events = {}, data = {}, urls = new Set(), made = [];
  const window = new EventTarget();
  const document = { activeElement: null };
  document.createElement = (t) => { const e = new El(t); e.doc = document; made.push(e); return e; };
  document.body = document.createElement('body');
  let n = 0;
  Object.assign(window, {
    innerWidth: 1280, setTimeout: () => 0, clearTimeout() {},
    showDirectoryPicker: async () => dir('Stuff', [handle('song10.mp3'), handle('song2.mp3'), handle('film.mp4'), handle('a.jpg'), handle('b.jpg'), handle('notes.txt'), dir('Inner', [])]),
    URL: { createObjectURL: () => { const u = `blob:${++n}`; urls.add(u); return u; }, revokeObjectURL: (u) => urls.delete(u) },
  });
  const ctx = {
    send: (m) => sent.push(m), limit: (k) => limits.push(k),
    store: { get: (k) => data[k], set: (k, v) => { data[k] = v; }, remove: (k) => { delete data[k]; },
      files: { read: (p) => data[p] ?? null, write: (p, t) => { data[p] = t; } } },
    on: (e, f) => (events[e] ??= []).push(f), emit: (e, v) => (events[e] ?? []).forEach((f) => f(v)),
    env: { window, document, navigator: {}, now: () => 1000 },
  };
  const media = create(ctx);
  media.handle({ type: 'icons', request: { action: 'browse', want: 'media', path: '/This device/Folder' } });
  await settle();
  const key = (k) => { const e = new Event('keydown', { cancelable: true }); e.key = k; window.dispatchEvent(e); return e; };
  const open = async (path) => { media.handle({ type: 'files', action: 'open', path }); await settle(); };
  const last = (type) => sent.filter((m) => m.type === type).at(-1);
  return { ctx, media, sent, limits, data, urls, made, key, open, last, document };
}

test('kinds follow the file types of the desktop app', () => {
  assert.deepEqual(['a.MKV', 'a.flac', 'a.webp', 'a.txt'].map(mediaKind), ['video', 'music', 'picture', null]);
});

test('a chosen folder lists folders first, numbers in order, and only media', async () => {
  const s = await setup();
  const { reply } = s.last('icons');
  assert.equal(reply.kind, 'folder');
  assert.deepEqual(reply.entries.map((e) => e.name), ['Inner', 'a.jpg', 'b.jpg', 'film.mp4', 'song2.mp3', 'song10.mp3']);
  // The interface drops an answer for any other path than the one it asked for.
  assert.equal(reply.path, '/This device/Folder');
  assert.equal(reply.parent, '/This device');
  assert.equal(reply.entries[1].path, '/files/Stuff/a.jpg');
  assert.equal(reply.entries[4].kind, 'music');
});

test('the places offer the chosen folder and both pickers', async () => {
  const s = await setup();
  s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media' } });
  await settle();
  const { reply } = s.last('icons');
  assert.equal(reply.parent, null);
  assert.deepEqual(reply.entries.map((e) => e.path), ['/files/Stuff', '/This device']);
});

test('a song plays, says so, goes to the next, and lets go of its address', async () => {
  const s = await setup();
  await s.open('/files/Stuff/song2.mp3');
  assert.deepEqual(s.last('files').reply, { kind: 'playing', path: '/files/Stuff/song2.mp3' });
  const now = s.last('nowPlaying').session;
  assert.deepEqual([now.title, now.playing, now.canNext, now.canPrevious, now.durationMs], ['song2', true, true, false, 100000]);
  s.media.handle({ type: 'media', action: 'next' });
  await settle();
  assert.equal(s.last('files').reply.path, '/files/Stuff/song10.mp3');
  assert.equal(s.urls.size, 1);
  s.media.handle({ type: 'files', action: 'stop' });
  assert.equal(s.urls.size, 0);
  assert.equal(s.last('nowPlaying').session, null);
});

test('media pauses, seeks and plays', async () => {
  const s = await setup();
  await s.open('/files/Stuff/song2.mp3');
  s.media.handle({ type: 'media', action: 'playPause' });
  assert.equal(s.last('nowPlaying').session.playing, false);
  s.media.handle({ type: 'media', action: 'seek', ms: 5000 });
  assert.equal(s.made.find((e) => e.tag === 'audio').currentTime, 5);
});

test('a film skips, pauses, and its place is remembered when Back closes it', async () => {
  const s = await setup();
  await s.open('/files/Stuff/film.mp4');
  assert.deepEqual(s.last('state').state, { name: 'app', appIds: ['@video'] });
  const video = s.made.find((e) => e.tag === 'video');
  s.key('ArrowRight'); s.key('ArrowRight'); s.key('ArrowRight'); s.key('ArrowLeft');
  assert.equal(video.currentTime, 20);
  s.key('Enter');
  assert.equal(video.paused, true);
  assert.ok(s.key('Escape').defaultPrevented);
  assert.deepEqual(s.last('state').state, { name: 'home' });
  assert.equal(s.document.body.children.length, 0);
  assert.equal(s.urls.size, 0);
  assert.equal(s.key('ArrowLeft').defaultPrevented, false);
  s.media.handle({ type: 'filmPosition', path: '/files/Stuff/film.mp4' });
  assert.deepEqual(s.last('filmPosition'), { type: 'filmPosition', path: '/files/Stuff/film.mp4', seconds: 20 });
  s.media.handle({ type: 'resumeFilm', path: '/files/Stuff/film.mp4', seconds: 20 });
  await settle();
  const again = s.made.filter((e) => e.tag === 'video').at(-1);
  again.dispatchEvent(new Event('loadedmetadata'));
  assert.equal(again.currentTime, 20);
});

test('a film the browser cannot play is said in one sentence and closes', async () => {
  const s = await setup();
  await s.open('/files/Stuff/film.mp4');
  s.made.find((e) => e.tag === 'video').dispatchEvent(new Event('error'));
  assert.deepEqual(s.limits, ['notPlayable']);
  assert.deepEqual(s.last('state').state, { name: 'home' });
});

test('a picture fills the screen, Right shows the next, Back tells the interface', async () => {
  const s = await setup();
  s.media.handle({ type: 'files', action: 'picture', path: '/files/Stuff/a.jpg', width: 1280, height: 720 });
  await settle();
  const img = s.made.find((e) => e.tag === 'img');
  assert.equal(img.alt, 'a.jpg');
  s.key('ArrowRight');
  await settle();
  assert.equal(img.alt, 'b.jpg');
  assert.equal(s.urls.size, 1);
  s.key('Escape');
  assert.equal(s.urls.size, 0);
  assert.deepEqual(s.last('input'), { type: 'input', action: 'back' });
});

test('a file that is gone answers with a sentence', async () => {
  const s = await setup();
  await s.open('/files/Stuff/lost.mp3');
  assert.equal(s.last('files').reply.kind, 'failed');
  assert.equal(s.last('files').reply.path, '/files/Stuff/lost.mp3');
});

test('radio takes over: the song stops, and the radio shows as playing', async () => {
  const s = await setup();
  await s.open('/files/Stuff/song2.mp3');
  s.ctx.emit('sound', { owner: 'radio' });
  s.ctx.emit('playing', { title: 'Station', playing: true, canSeek: false });
  assert.equal(s.urls.size, 0);
  assert.equal(s.last('nowPlaying').session.title, 'Station');
});

test('the music folder is kept in config.json beside the other settings', async () => {
  const s = await setup();
  s.data['/config/config.json'] = '{"lite":true}';
  s.media.handle({ type: 'files', action: 'musicFolder', path: '/files/Stuff' });
  assert.deepEqual(JSON.parse(s.data['/config/config.json']), { lite: true, musicFolder: '/files/Stuff' });
  assert.deepEqual(s.last('files').reply, { kind: 'settings', musicFolder: '/files/Stuff' });
});

test('resting on the place opens no picker, and closing a picker offers both again', async () => {
  const s = await setup();
  s.ctx.env.window.showDirectoryPicker = async () => { throw new Error('closed'); };
  const browse = async (path) => {
    s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media', path } });
    await settle();
    return s.last('icons').reply;
  };
  assert.deepEqual((await browse('/This device')).entries.map((e) => e.path), ['/This device/Folder', '/This device/Files']);
  const after = await browse('/This device/Folder');
  assert.equal(after.path, '/This device/Folder');
  assert.deepEqual(after.entries.map((e) => e.path), ['/This device/Folder', '/This device/Files']);
});

test('the list of places and a folder asked for at once are both answered', async () => {
  const s = await setup();
  const before = s.sent.length;
  s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media' } });
  s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media', path: '/files/Stuff' } });
  await settle();
  assert.deepEqual(s.sent.slice(before).map((m) => m.reply.path).sort(), ['/files/Stuff', null]);
});

test('focus moving to a button shows the hidden controls', async () => {
  const s = await setup();
  s.ctx.env.window.setTimeout = (f) => { s.hide = f; return 1; };
  await s.open('/files/Stuff/film.mp4');
  const root = s.document.body.children[0];
  s.hide();
  assert.equal(root.dataset.quiet, 'true');
  root.dispatchEvent(new Event('focusin'));
  assert.equal(root.dataset.quiet, 'false');
});

test('a still tap shows the hidden controls and presses none of them', async () => {
  const s = await setup();
  s.ctx.env.window.setTimeout = (f) => { s.hide = f; return 1; };
  await s.open('/files/Stuff/film.mp4');
  const root = s.document.body.children[0];
  const tap = () => {
    root.dispatchEvent(new Event('pointerdown'));
    const click = new Event('click', { cancelable: true });
    root.dispatchEvent(click);
    return click.defaultPrevented;
  };
  s.hide();
  assert.equal(tap(), true);
  assert.equal(root.dataset.quiet, 'false');
  assert.equal(tap(), false);
  const css = readFileSync(new URL('../page/viewer.css', import.meta.url), 'utf8');
  assert.match(css, /data-quiet='true'\] \.viewer-bar \{[^}]*pointer-events: none/);
});

test('a config.json that does not parse is left as it is', async () => {
  const s = await setup();
  s.data['/config/config.json'] = '{"lite":tr';
  s.media.handle({ type: 'files', action: 'musicFolder', path: '/files/Stuff' });
  assert.equal(s.data['/config/config.json'], '{"lite":tr');
  assert.equal(s.last('files').reply.musicFolder, '/files/Stuff');
});

test('on a sharp screen a preview is not taken for the whole screen', async () => {
  const s = await setup();
  s.ctx.env.window.devicePixelRatio = 2;
  const picture = async (width, height) => {
    s.media.handle({ type: 'files', action: 'picture', path: '/files/Stuff/a.jpg', width, height });
    await settle();
    return s.document.body.children.length;
  };
  assert.equal(await picture(1280, 800), 0);
  assert.equal(await picture(2560, 1440), 1);
});

test('a picker refused to a controller says what to press; a closed one says nothing', async () => {
  const s = await setup();
  const refuse = async (name, lastInput) => {
    s.limits.length = 0;
    s.ctx.lastInput = lastInput;
    s.ctx.env.window.showDirectoryPicker = async () => { throw Object.assign(new Error(name), { name }); };
    s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media', path: '/This device/Folder' } });
    await settle();
    return [...s.limits];
  };
  assert.deepEqual(await refuse('SecurityError', 'pad'), ['controllerPress']);
  assert.deepEqual(await refuse('AbortError', 'pad'), []);
  assert.deepEqual(await refuse('SecurityError', 'key'), []);
  // A file input says nothing when it is refused, so the press is checked first.
  s.ctx.lastInput = 'pad';
  s.ctx.env.navigator.userActivation = { isActive: false };
  s.media.handle({ type: 'icons', request: { action: 'browse', want: 'media', path: '/This device/Files' } });
  await settle();
  assert.deepEqual(s.limits, ['controllerPress']);
  assert.equal(s.last('icons').reply.path, '/This device/Files');
});

test('another part gets the chosen file behind a path, or null when it is gone', async () => {
  const s = await setup();
  const ask = async (path) => {
    let given;
    s.ctx.emit('chosenFile', { path, answer: (found) => { given = found; } });
    return given;
  };
  assert.equal((await ask('/files/Stuff/a.jpg')).name, 'a.jpg');
  assert.equal(await ask('/files/Stuff/lost.jpg'), null);
  assert.equal(await ask('/files/Nowhere/a.jpg'), null);
});
