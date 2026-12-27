import test from 'node:test';
import assert from 'node:assert/strict';
import { Analyser, BANDS, bandEdge, create } from '../page/daemon/levels.js';

const RATE = 48000;
const sine = (hz, loud) => Float32Array.from({ length: 4096 }, (_, i) => loud * Math.sin((2 * Math.PI * hz * i) / RATE));
function heard(samples) {
  const a = new Analyser(RATE);
  let l;
  for (let i = 0; i < 20; i++) l = a.frame(samples, 1 / 30);
  return l;
}

test('a tone lights its own band', () => {
  for (const hz of [440, 1000, 3000, 9000]) {
    const { bands } = heard(sine(hz, 0.5));
    const band = bands.indexOf(Math.max(...bands));
    assert.ok(bandEdge(band) <= hz && hz <= bandEdge(band + 1), `${hz} lit ${band}`);
    assert.ok(bands[band] > 229);
  }
});

test('levels have the wire shape: 32 whole numbers from 0 to 255, and four more', () => {
  const l = heard(sine(60, 0.8));
  assert.deepEqual(Object.keys(l).sort(), ['bands', 'bass', 'beat', 'high', 'mid']);
  assert.equal(l.bands.length, BANDS);
  for (const n of [...l.bands, l.bass, l.mid, l.high, l.beat]) assert.ok(Number.isInteger(n) && n >= 0 && n <= 255);
  assert.ok(l.bass > l.high);
});

test('silence stays still', () => {
  const l = heard(new Float32Array(4096));
  assert.ok([...l.bands, l.bass, l.beat].every((n) => n === 0));
});

test('a bass note after silence is a beat', () => {
  const a = new Analyser(RATE);
  for (let i = 0; i < 10; i++) a.frame(new Float32Array(4096), 1 / 30);
  assert.equal(a.frame(sine(60, 0.8), 1 / 30).beat, 255);
});

function setup() {
  const sent = [], limits = [], events = {}, timers = new Set();
  const audio = Object.assign(new EventTarget(), { paused: false });
  const contexts = [];
  class AudioContext {
    sampleRate = RATE; destination = {}; state = 'running'; resumed = 0;
    constructor() { contexts.push(this); }
    createMediaElementSource() { return { connect() {} }; }
    createAnalyser() { return { connect() {}, getFloatTimeDomainData(b) { b.set(sine(440, 0.5)); } }; }
    resume() { this.resumed++; this.state = 'running'; return Promise.resolve(); }
  }
  let now = 0;
  const window = { AudioContext, setInterval: (f) => { const t = { f }; timers.add(t); return t; }, clearInterval: (t) => timers.delete(t) };
  const ctx = {
    send: (m) => sent.push(m), limit: (k) => limits.push(k),
    on: (e, f) => (events[e] ??= []).push(f), emit: (e, v) => (events[e] ?? []).forEach((f) => f(v)),
    env: { window, now: () => now },
  };
  const levels = create(ctx);
  return { ctx, levels, sent, limits, audio, contexts, timers, tick() { now += 34; for (const t of [...timers]) t.f(); } };
}

test('numbers come only while asked for', () => {
  const s = setup();
  s.ctx.emit('songElement', s.audio);
  s.tick();
  assert.equal(s.sent.length, 0);
  s.levels.handle({ type: 'visualiser', action: 'listen', on: true });
  s.tick();
  assert.equal(s.sent[0].type, 'visualiser');
  assert.equal(s.sent[0].reply.kind, 'levels');
  s.levels.handle({ type: 'visualiser', action: 'listen', on: false });
  assert.equal(s.timers.size, 0);
});

test('radio cannot be heard, and that is said once', () => {
  const s = setup();
  s.levels.handle({ type: 'visualiser', action: 'listen', on: true });
  s.ctx.emit('sound', { owner: 'radio' });
  s.ctx.emit('sound', { owner: 'radio' });
  assert.deepEqual(s.limits, ['visualiserRadio']);
  assert.equal(s.sent.filter((m) => m.reply?.kind === 'failed').length, 1);
});

test('audioLevels answers with sixteen bands', () => {
  const s = setup();
  s.ctx.emit('songElement', s.audio);
  s.levels.handle({ type: 'audioLevels', on: true });
  s.tick();
  assert.equal(s.sent[0].type, 'audioLevels');
  assert.equal(s.sent[0].bands.length, 16);
});

test('a paused song costs nothing: the picture falls still once, and play starts it again', () => {
  const s = setup();
  s.ctx.emit('songElement', s.audio);
  s.levels.handle({ type: 'visualiser', action: 'listen', on: true });
  s.tick();
  s.audio.paused = true;
  s.audio.dispatchEvent(new Event('pause'));
  assert.equal(s.timers.size, 0);
  assert.ok(s.sent.at(-1).reply.levels.bands.every((n) => n === 0));
  s.audio.paused = false;
  s.audio.dispatchEvent(new Event('play'));
  assert.equal(s.timers.size, 1);
});

test('a hidden page costs nothing', () => {
  const s = setup();
  s.ctx.emit('songElement', s.audio);
  s.levels.handle({ type: 'visualiser', action: 'listen', on: true });
  s.ctx.emit('visible', false);
  assert.equal(s.timers.size, 0);
  s.ctx.emit('visible', true);
  assert.equal(s.timers.size, 1);
});

test('sound the browser held back starts with the next press', () => {
  const s = setup();
  s.ctx.emit('songElement', s.audio);
  s.levels.handle({ type: 'visualiser', action: 'listen', on: true });
  const [context] = s.contexts;
  context.state = 'suspended';
  s.ctx.emit('gesture');
  assert.equal(context.state, 'running');
  const { resumed } = context;
  s.ctx.emit('gesture');
  assert.equal(context.resumed, resumed);
});
