import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { create, linkFor } from '../page/daemon/sites.js';
import { fake, website, program } from './sites.fake.mjs';

const LIST = readFileSync(new URL('../../../resources/catalog.json', import.meta.url), 'utf8');
const launch = (f, appId) => create(f.ctx).handle({ type: 'launch', appId });

test('a website opens in its own tab before handle returns, and the session is told', () => {
  const f = fake({ apps: [website('news', 'https://news.example.com')] });
  launch(f, 'news');
  assert.deepEqual(f.opened, ['https://news.example.com/']);
  assert.deepEqual(f.launched, [{ id: 'news', name: 'news' }]);
  assert.deepEqual(f.limits, []);
});

test('the way back to the website is no app: nothing is counted', () => {
  const f = fake({ apps: [] });
  launch(f, 'tenfoot-website');
  assert.deepEqual(f.opened, ['https://tenfoot.derpasticous.com/']);
  assert.equal(f.files.has('launches.json'), false);
});

test('a blocked tab is said, and nothing counts as opened', () => {
  const f = fake({ apps: [website('news', 'https://news.example.com')], blocked: true });
  launch(f, 'news');
  assert.deepEqual(f.limits, [['popupBlocked', { name: 'news' }]]);
  assert.deepEqual(f.launched, []);
  assert.deepEqual(f.sent, [{ type: 'state', state: { name: 'home' } }], '"Opening" ends');
  assert.equal(f.files.has('launches.json'), false);
});

test('a tab refused to a controller press says which press works', () => {
  for (const [lastInput, key] of [['pad', 'controllerPress'], ['key', 'popupBlocked']]) {
    const f = fake({ apps: [website('news', 'https://news.example.com')], blocked: true });
    f.ctx.lastInput = lastInput;
    launch(f, 'news');
    assert.deepEqual(f.limits, [[key, { name: 'news' }]]);
  }
});

test('only web addresses and the listed app links are ever opened', () => {
  for (const bad of ['javascript:alert(1)', ' JaVaScript:alert(1)', 'data:text/html,x', 'file:///c:/x', 'ms-settings:x',
    'blob:https://a.b/c', 'intent://x#Intent;end', 'steam://uninstall/620', 'steam://run/620//-evil/', 'C:\\a.exe', '']) {
    for (const app of [website('x', bad), program('x', bad)]) {
      const f = fake({ apps: [app] });
      launch(f, 'x');
      assert.deepEqual([f.opened, f.went], [[], []], bad);
      assert.deepEqual(f.limits, [['needsApp', { name: 'x' }]], bad);
    }
  }
  assert.equal(linkFor('steam://rungameid/620', false), 'steam://rungameid/620');
});

test('an app link goes through the browser and leaves the page where it is', () => {
  const f = fake({ apps: [program('spotify', 'spotify:playlist:abc')] });
  launch(f, 'spotify');
  assert.deepEqual([f.opened, f.went], [[], ['spotify:playlist:abc']]);
  assert.deepEqual(f.launched, [{ id: 'spotify', name: 'spotify' }]);
});

test('on Android an app link is an intent with a web page to fall back on', () => {
  assert.equal(linkFor('steam://rungameid/620', true),
    'intent://rungameid/620#Intent;scheme=steam;S.browser_fallback_url=https%3A%2F%2Fstore.steampowered.com%2Fapp%2F620;end');
  assert.equal(linkFor('spotify:track:a;b#Intent;x', true),
    'intent:track:a%3Bb%23Intent%3Bx#Intent;scheme=spotify;S.browser_fallback_url=https%3A%2F%2Fopen.spotify.com%2Ftrack%2Fa%253Bb%2523Intent%253Bx;end');
});

test('an app link that takes nobody away says what to do, and one that does says nothing', () => {
  for (const [visible, said] of [['visible', [['appLink', { name: 'spotify' }]]], ['hidden', []]]) {
    const f = fake({ apps: [program('spotify', 'spotify:')] });
    launch(f, 'spotify');
    assert.deepEqual(f.limits, []);
    f.ctx.env.document.visibilityState = visible;
    f.tick();
    assert.deepEqual(f.limits, said);
  }
});

test('launches are counted as on the desktop', () => {
  const f = fake({ apps: [website('a', 'https://a.example'), website('b', 'https://b.example')] });
  for (const id of ['a', 'b', 'a']) launch(f, id);
  assert.deepEqual(JSON.parse(f.files.get('launches.json')), { schema: 1, counts: { a: 2, b: 1 }, recent: ['a', 'b'] });
});

test('addApp never overwrites and goes at the end of the row asked for', () => {
  const rows = { schema: 1, rows: [{ id: 'one', title: 'One', apps: ['news'] }, { id: 'two', title: 'Two', apps: [] }] };
  const f = fake({ apps: [website('news', 'https://a.example')], files: { 'rows.json': JSON.stringify(rows) } });
  create(f.ctx).handle({ type: 'addApp', app: website('news', 'https://b.example'), rowId: 'two' });
  assert.deepEqual(f.sent.find((m) => m.type === 'appAdded'),
    { type: 'appAdded', ok: true, appId: 'news-2', message: 'news is on the home screen now.' });
  assert.deepEqual(JSON.parse(f.files.get('rows.json')).rows[1].apps, ['news-2']);
  assert.match(f.files.get('apps/news.json'), /a\.example/);
  assert.ok(f.sent.some((m) => m.type === 'configChanged' && m.what === 'apps'));
});

test('addApp refuses a program and a bad address and saves nothing', () => {
  for (const app of [program('x', 'C:\\x.exe'), website('x', 'javascript:alert(1)')]) {
    const f = fake();
    create(f.ctx).handle({ type: 'addApp', app });
    assert.equal(f.sent[0].ok, false);
    assert.equal(f.files.size, 0);
  }
});

test('installedApps is empty and says why', () => {
  const f = fake();
  create(f.ctx).handle({ type: 'installedApps' });
  assert.equal(f.sent[0].type, 'installedApps');
  assert.deepEqual(f.sent[0].apps, []);
  assert.ok(f.sent[0].message);
});

test('the catalog answers requests made before its list has loaded', async () => {
  const f = fake({ list: LIST });
  const sites = create(f.ctx);
  sites.start();
  sites.handle({ type: 'catalog', action: 'categories' });
  assert.equal(f.sent.length, 0);
  await new Promise((r) => setTimeout(r, 5));
  assert.equal(f.sent[0].reply.kind, 'categories');
  assert.ok(f.sent[0].reply.categories.includes('Games'));
  const ask = (m) => { f.sent.length = 0; sites.handle({ type: 'catalog', ...m }); return f.sent.find((x) => x.type === 'catalog').reply; };
  assert.equal(ask({ action: 'search', query: 'netf' }).entries[0].id, 'netflix');
  // The interface offers "Add" for these: a link of their own opens them.
  assert.deepEqual(ask({ action: 'search', query: 'steam' }).installed, ['steam-big-picture']);
  assert.ok(ask({ action: 'search', query: '', category: 'Games' }).entries.every((e) => e.category === 'Games'));
  assert.equal(ask({ action: 'add', entryId: 'netflix', rowId: 'x' }).appId, 'netflix');
  assert.equal(JSON.parse(f.files.get('apps/netflix.json')).launch.kind, 'website');
  assert.equal(ask({ action: 'install', entryId: 'steam-big-picture' }).kind, 'done');
  assert.equal(JSON.parse(f.files.get('apps/steam-big-picture.json')).launch.command, 'steam://open/bigpicture');
  assert.equal(ask({ action: 'install', entryId: 'vlc' }).kind, 'failed');
  assert.equal(ask({ action: 'add', entryId: 'nope', rowId: 'x' }).entryId, 'nope');
  assert.deepEqual(ask({ action: 'packages', query: 'vlc' }).packages, []);
});

test('a list of apps that does not load says so, and the next request tries again', async () => {
  const f = fake();
  const sites = create(f.ctx);
  sites.handle({ type: 'catalog', action: 'categories' });
  await new Promise((r) => setTimeout(r, 5));
  assert.equal(f.sent[0].reply.kind, 'failed');
  f.ctx.env.fetch = async () => ({ ok: true, text: async () => LIST });
  sites.handle({ type: 'catalog', action: 'categories' });
  await new Promise((r) => setTimeout(r, 5));
  assert.equal(f.sent[1].reply.kind, 'categories');
});
