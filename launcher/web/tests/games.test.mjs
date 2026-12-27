import { test } from 'node:test';
import assert from 'node:assert/strict';
import { create, steamGame } from '../page/daemon/games.js';
import { create as createSites } from '../page/daemon/sites.js';
import { fake, website } from './sites.fake.mjs';

test('a game is read from an ID, a store address or a start link, and from nothing else', () => {
  assert.deepEqual(steamGame('620'), { key: '620', name: null });
  assert.deepEqual(steamGame('https://store.steampowered.com/app/620/Portal_2/?l=en'), { key: '620', name: 'Portal 2' });
  assert.deepEqual(steamGame('steam://rungameid/620'), { key: '620', name: null });
  for (const bad of ['', '62 0', '12345678901', 'https://evil.example/app/620', 'https://store.steampowered.com/bundle/2']) {
    assert.equal(steamGame(bad), null, bad);
  }
});

test('a store address added as a website becomes a game that Steam starts', () => {
  const f = fake();
  createSites(f.ctx).handle({ type: 'addApp', app: { ...website('steampowered', 'https://store.steampowered.com/app/620/Portal_2/'), name: 'Steampowered' } });
  const { appId } = f.sent.find((m) => m.type === 'appAdded');
  assert.equal(JSON.parse(f.files.get(`apps/${appId}.json`)).launch.command, 'steam://rungameid/620');
  f.sent.length = 0;
  const games = create(f.ctx);
  games.handle({ type: 'games', action: 'list' });
  assert.deepEqual(f.sent, [{ type: 'games', reply: { kind: 'list', stores: [{ store: 'steam', state: 'ready', games: 1 }],
    games: [{ id: '@game:steam:620', name: 'Portal 2', store: 'steam', shown: true }] } }]);
  games.handle({ type: 'games', action: 'open', id: '@game:steam:620' });
  assert.deepEqual(f.went, ['steam://rungameid/620']);
});

test('a hidden game stays in the list and in config.json, whose other settings are kept', () => {
  const f = fake({ files: { 'config.json': '{"schema":1,"other":true}' } });
  createSites(f.ctx).handle({ type: 'addApp', app: { ...website('a', 'https://store.steampowered.com/app/620/A/') } });
  const games = create(f.ctx);
  games.handle({ type: 'games', action: 'show', id: '@game:steam:620', on: false });
  assert.equal(f.sent.at(-1).reply.games[0].shown, false);
  assert.deepEqual(JSON.parse(f.files.get('config.json')), { schema: 1, other: true, hiddenGames: ['@game:steam:620'] });
});

test('an unknown game does not open', () => {
  const f = fake();
  create(f.ctx).handle({ type: 'games', action: 'open', id: '@game:steam:1' });
  assert.deepEqual(f.went, []);
  assert.equal(f.sent[0].type, 'launchFailed');
});
