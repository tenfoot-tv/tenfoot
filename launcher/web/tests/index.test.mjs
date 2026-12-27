import assert from 'node:assert/strict';
import { register } from 'node:module';
import { test } from 'node:test';

// Another part's file may be missing: an empty module stands in for it.
register(`data:text/javascript,${encodeURIComponent(`
  import { existsSync } from 'node:fs';
  export async function resolve(specifier, context, next) {
    if (specifier.startsWith('./') && context.parentURL?.endsWith('/daemon/index.js')
      && !existsSync(new URL(specifier, context.parentURL))) return { url: 'data:text/javascript,', shortCircuit: true };
    return next(specifier, context);
  }`)}`);
const { createDaemon } = await import('../page/daemon/index.js');
const session = await import('../page/daemon/session.js');

function fakeEnv() {
  const timers = new Map();
  let id = 0;
  const document = new EventTarget();
  document.visibilityState = 'visible';
  const window = new EventTarget();
  Object.assign(window, {
    setTimeout: (fn) => { timers.set(++id, fn); return id; },
    clearTimeout: (t) => timers.delete(t),
  });
  const connection = new EventTarget();
  return {
    window, document, connection,
    navigator: { onLine: true, connection },
    now: () => 0,
    runTimers() { for (const [k, fn] of [...timers]) { timers.delete(k); fn(); } },
    show(on) { document.visibilityState = on ? 'visible' : 'hidden'; document.dispatchEvent(new Event('visibilitychange')); },
  };
}
const settle = () => new Promise((done) => setImmediate(done));
function daemon(modules, env = fakeEnv()) {
  const out = [];
  const errors = [];
  env.reportError = (e) => errors.push(e);
  const d = createDaemon({ env, toInterface: (m) => out.push(JSON.parse(m)), modules });
  d.start();
  const say = async (message) => { d.send(JSON.stringify(message)); await settle(); return out.splice(0); };
  return { d, env, out, errors, say };
}
const states = (list) => list.filter((m) => m.type === 'state').map((m) => m.state);

test('ready is answered with home, running, display and network', async () => {
  const { say } = daemon([session]);
  assert.deepEqual(await say({ type: 'ready', protocol: 1, shell: 'one-row' }), [
    { type: 'state', state: { name: 'home' } },
    { type: 'running', appIds: [], background: [] },
    { type: 'display', textScale: 1, reduceMotion: false, lite: false },
    { type: 'network', status: { kind: 'wired', internet: true, wifiAdapter: false } },
  ]);
});

test('display changes only what is given, snaps the text size and keeps the rest of config.json', async () => {
  const { d, say } = daemon([session]);
  d.ctx.store.files.write('config.json', '{"language":"en"}');
  assert.deepEqual(await say({ type: 'display', textScale: 1.3 }), [
    { type: 'display', textScale: 1.25, reduceMotion: false, lite: false },
  ]);
  assert.deepEqual(await say({ type: 'display', lite: true }), [
    { type: 'display', textScale: 1.25, reduceMotion: false, lite: true },
  ]);
  assert.equal(JSON.parse(d.ctx.store.files.read('config.json')).language, 'en');
});

test('a launched site covers the interface until the person comes back', async () => {
  const { d, env, out } = daemon([session]);
  d.ctx.emit('launch', { id: 'tv' });
  env.show(false);
  env.show(true);
  await settle();
  assert.deepEqual(states(out), [
    { name: 'launching', appId: 'tv' }, { name: 'app', appIds: ['tv'] }, { name: 'returning' }, { name: 'home' },
  ]);
});

test('a site in another window does not leave "Opening" on the screen', async () => {
  const { d, env, out } = daemon([session]);
  d.ctx.emit('launch', { id: 'tv' });
  env.runTimers();
  await settle();
  assert.deepEqual(states(out).at(-1), { name: 'home' });
});

test('home tells the other modules; closing what is not open says so', async () => {
  const { d, say } = daemon([session]);
  let home = 0;
  d.ctx.on('home', () => home++);
  assert.deepEqual(await say({ type: 'home' }), [{ type: 'state', state: { name: 'home' } }]);
  assert.equal(home, 1);
  assert.deepEqual(await say({ type: 'closeApp', appId: 'tv' }), [{ type: 'notice', message: 'That app is not open.' }]);
  assert.deepEqual(await say({ type: 'heartbeat', frameMs: 3 }), []);
});

test('the network is told again only when it changed', async () => {
  const { env, out } = daemon([session]);
  env.window.dispatchEvent(new Event('online'));
  env.navigator.onLine = false;
  env.window.dispatchEvent(new Event('offline'));
  await settle();
  assert.deepEqual(out, [{ type: 'network', status: { kind: 'none', internet: false, wifiAdapter: false } }]);
});

test('a module that throws anywhere does not stop the others', async () => {
  const bad = (over) => ({ create: () => ({ handles: ['radio'], handle() {}, ...over }) });
  const boom = () => { throw new Error('boom'); };
  const { say, errors } = daemon([
    { create: boom }, bad({ start: boom }), bad({ handle: boom }), bad({ handle: async () => boom() }),
    { create: (ctx) => ({ handles: ['radio'], handle: () => ctx.send({ type: 'notice', message: 'ok' }) }) },
  ]);
  assert.deepEqual(await say({ type: 'radio', action: 'list' }), [{ type: 'notice', message: 'ok' }]);
  assert.equal(errors.length, 4);
});

test('messages are handled at once and answers arrive after the interface has finished sending', async () => {
  let handled = false;
  const { d, out } = daemon([{ create: (ctx) => ({
    handles: ['launch'], handle() { handled = true; ctx.send({ type: 'notice', message: 'x' }); } }) }]);
  d.send({ type: 'launch', appId: 'tv' });
  assert.equal(handled, true);
  assert.equal(out.length, 0);
  await settle();
  assert.equal(out.length, 1);
});

test('visible and gesture are told until the daemon stops', () => {
  const { d, env } = daemon([]);
  const seen = [];
  d.ctx.on('visible', (v) => seen.push(v));
  d.ctx.on('gesture', () => seen.push('gesture'));
  env.show(false);
  env.window.dispatchEvent(new Event('keydown'));
  d.stop();
  env.show(true);
  assert.deepEqual(seen, [false, 'gesture']);
});

test('ctx.limit is the one the limits part makes', async () => {
  const limits = { createLimit: (ctx) => (key) => ctx.send({ type: 'notice', message: key }), create: () => ({ handles: [] }) };
  const { d, out } = daemon([limits]);
  d.ctx.limit('voice');
  await settle();
  assert.deepEqual(out, [{ type: 'notice', message: 'voice' }]);
});

test('until the person chooses, movement follows the system setting', async () => {
  const env = fakeEnv();
  env.window.matchMedia = () => ({ matches: true });
  const { d, say } = daemon([session], env);
  d.ctx.store.files.write('config.json', '{"reduceMotion":false}');
  assert.equal((await say({ type: 'display' }))[0].reduceMotion, true);
  assert.equal((await say({ type: 'display', reduceMotion: false }))[0].reduceMotion, false);
});

test('all parts together answer ready with home and their own state', async () => {
  const env = fakeEnv();
  env.fetch = async () => { throw new Error('offline'); };
  Object.assign(env.window, { setInterval: () => 0, clearInterval() {} });
  env.document.querySelector = () => null;
  const { d, errors, say } = daemon(undefined, env);
  const types = (await say({ type: 'ready', protocol: 1, shell: 'living-room' })).map((m) => m.type);
  d.stop();
  assert.deepEqual(errors, []);
  for (const type of ['state', 'running', 'display', 'network']) assert.equal(types.filter((t) => t === type).length, 1, type);
});

test('a config.json that can not be read is never overwritten', async () => {
  const { d, say } = daemon([session]);
  d.ctx.store.files.write('config.json', '{"language":');
  const [answer] = await say({ type: 'display', textScale: 1.5 });
  assert.equal(answer.type, 'display');
  assert.equal(d.ctx.store.files.read('config.json'), '{"language":');
});

test('storage that keeps nothing is told once, and only after the person did something', async () => {
  const told = [];
  const limits = { createLimit: () => (key) => told.push(key), create: () => ({ handles: [] }) };
  const { d } = daemon([{ create: (ctx) => { ctx.store.set('early', 1); return { handles: [] }; } }, limits]);
  d.ctx.store.files.write('rows.json', '{}');
  assert.deepEqual(told, []);
  d.ctx.emit('gesture');
  assert.deepEqual(told, []);
  d.ctx.store.files.write('rows.json', '{}');
  d.ctx.store.set('late', 1);
  assert.deepEqual(told, ['storageBlocked']);
});

test('storage that works says nothing', () => {
  const env = fakeEnv();
  env.window.localStorage = { length: 0, key: () => null, getItem: () => null, setItem() {}, removeItem() {} };
  const told = [];
  const { d } = daemon([{ createLimit: () => (key) => told.push(key), create: () => ({ handles: [] }) }], env);
  d.ctx.emit('gesture');
  d.ctx.store.set('a', 1);
  assert.deepEqual(told, []);
});
