import { test } from 'node:test';
import assert from 'node:assert/strict';
import { create } from '../page/daemon/radio.js';

const settle = async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setImmediate(r)); };
const raw = (id, more = {}) => ({
  stationuuid: id, name: `Station ${id}`, url: `https://s.example/${id}`, url_resolved: `https://s.example/${id}.mp3`,
  favicon: '', country: 'France', tags: 'jazz', hls: 0, ...more,
});
const wire = (id, more = {}) => ({
  stationUuid: id, name: `Station ${id}`, urlResolved: `https://s.example/${id}.mp3`,
  favicon: '', country: 'France', tags: 'jazz', favourite: false, ...more,
});

function world({ stations = [raw('a'), raw('b')], files = {}, hls = false, online = true, answer } = {}) {
  const w = { sent: [], asked: [], events: [], audios: [], files: new Map(Object.entries(files)), listeners: {}, handlers: {}, timers: [] };
  class FakeAudio {
    constructor() { this.listeners = {}; this.src = ''; this.paused = true; w.audios.push(this); }
    addEventListener(name, fn) { this.listeners[name] = fn; }
    fire(name) { this.listeners[name]?.({}); }
    canPlayType(type) { return hls && type.includes('mpegurl') ? 'maybe' : ''; }
    play() { this.paused = false; return w.refuse ? Promise.reject(w.refuse) : Promise.resolve(); }
    pause() { this.paused = true; }
    removeAttribute(name) { if (name === 'src') this.src = ''; }
    load() {}
  }
  w.navigator = { onLine: online, mediaSession: { metadata: null, playbackState: 'none', setActionHandler: (n, fn) => { w.handlers[n] = fn; } } };
  const fetch = async (url) => {
    w.asked.push(url);
    const custom = answer?.(url);
    if (custom instanceof Error) throw custom;
    const body = custom ?? (url.endsWith('/json/servers') ? [{ name: 'de1.api.radio-browser.info' }, { name: 'evil.example' }, { name: 'de2.api.radio-browser.info' }]
      : url.includes('/json/url/') ? { ok: true }
        : url.includes('byuuid') ? stations.filter((s) => url.endsWith(s.stationuuid)) : stations);
    return { ok: true, status: 200, text: async () => (typeof body === 'string' ? body : JSON.stringify(body)) };
  };
  w.emit = (name, value) => { w.events.push([name, value]); for (const fn of w.listeners[name] ?? []) fn(value); };
  w.radio = create({
    send: (m) => w.sent.push(m),
    store: { files: { read: (p) => w.files.get(p) ?? null, write: (p, t) => { w.files.set(p, t); }, list: () => [] } },
    on: (name, fn) => { (w.listeners[name] ??= []).push(fn); },
    emit: w.emit,
    limit: () => {},
    env: {
      window: { Audio: FakeAudio, MediaMetadata: class { constructor(v) { Object.assign(this, v); } },
        setTimeout: (fn) => w.timers.push(fn), clearTimeout: (n) => { if (n) w.timers[n - 1] = null; } },
      navigator: w.navigator, fetch, now: () => 1_800_000_000_000,
    },
  });
  w.ask = async (action, more = {}) => { w.radio.handle({ type: 'radio', action, ...more }); await settle(); };
  w.replies = () => w.sent.filter((m) => m.type === 'radio').map((m) => m.reply);
  w.last = () => w.replies().at(-1);
  w.saved = () => JSON.parse(w.files.get('/config/radio.json'));
  w.playing = () => w.events.filter(([n]) => n === 'playing').map(([, v]) => v).at(-1);
  return w;
}

test('a search asks a directory server for working https stations', async () => {
  const w = world();
  await w.ask('search', { query: ' smooth jazz ', country: 'gb', tag: "rock'n" });
  const url = w.asked.find((u) => u.includes('/search?'));
  assert.match(url, /^https:\/\/de[12]\.api\.radio-browser\.info\/json\/stations\/search\?hidebroken=true&order=clickcount&reverse=true&limit=60&is_https=true&name=smooth%20jazz&countrycode=GB&tag=rock%27n$/);
  assert.deepEqual(w.last(), { kind: 'results', stations: [wire('a'), wire('b')] });
});

test('stations a page cannot play are left out', async () => {
  const stations = [raw('a'), raw('http', { url_resolved: 'http://s.example/x' }), raw('hls', { hls: 1 }), raw('list', { url_resolved: 'https://s.example/x.pls' }),
    raw('m3u8', { url_resolved: 'https://s.example/x.m3u8?a=1' }), raw('same', { url_resolved: 'https://s.example/a.mp3' }), raw('bad id!'), raw('noname', { name: ' \n ' })];
  const w = world({ stations });
  await w.ask('search');
  assert.deepEqual(w.last().stations.map((s) => s.stationUuid), ['a']);
  const safari = world({ stations, hls: true });
  await safari.ask('search');
  assert.deepEqual(safari.last().stations.map((s) => s.stationUuid), ['a', 'hls', 'm3u8']);
});

test('an empty url_resolved falls back to url and names become one line', async () => {
  const w = world({ stations: [raw('a', { url_resolved: '', name: ' My\n  station ', favicon: null })] });
  await w.ask('search');
  assert.deepEqual(w.last().stations, [wire('a', { urlResolved: 'https://s.example/a', name: 'My station' })]);
});

test('the next server is asked when one does not answer', async () => {
  let first;
  const w = world({ answer: (url) => { if (url.includes('/search?')) { first ??= new URL(url).host; if (new URL(url).host === first) return new Error('down'); } } });
  await w.ask('search');
  assert.equal(w.last().kind, 'results');
});

test('a directory that is down gives the sentence, and offline gives its own', async () => {
  const answer = (url) => (url.includes('/search?') ? '<html>sign in</html>' : undefined);
  const w = world({ answer });
  await w.ask('search', { query: 'x' });
  assert.deepEqual(w.last(), { kind: 'failed', message: 'The list of radio stations is not answering. Try again in a few minutes.' });
  const off = world({ answer, online: false });
  await off.ask('search', { query: 'x' });
  assert.equal(off.last().message, 'There is no internet connection. Connect to the internet, then try again.');
});

test('favorites come first in an empty search and show without the directory', async () => {
  const files = { '/config/radio.json': JSON.stringify({ schema: 1, favourites: [wire('b', { favourite: true })] }) };
  const w = world({ files });
  await w.ask('search');
  assert.deepEqual(w.last().stations.map((s) => [s.stationUuid, s.favourite]), [['b', true], ['a', false]]);
  const down = world({ files, answer: () => new Error('down') });
  await down.ask('search');
  assert.deepEqual(down.replies().map((r) => r.kind), ['results', 'failed']);
});

test('only the last search is answered', async () => {
  const w = world();
  w.radio.handle({ type: 'radio', action: 'search', query: 'one' });
  await w.ask('search', { query: 'two' });
  assert.equal(w.replies().length, 1);
});

test('a known station plays at once, inside the key press', async () => {
  const w = world();
  await w.ask('search');
  w.radio.handle({ type: 'radio', action: 'play', stationUuid: 'a' });
  assert.equal(w.audios.at(-1).src, 'https://s.example/a.mp3');
  assert.equal(w.audios.at(-1).paused, false);
  assert.equal('crossOrigin' in w.audios.at(-1), false);
  assert.deepEqual(w.last(), { kind: 'state', station: wire('a'), playing: true });
  assert.deepEqual(w.events.find(([n]) => n === 'sound'), ['sound', { owner: 'radio' }]);
  assert.equal(w.playing().title, 'Station a');
  assert.equal(w.playing().playing, true);
  assert.equal(w.navigator.mediaSession.metadata.title, 'Station a');
  await settle();
  assert.ok(w.asked.some((u) => u.endsWith('/json/url/a')));
});

test('an unknown station is looked up, and one that is gone says so', async () => {
  const w = world();
  await w.ask('play', { stationUuid: 'b' });
  assert.equal(w.last().station.stationUuid, 'b');
  await w.ask('play', { stationUuid: 'zz' });
  assert.deepEqual(w.last(), { kind: 'failed', message: 'This station is not in the list any more. Choose another one.' });
});

test('stop ends the sound and the card', async () => {
  const w = world();
  await w.ask('play', { stationUuid: 'a' });
  await w.ask('stop');
  assert.equal(w.audios.at(-1).paused, true);
  assert.equal(w.audios.at(-1).src, '');
  assert.deepEqual(w.last(), { kind: 'state', station: null, playing: false });
  assert.equal(w.playing(), null);
});

test('a stop overtakes a station still being looked up', async () => {
  const w = world();
  w.radio.handle({ type: 'radio', action: 'play', stationUuid: 'a' });
  await w.ask('stop');
  assert.equal(w.replies().some((r) => r.playing), false);
});

for (const [name, event, value] of [['another sound', 'sound', { owner: 'media' }], ['an app', 'launch', {}]]) {
  test(`${name} stops the radio`, async () => {
    const w = world();
    await w.ask('play', { stationUuid: 'a' });
    w.emit(event, value);
    assert.deepEqual(w.last(), { kind: 'state', station: null, playing: false });
    const count = w.sent.length;
    w.emit(event, value);
    assert.equal(w.sent.length, count);
  });
}

test('a stream that fails, or never starts, says which station', async () => {
  const message = 'Station a is not answering. Choose another station, or try again later.';
  const w = world();
  await w.ask('play', { stationUuid: 'a' });
  w.audios.at(-1).fire('error');
  assert.deepEqual(w.replies().slice(-2), [{ kind: 'state', station: null, playing: false }, { kind: 'failed', message }]);
  const slow = world();
  await slow.ask('play', { stationUuid: 'a' });
  slow.timers.at(-1)();
  assert.equal(slow.last().message, message);
  const started = world();
  await started.ask('play', { stationUuid: 'a' });
  started.audios.at(-1).fire('playing');
  assert.equal(started.timers.at(-1), null);
});

test('a browser that refuses to start sound gives the start sentence', async () => {
  const w = world();
  w.refuse = Object.assign(new Error('no'), { name: 'NotAllowedError' });
  await w.ask('play', { stationUuid: 'a' });
  assert.deepEqual(w.last(), { kind: 'failed', message: 'The radio could not start. Try again.' });
});

test('an http favorite cannot play on a secure page', async () => {
  const http = wire('h', { urlResolved: 'http://s.example/h', favourite: true });
  const w = world({ files: { '/config/radio.json': JSON.stringify({ schema: 1, favourites: [http] }) } });
  await w.ask('play', { stationUuid: 'h' });
  assert.equal(w.last().message, 'This station has no address Tenfoot can play. Choose another one.');
});

test('favorites are saved in the desktop file shape and taken away again', async () => {
  const w = world();
  await w.ask('search');
  await w.ask('favourite', { stationUuid: 'a', on: true });
  await w.ask('favourite', { stationUuid: 'a', on: true });
  assert.deepEqual(w.saved(), { schema: 1, favourites: [wire('a', { favourite: true })] });
  assert.deepEqual(w.last(), { kind: 'state', station: null, playing: false });
  await w.ask('favourite', { stationUuid: 'a', on: false });
  assert.deepEqual(w.saved().favourites, []);
});

test('a favorites file that does not read is never written over', async () => {
  const w = world({ files: { '/config/radio.json': '{broken' } });
  await w.ask('favourite', { stationUuid: 'a', on: true });
  assert.equal(w.files.get('/config/radio.json'), '{broken');
  assert.deepEqual(w.last(), { kind: 'failed', message: 'Your favourite stations could not be saved.' });
});

test('playing a favorite takes its new address', async () => {
  const old = wire('a', { urlResolved: 'https://old.example/a', favourite: true });
  const w = world({ files: { '/config/radio.json': JSON.stringify({ schema: 1, favourites: [old] }) } });
  await w.ask('play', { stationUuid: 'a' });
  assert.equal(w.saved().favourites[0].urlResolved, 'https://s.example/a.mp3');
});

test('the media keys pause and play the station', async () => {
  const w = world();
  await w.ask('play', { stationUuid: 'a' });
  w.handlers.pause();
  assert.equal(w.audios.at(-1).paused, true);
  assert.equal(w.playing().playing, false);
  w.handlers.play();
  assert.equal(w.audios.at(-1).paused, false);
  assert.equal(w.playing().playing, true);
  w.handlers.stop();
  assert.equal(w.last().playing, false);
});

test('the card\'s buttons arrive as mediaControl from the media part', async () => {
  const w = world();
  w.emit('mediaControl', { type: 'media', action: 'play' });
  assert.equal(w.sent.length, 0);
  await w.ask('play', { stationUuid: 'a' });
  w.emit('mediaControl', { type: 'media', action: 'playPause' });
  assert.equal(w.playing().playing, false);
  w.emit('mediaControl', { type: 'media', action: 'playPause' });
  assert.equal(w.playing().playing, true);
  w.emit('mediaControl', { type: 'media', action: 'stop' });
  assert.deepEqual(w.last(), { kind: 'state', station: null, playing: false });
});
