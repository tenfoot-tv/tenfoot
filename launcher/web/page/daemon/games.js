import { opener, readJson } from './sites.js';

const STORE_KEY = 'steamGames';
const GAME_ID = '@game:steam:';

/** The number and, from a store address, the name of a Steam game; null for anything else. */
export function steamGame(text, { idAlone = true } = {}) {
  const typed = (text ?? '').trim();
  if (idAlone && /^\d{1,10}$/.test(typed)) return { key: typed, name: null };
  const link = /^steam:\/\/(?:rungameid|run|store)\/(\d{1,10})\/?$/i.exec(typed);
  if (link) return { key: link[1], name: null };
  const page = /^(?:https?:\/\/)?store\.steampowered\.com\/app\/(\d{1,10})(?:\/([^/?#]*))?(?:[/?#]|$)/i.exec(typed);
  if (!page) return null;
  let name = page[2] ?? '';
  try {
    name = decodeURIComponent(name);
  } catch {}
  return { key: page[1], name: name.replaceAll('_', ' ').trim() || null };
}

/** Puts a game on the Games wall. A game already there gets the new name. */
export function addGame(ctx, key, name) {
  const games = (ctx.store.get(STORE_KEY) ?? []).filter((game) => game.key !== key);
  const old = (ctx.store.get(STORE_KEY) ?? []).find((game) => game.key === key);
  ctx.store.set(STORE_KEY, [...games, { key, name, lastPlayed: old?.lastPlayed ?? 0 }]);
}

export function create(ctx) {
  const { open } = opener(ctx);
  const { files } = ctx.store;
  const all = () => ctx.store.get(STORE_KEY) ?? [];
  const hidden = () => readJson(files, 'config.json')?.hiddenGames ?? [];

  function answer() {
    const off = new Set(hidden());
    const games = all()
      .sort((a, b) => b.lastPlayed - a.lastPlayed || a.name.localeCompare(b.name))
      .map(({ key, name }) => ({ id: GAME_ID + key, name, store: 'steam', shown: !off.has(GAME_ID + key) }));
    ctx.send({ type: 'games', reply: { kind: 'list', stores: [{ store: 'steam', state: 'ready', games: games.length }], games } });
  }

  function play(id) {
    const game = all().find(({ key }) => GAME_ID + key === id);
    if (!game) {
      return ctx.send({ type: 'launchFailed', appId: id, message: 'That game is no longer in the list.' });
    }
    if (open(id, game.name, `steam://rungameid/${game.key}`)) {
      ctx.store.set(STORE_KEY, all().map((g) => (g.key === game.key ? { ...g, lastPlayed: ctx.env.now() } : g)));
    }
  }

  function show(id, on) {
    const text = files.read('config.json');
    const config = text === null ? {} : readJson(files, 'config.json');
    // A file that does not read is left alone.
    if (!config) return;
    const off = hidden().filter((other) => other !== id);
    files.write('config.json', JSON.stringify({ ...config, hiddenGames: on ? off : [...off, id].sort() }));
    ctx.send({ type: 'configChanged', what: 'config' });
  }

  return {
    handles: ['games'],
    handle({ action, id, on }) {
      if (action === 'open') return play(id);
      if (action === 'show') show(id, on);
      answer();
    },
  };
}
