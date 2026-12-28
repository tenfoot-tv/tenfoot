import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { deflateRawSync } from 'node:zlib';
import { create, readZip, writeZip } from '../page/daemon/settings.js';
import { APPS, ROWS, SHELLS, SKINS, CONFIG } from '../page/daemon/defaults.js';

const repo = new URL('../../../', import.meta.url);
const source = (path) => JSON.parse(readFileSync(new URL(path, repo), 'utf8'));

function fakeFiles() {
  const map = new Map();
  return {
    map,
    read: (p) => map.get(p) ?? null,
    write: (p, t) => { map.set(p, t); return true; },
    remove: (p) => map.delete(p),
    list: (prefix = '') => [...map.keys()].filter((k) => k.startsWith(prefix)).sort(),
  };
}
function setup(over = {}) {
  const files = fakeFiles();
  const sent = [];
  const ctx = {
    store: { files }, send: (m) => sent.push(m), on() {}, emit() {}, limit() {}, native: {},
    env: { window: { crypto: globalThis.crypto }, document: {}, now: () => 1000 }, ...over,
  };
  const module = create(ctx);
  module.start();
  return {
    ctx, files, module,
    json: (p) => JSON.parse(files.read(p)),
    say: async (m) => { sent.length = 0; await module.handle(m); return sent.splice(0); },
  };
}
const changed = (what) => ({ type: 'configChanged', what });
const notice = (message) => ({ type: 'notice', message });
const skinOf = (shell, name) => ({ ...structuredClone(SKINS[shell]), name });

test('the first start has the three rows, and every website is the catalog entry', () => {
  const { json, files } = setup();
  assert.deepEqual(json('rows.json').rows.map((r) => r.title), ['Watch', 'Listen', 'Play']);
  const catalog = source('resources/catalog.json').entries;
  const ids = json('rows.json').rows.flatMap((r) => r.apps);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ids) {
    const app = json(`apps/${id}.json`);
    const entry = catalog.find((e) => e.id === id);
    // Everything is in the browser here.
    assert.equal(app.name, entry.name.replace(' in the browser', ''));
    if (entry.kind === 'website') assert.equal(app.launch.url, entry.url);
    else assert.deepEqual(app.launch, { kind: 'builtIn', screen: id });
  }
  assert.equal(files.list('apps/').length, ids.length);
  assert.equal(APPS.length, ids.length);
  assert.equal(ROWS.rows.length, 3);
});

test('the website opens the app on one home screen, once', () => {
  const at = (href) => {
    const went = [];
    const window = { crypto: globalThis.crypto, location: { href }, history: { state: null, replaceState: (_, __, url) => went.push(String(url)) } };
    const s = setup({ env: { window, document: {}, now: () => 1000 } });
    return [s.json('config.json').activeShell, went];
  };
  assert.deepEqual(at('https://app.example/?home=nebula'), ['nebula', ['https://app.example/']]);
  assert.deepEqual(at('https://app.example/?home=nothing&source=installed'), ['living-room', ['https://app.example/?source=installed']]);
  assert.deepEqual(at('https://app.example/'), ['living-room', []]);
});

test('a second start changes nothing the person did', () => {
  const s = setup();
  s.files.write('rows.json', '{"schema":1,"rows":[]}');
  s.files.remove('apps/netflix.json');
  create(s.ctx).start();
  assert.deepEqual(s.json('rows.json').rows, []);
  assert.equal(s.files.read('apps/netflix.json'), null);
});

test('the built-in looks are the desktop files', () => {
  for (const shell of SHELLS) {
    const dir = shell.id === 'living-room' ? 'launcher/ui/src/shells/living-room/'
      : shell.id === 'horizon-minimal' ? 'launcher/slint/ui/screens/split-horizon/minimal/' : `launcher/slint/ui/screens/${shell.id}/`;
    const file = source(`${dir}shell.json`);
    assert.equal(shell.name, file.name);
    assert.deepEqual(shell.tokens, file.tokens ?? []);
    assert.deepEqual(shell.options.map((o) => o.id), (file.options ?? []).map((o) => o.id));
    assert.deepEqual(SKINS[shell.id], source(`${dir}skin.json`));
  }
  assert.equal(SHELLS.length, 14);
});

test('ready tells the look, the settings, the inset and the changed keys', async () => {
  const { say } = setup();
  const types = (await say({ type: 'ready', protocol: 1, shell: 'living-room' })).map((m) => m.type);
  assert.deepEqual(types, ['skin', 'uiSettings', 'screenInset', 'shellSettings', 'inputMap']);
});

test('uiSettings changes only the fields given and drops bad widgets', async () => {
  const { say, json } = setup();
  const out = await say({ type: 'uiSettings', uiSounds: true, homeWidgets: { 'one-row': [
    { widget: 'clock', slot: 'top' }, { widget: 'clock', slot: 'left' }, { widget: 'Bad id', slot: 'x' }] } });
  const { screenMode: _mode, ...rest } = out[1];
  assert.deepEqual(out[0], changed('config'));
  assert.deepEqual(rest, { type: 'uiSettings', onScreenKeyboard: 'tenfoot', homeWidgets: { 'one-row': [{ widget: 'clock', slot: 'top', on: true }] },
    codeAsks: CONFIG.codeAsks, showNowPlaying: false, uiSounds: true });
  assert.equal(json('config.json').uiSounds, true);
});

test('shellSettings keeps allowed values that are not the default', async () => {
  const { say, json } = setup();
  const out = await say({ type: 'shellSettings', shell: 'one-row', options: { 'row-names': 'hide', 'apps-place': 'middle', nope: 'x', 'icon-color': '#aabbcc' } });
  assert.deepEqual(out, [changed('config'), { type: 'shellSettings', options: { 'one-row': { 'icon-color': '#aabbcc', 'row-names': 'hide' } }, skins: {} }]);
  assert.deepEqual(json('config.json').shellOptions['one-row'], { 'icon-color': '#aabbcc', 'row-names': 'hide' });
});

test('the inset is at most 80', async () => {
  const { say } = setup();
  assert.deepEqual(await say({ type: 'screenInset', pixels: 500 }), [changed('config'), { type: 'screenInset', pixels: 80 }]);
});

test('apps are saved, renamed and removed with their tile', async () => {
  const { say, json, files } = setup();
  const app = { schema: 1, id: 'my-site', name: 'My site', launch: { kind: 'website', url: 'https://example.com' } };
  assert.deepEqual(await say({ type: 'saveApp', app }), [changed('apps')]);
  assert.equal(json('rows.json').rows[0].apps.at(-1), 'my-site');
  await say({ type: 'renameApp', appId: 'my-site', name: '  New name ' });
  assert.equal(json('apps/my-site.json').name, 'New name');
  await say({ type: 'setAppBlockAds', appId: 'my-site', block: false });
  await say({ type: 'setAppBrowser', appId: 'my-site', browser: 'firefox' });
  await say({ type: 'setAppKeepOpen', appId: 'my-site', on: true });
  assert.equal(json('apps/my-site.json').launch.blockAds, false);
  assert.equal(json('apps/my-site.json').launch.browser, 'firefox');
  assert.equal(json('apps/my-site.json').keepOpen, true);
  assert.deepEqual(await say({ type: 'deleteApp', appId: 'my-site' }), [changed('apps')]);
  assert.equal(files.read('apps/my-site.json'), null);
  assert.ok(!json('rows.json').rows[0].apps.includes('my-site'));
  assert.deepEqual(await say({ type: 'deleteApp', appId: 'my-site' }), [notice('The app was not removed: there is no app called my-site')]);
  assert.deepEqual(await say({ type: 'renameApp', appId: 'gone', name: 'x' }), [notice('The tile was not renamed: there is no app called gone.')]);
  assert.deepEqual(await say({ type: 'saveApp', app: { ...app, launch: { kind: 'website', url: 'javascript:1' } } }),
    [notice('There was a problem saving the app My site: a website address must start with https:// or http://')]);
});

test('rows are added, moved, ordered and removed as on the desktop', async () => {
  const { say, json } = setup();
  const rows = () => json('rows.json').rows;
  assert.deepEqual(await say({ type: 'addRow', title: 'Watch', appId: 'spotify' }), [changed('rows')]);
  assert.deepEqual(rows().at(-1), { id: 'watch-2', title: 'Watch', apps: ['spotify'] });
  await say({ type: 'moveRow', rowId: 'watch-2', by: -1 });
  assert.equal(rows()[2].id, 'watch-2');
  await say({ type: 'moveRow', rowId: 'watch-2', by: -1, pastHidden: true });
  assert.equal(rows()[1].id, 'watch-2');
  const [a, b] = rows()[0].apps;
  await say({ type: 'moveApp', appId: a, rowId: 'watch', by: 1 });
  assert.deepEqual(rows()[0].apps.slice(0, 2), [b, a]);
  assert.deepEqual(await say({ type: 'moveApp', appId: b, rowId: 'watch', by: -1 }), [notice('The tile was not moved: it is already first in its row.')]);
  await say({ type: 'moveApp', appId: a, rowId: 'watch-2', index: 0 });
  assert.deepEqual(rows()[1].apps, [a, 'spotify']);
  await say({ type: 'setRowOrder', rowId: 'watch', order: 'mostUsed' });
  assert.equal(rows()[0].order, 'mostUsed');
  await say({ type: 'recentRow', on: true });
  assert.equal(json('rows.json').recentlyUsed, true);
  await say({ type: 'renameRow', rowId: 'watch-2', title: ' Mine ' });
  assert.equal(rows()[1].title, 'Mine');
  await say({ type: 'removeRow', rowId: 'watch-2' });
  assert.deepEqual(rows()[0].apps.slice(-2), [a, 'spotify']);
  assert.deepEqual(await say({ type: 'removeRow', rowId: 'none' }), [notice('The row was not removed: there is no row called none.')]);
});

test('a shell comes back with the colors saved for it', async () => {
  const { say, json } = setup();
  const saved = await say({ type: 'theme', action: 'save', skin: skinOf('living-room', 'Mine') });
  assert.deepEqual(saved.map((m) => m.type), ['configChanged', 'skin', 'shellSettings']);
  assert.equal(saved[1].skin.name, 'Mine');
  assert.equal(json('config.json').activeSkin, 'mine');
  const other = await say({ type: 'theme', action: 'shell', shell: 'lavender' });
  assert.deepEqual(other.slice(0, 3), [changed('config'), changed('skin'), { type: 'skin', shell: 'lavender', skin: null, safe: false }]);
  const back = await say({ type: 'theme', action: 'shell', shell: 'living-room' });
  assert.equal(back[2].skin.name, 'Mine');
  const reset = await say({ type: 'theme', action: 'resetShell', shell: 'living-room' });
  assert.equal(reset[2].skin, null);
  assert.equal(reset.at(-1).type, 'uiSettings');
  const [error] = await say({ type: 'theme', action: 'shell', shell: 'nope' });
  assert.equal(error.type, 'themeError');
});

test('a bad theme is refused in words', async () => {
  const { say } = setup();
  const skin = { ...skinOf('living-room', 'Mine'), motion: { focusMs: 900, screenMs: 200, focusScale: 1, shadows: true } };
  assert.deepEqual(await say({ type: 'theme', action: 'save', skin }), [{ type: 'themeError', message: 'This theme cannot be used: focus movement may take at most 150 ms.' }]);
});

test('codes go through the wasm, and files keep them', async () => {
  const native = {
    theme_export: (skin, shell, options) => `TVL2-${shell}-${JSON.parse(skin).name}-${options}`,
    theme_import: (code) => {
      if (code !== 'TVL2-x') throw 'This is not a theme code. Theme codes start with TVL.';
      return JSON.stringify({ skin: skinOf('lavender', 'Shared'), options: {}, notes: ['One color was raised.'] });
    },
  };
  const { say } = setup({ native });
  assert.deepEqual(await say({ type: 'theme', action: 'export' }), [{ type: 'themeCode', code: `TVL2-living-room-${SKINS['living-room'].name}-{}` }]);
  const file = await say({ type: 'theme', action: 'exportFile' });
  assert.equal(file[1].files[0], file[1].saved);
  const good = await say({ type: 'theme', action: 'import', code: 'TVL2-x' });
  assert.equal(good.find((m) => m.type === 'skin').skin.name, 'Shared');
  assert.deepEqual(good.at(-1), notice('The look “Shared” is in use. One color was raised.'));
  assert.deepEqual(await say({ type: 'theme', action: 'import', code: 'milk' }), [{ type: 'themeError', message: 'This is not a theme code. Theme codes start with TVL.' }]);
});

test('a picture from this device becomes the background, and the look has its own back', async () => {
  const { ctx, say, files } = setup({ emit: (name, v) => name === 'chosenFile' && v.path === '/a.jpg' && v.answer(Promise.resolve(new Blob(['x']))) });
  ctx.env.window.createImageBitmap = async () => ({ width: 4000, height: 2000 });
  let size;
  ctx.env.document.createElement = () => ({ getContext: () => ({ drawImage: (...a) => { size = a.slice(3); } }), toDataURL: () => 'data:image/jpeg;base64,eA==' });
  const out = await say({ type: 'theme', action: 'wallpaper', file: '/a.jpg' });
  const { wallpaper } = out.find((m) => m.type === 'skin').skin;
  assert.deepEqual(size, [1920, 960]);
  assert.equal(files.read(`wallpapers/${wallpaper.ref.slice(5)}`), 'data:image/jpeg;base64,eA==');
  const back = await say({ type: 'theme', action: 'wallpaper' });
  assert.deepEqual(back.find((m) => m.type === 'skin').skin.wallpaper, SKINS['living-room'].wallpaper);
  assert.equal((await say({ type: 'theme', action: 'wallpaper', file: '/b.jpg' }))[0].type, 'themeError');
});

test('buttons keep a way out', async () => {
  const { say, json } = setup();
  const set = (device, button, to) => say({ type: 'buttons', action: 'set', device, button, to });
  const [ok, map] = await set('keyboard', 'key:116', 'voice');
  assert.equal(ok.message, 'The F5 key now does Voice.');
  assert.deepEqual(map, { type: 'inputMap', remappedKeys: [116] });
  assert.deepEqual(json('input.json').keyboard, [{ vk: 116, ctrl: false, alt: false, shift: false, win: false, action: 'voice' }]);
  assert.equal((await set('keyboard', 'key:27', 'menu'))[0].ok, false);
  assert.match((await set('xinput', 'a', 'menu'))[0].message, /last OK button/);
  assert.match((await set('xinput', 'guide', 'menu'))[0].message, /Home buttons always go home/);
  assert.equal((await set('xinput-1', 'y', 'menu'))[0].file.gamepad[0].slot, 1);
  const reset = await say({ type: 'buttons', action: 'reset' });
  assert.deepEqual([reset[0].file.keyboard, reset[0].file.gamepad], [[], []]);
});

test('icons: describe, background and reset', async () => {
  const { say, json } = setup();
  const ask = (request) => say({ type: 'icons', request });
  const [tile] = await ask({ action: 'describe', appId: 'netflix' });
  assert.equal(tile.reply.kind, 'tile');
  assert.equal(tile.reply.source, 'monogram');
  const background = { mode: 'color', color: '#112233' };
  const out = await ask({ action: 'background', appId: 'netflix', background });
  assert.deepEqual(out, [{ type: 'icons', reply: { kind: 'done', appId: 'netflix', message: 'The tile color is saved.' } }, changed('apps')]);
  assert.deepEqual(json('apps/netflix.json').tile.background, background);
  await ask({ action: 'set', appId: 'netflix', pick: { from: 'bundled', name: 'film' } });
  assert.deepEqual(json('apps/netflix.json').icon.custom, { from: 'bundled', name: 'film' });
  await ask({ action: 'reset', appId: 'netflix' });
  assert.equal(json('apps/netflix.json').icon.custom, undefined);
  assert.deepEqual(await ask({ action: 'browse', want: 'media' }), []);
});

test('setup: progress and the settings code', async () => {
  const { say, json } = setup();
  const ask = (request) => say({ type: 'setup', id: 7, request });
  assert.deepEqual(await ask({ kind: 'loadProgress' }), [{ type: 'setupReply', id: 7, ok: true, result: null }]);
  await ask({ kind: 'saveProgress', progress: { step: 2 } });
  assert.deepEqual((await ask({ kind: 'loadProgress' }))[0].result, { step: 2 });
  assert.equal((await ask({ kind: 'setAdminCode', code: '12' }))[0].message, 'The code must be four digits.');
  await ask({ kind: 'setAdminCode', code: '1234' });
  const [, salt, hex] = json('config.json').adminCodeHash.split(':');
  const digest = Buffer.from(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${salt}1234`))).toString('hex');
  assert.equal(hex, digest);
  await ask({ kind: 'clearAdminCode' });
  assert.equal(json('config.json').adminCodeHash, null);
});

test('setup: input and weather answers', async () => {
  const { say } = setup();
  const ask = (request) => say({ type: 'setup', id: 7, request });
  assert.deepEqual((await ask({ kind: 'inputDevices' }))[0].result.map((d) => d.id), ['keyboard', 'mouse']);
  assert.deepEqual(await ask({ kind: 'saveInputMap', deviceId: 'keyboard', map: { ok: 'key:116' } }),
    [{ type: 'setupReply', id: 7, ok: true, result: null }, { type: 'inputMap', remappedKeys: [116] }]);
  assert.equal((await ask({ kind: 'saveInputMap', deviceId: 'keyboard', map: { ok: 'a' } }))[0].ok, false);
  assert.ok((await ask({ kind: 'weatherCountries' }))[0].result.length > 10);
});

test('a backup leaves the code out and comes back whole', async () => {
  const a = setup();
  await a.say({ type: 'setup', id: 1, request: { kind: 'setAdminCode', code: '1234' } });
  await a.say({ type: 'renameApp', appId: 'netflix', name: 'Films' });
  let saved;
  a.ctx.env.window.Blob = Blob;
  a.ctx.env.window.URL = { createObjectURL: (b) => { saved = b; return 'blob:x'; }, revokeObjectURL() {} };
  a.ctx.env.window.setTimeout = () => {};
  let name;
  a.ctx.env.document = { body: { append() {} }, createElement: () => ({ click() { name = this.download; }, remove() {} }) };
  const [result] = await a.say({ type: 'backup', to: '/downloads' });
  assert.equal(result.ok, true);
  assert.equal(name, 'Tenfoot.zip');
  const bytes = new Uint8Array(await saved.arrayBuffer());
  const files = await readZip(bytes);
  assert.ok(!('adminCodeHash' in JSON.parse(new TextDecoder().decode(files.get('config.json')))));

  const pick = (data) => ({ body: { append() {} }, createElement: () => {
    const on = {};
    return { style: {}, addEventListener: (e, f) => { on[e] = f; }, remove() {}, files: [new Blob([data])], click() { on.change(); } };
  } });
  const b = setup();
  await b.say({ type: 'screenInset', pixels: 9 });
  b.ctx.env.document = pick(bytes);
  const out = await b.say({ type: 'restore', from: '/downloads' });
  assert.deepEqual(out[0], { type: 'backupResult', ok: true, message: 'Setup restored.' });
  assert.equal(b.json('apps/netflix.json').name, 'Films');
  assert.equal(b.json('config.json').screenInset, 9);
  b.ctx.env.document = pick(new Uint8Array([1, 2, 3]));
  assert.deepEqual(await b.say({ type: 'restore', from: '/downloads' }), [{ type: 'backupResult', ok: false, message: 'Could not read Tenfoot.zip. Try another backup.' }]);
  assert.equal(b.json('apps/netflix.json').name, 'Films');
});

test('a compressed zip from the desktop reads, a path outside the folder does not', async () => {
  const text = new TextEncoder().encode('{"schema":1}'.repeat(20));
  const zip = writeZip([['config.json', text]]);
  const packed = new Uint8Array(deflateRawSync(text));
  const parts = writeZip([['config.json', packed]]);
  const view = new DataView(parts.buffer);
  const central = view.getUint32(parts.length - 6, true);
  view.setUint16(8, 8, true);
  view.setUint16(central + 10, 8, true);
  view.setUint32(central + 16, new DataView(zip.buffer).getUint32(14, true), true);
  assert.deepEqual((await readZip(parts)).get('config.json'), text);
  assert.deepEqual((await readZip(zip)).get('config.json'), text);
  await assert.rejects(readZip(writeZip([['../x.json', text]])));
});

test('a damaged file stays as it is, and changes last for this visit', async () => {
  const { say, files, ctx } = setup();
  const bad = '{"schema":1,';
  for (const p of ['config.json', 'rows.json', 'input.json', 'apps/netflix.json', 'skins/mine.json']) files.write(p, bad);
  const ui = await say({ type: 'uiSettings', uiSounds: true });
  assert.deepEqual(ui[0], changed('config'));
  assert.equal(ui[1].uiSounds, true);
  assert.equal((await say({ type: 'uiSettings', showNowPlaying: true }))[1].uiSounds, true);
  assert.deepEqual(await say({ type: 'addRow', title: 'Mine' }), [changed('rows')]);
  assert.equal(JSON.parse(ctx.visitFiles.get('rows.json')).rows.at(-1).title, 'Mine');
  assert.equal((await say({ type: 'buttons', action: 'holdForHome', on: false }))[0].file.holdForHome, false);
  assert.deepEqual(await say({ type: 'renameApp', appId: 'netflix', name: 'x' }), [notice('The tile was not renamed: netflix.json can’t be read.')]);
  const app = { schema: 1, id: 'netflix', name: 'Netflix', launch: { kind: 'website', url: 'https://www.netflix.com' } };
  assert.deepEqual(await say({ type: 'saveApp', app }), [changed('apps')]);
  const look = await say({ type: 'theme', action: 'save', skin: skinOf('living-room', 'Mine') });
  assert.equal(look.find((m) => m.type === 'skin').skin.name, 'Mine');
  assert.ok(files.read('skins/mine-2.json'));
  for (const p of ['config.json', 'rows.json', 'input.json', 'apps/netflix.json', 'skins/mine.json']) assert.equal(files.read(p), bad, p);
});

test('settings the browser keeps for this visit only still apply', async () => {
  const { say, files } = setup();
  const { write } = files;
  files.write = (p, t) => { write(p, t); return false; };
  assert.deepEqual((await say({ type: 'uiSettings', uiSounds: true })).map((m) => m.type), ['configChanged', 'uiSettings']);
});

test('a failed save says what to do, without the error text', async () => {
  const { say, files } = setup();
  files.write = () => { throw new Error('QuotaExceededError'); };
  assert.deepEqual((await say({ type: 'screenInset', pixels: 4 }))[0], notice('The settings could not be saved. Reload the page and try again.'));
});
