import { addGame, steamGame } from './games.js';

const APP_SCHEMA = 1;
const MAX_NAME = 40;
const MAX_ID = 40;
const RECENT_KEPT = 16;
const CATALOG_FILE = 'assets/catalog.json';
// Long enough for the browser's own "Open this app?" question to take the focus.
const STILL_HERE_MS = 2500;

const STEAM_STORE = 'https://store.steampowered.com/';
// Only these app links open. Steam's other links can remove games or pass options to them.
const APP_LINKS = {
  steam: {
    ok: /^\/\/(?:(?:rungameid|run)\/\d{1,20}|open\/[a-z]+|store\/\d{1,10})\/?$/,
    web: (rest) => {
      const id = /\/(\d{1,10})\/?$/.exec(rest)?.[1];
      return id ? `${STEAM_STORE}app/${id}` : STEAM_STORE;
    },
  },
  spotify: { ok: /^[^\s\\]*$/, web: (rest) => `https://open.spotify.com/${rest.replace(/^\/+/, '').replaceAll(':', '/')}` },
  tidal: { ok: /^\/\/[^\s\\]*$/, web: () => 'https://tidal.com/' },
};
// Windows apps in the list that have a link of their own.
const CATALOG_LINKS = { 'steam-big-picture': 'steam://open/bigpicture' };

function webAddress(text) {
  if (!/^https?:\/\//i.test(text ?? '')) return null;
  try {
    return new URL(text).href;
  } catch {
    return null;
  }
}

function appLink(text) {
  const [, scheme, rest] = /^([a-z][a-z0-9+.-]*):(.*)$/i.exec((text ?? '').trim()) ?? [];
  const name = scheme?.toLowerCase();
  return name && Object.hasOwn(APP_LINKS, name) && APP_LINKS[name].ok.test(rest) ? { name, rest } : null;
}

/** The address that opens an allowed app link, or null for anything else. */
export function linkFor(text, android) {
  const link = appLink(text);
  if (!link) return null;
  if (!android) return `${link.name}:${link.rest}`;
  // `#` and `;` end the address part of an intent.
  const rest = link.rest.replaceAll('#', '%23').replaceAll(';', '%3B');
  const web = encodeURIComponent(APP_LINKS[link.name].web(rest));
  return `intent:${rest}#Intent;scheme=${link.name};S.browser_fallback_url=${web};end`;
}

export function readJson(files, path) {
  try {
    return JSON.parse(files.read(path));
  } catch {
    return null;
  }
}

const openers = new WeakMap();

/** Opens web addresses and app links. One for each page. */
export function opener(ctx) {
  if (!openers.has(ctx)) openers.set(ctx, createOpener(ctx));
  return openers.get(ctx);
}

function createOpener(ctx) {
  const { window, document, navigator } = ctx.env;
  let timer;

  const count = (id) => {
    const old = readJson(ctx.store.files, 'launches.json');
    const counts = { ...old?.counts, [id]: (old?.counts?.[id] ?? 0) + 1 };
    const recent = [id, ...(old?.recent ?? []).filter((other) => other !== id)].slice(0, RECENT_KEPT);
    ctx.store.files.write('launches.json', JSON.stringify({ schema: APP_SCHEMA, counts, recent }));
  };

  const failed = (key, name) => {
    ctx.limit(key, { name });
    // The interface says "Opening" from the key press on; this ends it.
    ctx.send({ type: 'state', state: { name: 'home' } });
    return false;
  };

  return {
    open(id, name, address) {
      const url = webAddress(address);
      const link = url ? null : linkFor(address, /Android/i.test(navigator.userAgent));
      if (!url && !link) return failed('needsApp', name);
      if (url) {
        const tab = window.open(url, '_blank');
        // Browsers don't count a controller press as a press, so allowing pop-ups is not the only way.
        if (!tab) return failed(ctx.lastInput === 'pad' ? 'controllerPress' : 'popupBlocked', name);
        // With "noopener" window.open always answers null, which would look like a blocked tab.
        try {
          tab.opener = null;
        } catch {}
      } else {
        window.location.assign(link);
      }
      window.clearTimeout(timer);
      if (!id.startsWith('@')) count(id);
      // The session shows "Opening" and brings Home back with the person.
      ctx.emit('launch', { id, name });
      if (link) {
        // A page is never told whether an app opened: still being in front is the only sign.
        timer = window.setTimeout(() => {
          if (document.visibilityState === 'visible' && document.hasFocus()) ctx.limit('appLink', { name });
        }, STILL_HERE_MS);
      }
      return true;
    },
  };
}

const addressOf = (launch) => ({ website: launch?.url, program: launch?.command, shortcut: launch?.path })[launch?.kind];

const words = (text) => (text ?? '').toLowerCase().match(/[\p{Alphabetic}\p{N}]+/gu) ?? [];

const isId = (id) => /^[a-z0-9-]{1,40}$/.test(id ?? '');

function slug(name) {
  const id = (name ?? '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-/, '').slice(0, MAX_ID).replace(/-+$/, '');
  return id || 'app';
}

function uniqueId(wanted, taken) {
  const base = isId(wanted) ? wanted : slug(wanted);
  let id = base;
  for (let n = 2; taken(id); n += 1) {
    const tail = `-${n}`;
    id = base.slice(0, MAX_ID - tail.length).replace(/-+$/, '') + tail;
  }
  return id;
}

const tidyName = (name) => [...(name ?? '').trim()].slice(0, MAX_NAME).join('').trimEnd();

function rank(entry, wanted) {
  const name = words(entry.name);
  if (name.join('').startsWith(wanted.join(''))) return 0;
  const starts = (pool) => wanted.every((w) => pool.some((p) => p.startsWith(w)));
  if (starts(name)) return 1;
  const pool = [...name, ...words(entry.about), ...words(entry.category), ...(entry.keywords ?? []).flatMap(words)];
  return starts(pool) ? 2 : null;
}

function search(entries, query, category) {
  const wanted = words(query);
  return entries
    .filter((entry) => !category || entry.category === category)
    .map((entry) => ({ entry, rank: rank(entry, wanted) }))
    .filter((found) => found.rank !== null)
    .sort((a, b) => a.rank - b.rank)
    .map((found) => found.entry);
}

export function create(ctx) {
  const { files } = ctx.store;
  const { open } = opener(ctx);
  let list = null;
  let loading = false;
  let waiting = [];

  /** Saves the tile and answers its ID, or throws a sentence. */
  function save(app, rowId) {
    let entry = { ...app, name: tidyName(app.name) };
    const address = addressOf(entry.launch);
    const game = steamGame(address, { idAlone: false });
    if (game) {
      // The interface names a website after its host when nobody typed a name.
      const typed = /^(store|steampowered|steam)$/i.test(entry.name) ? '' : entry.name;
      const name = tidyName(typed || game.name || `Steam game ${game.key}`);
      entry = {
        ...entry,
        id: slug(name),
        name,
        launch: { kind: 'program', command: `steam://rungameid/${game.key}`, args: [] },
      };
    } else if (entry.launch?.kind !== 'builtIn') {
      const fits = entry.launch?.kind === 'website' ? webAddress(address) : webAddress(address) || appLink(address);
      if (!fits) {
        throw entry.launch?.kind === 'website'
          ? 'Enter a web address that starts with https://.'
          : 'A web browser can’t start programs. Add its website, or get the Tenfoot app.';
      }
    }
    if (!entry.name) throw 'Enter a name for it.';

    entry.id = uniqueId(entry.id, (id) => files.read(`apps/${id}.json`) !== null);
    const rowsText = files.read('rows.json');
    const rows = rowsText === null ? null : readJson(files, 'rows.json');
    if (rowsText !== null && !Array.isArray(rows?.rows)) throw 'The list of rows could not be read.';
    files.write(`apps/${entry.id}.json`, JSON.stringify(entry));
    if (rows && !rows.rows.some((row) => row.apps.includes(entry.id))) {
      const row = rows.rows.find((r) => r.id === rowId) ?? rows.rows[0];
      if (row) row.apps.push(entry.id);
      else rows.rows.push({ id: 'apps', title: 'Apps', apps: [entry.id] });
      files.write('rows.json', JSON.stringify(rows));
      ctx.send({ type: 'configChanged', what: 'rows' });
    }
    if (game) addGame(ctx, game.key, entry.name);
    ctx.emit?.('appSaved', entry.id);
    ctx.send({ type: 'configChanged', what: 'apps' });
    return entry;
  }

  function addApp({ app, rowId }) {
    try {
      const saved = save(app, rowId);
      ctx.send({ type: 'appAdded', ok: true, appId: saved.id, message: `${saved.name} is on the home screen now.` });
    } catch (problem) {
      const message = typeof problem === 'string' ? problem : `${app?.name ?? 'The app'} could not be saved in this browser.`;
      ctx.send({ type: 'appAdded', ok: false, message });
    }
  }

  function addEntry(entryId, rowId) {
    const failed = (message) => ({ kind: 'failed', entryId, message });
    const entry = list.entries.find((e) => e.id === entryId);
    if (!entry) return failed('That app is not in Tenfoot’s list.');
    const link = CATALOG_LINKS[entryId];
    if (entry.kind === 'windowsApp' && !link) {
      return failed(`${entry.name} is a Windows program, which a web browser can’t start. Get the Tenfoot app to use it.`);
    }
    const opens = {
      website: { kind: 'website', url: entry.url },
      builtIn: { kind: 'builtIn', screen: entry.id },
      windowsApp: { kind: 'program', command: link, args: [] },
    }[entry.kind];
    try {
      const fullscreen = entry.fullscreen ?? (entry.kind === 'builtIn' ? 'off' : 'auto');
      const saved = save({ schema: APP_SCHEMA, id: entry.id, name: entry.name, launch: opens, fullscreen }, rowId);
      return { kind: 'done', entryId, appId: saved.id, message: `${saved.name} is on the home screen now.` };
    } catch (problem) {
      return failed(typeof problem === 'string' ? problem : `${entry.name} could not be saved in this browser.`);
    }
  }

  function catalog(message) {
    const reply = (value) => ctx.send({ type: 'catalog', reply: value });
    const { action, entryId, rowId, query } = message;
    if (action === 'packages') {
      return reply({ kind: 'packages', query, packages: [], message: 'Installing Windows apps needs the Tenfoot app.' });
    }
    if (action === 'install' && /^(winget|msstore):/.test(entryId)) {
      return reply({ kind: 'failed', entryId, message: 'Installing Windows apps needs the Tenfoot app.' });
    }
    if (!list) {
      waiting.push(message);
      return load();
    }
    if (action === 'categories') reply({ kind: 'categories', categories: list.categories });
    if (action === 'search') reply({ kind: 'results', entries: search(list.entries, query, message.category), installed: Object.keys(CATALOG_LINKS) });
    if (action === 'add' || action === 'install') reply(addEntry(entryId, rowId));
  }

  async function load() {
    if (list || loading) return;
    loading = true;
    try {
      const answer = await ctx.env.fetch(CATALOG_FILE);
      if (!answer.ok) throw new Error('no list');
      const read = JSON.parse(await answer.text());
      if (!Array.isArray(read.entries) || !Array.isArray(read.categories)) throw new Error('not a list');
      list = read;
    } catch {
      list = null;
    }
    loading = false;
    const asked = waiting;
    waiting = [];
    if (list) {
      asked.forEach(catalog);
    } else if (asked.length) {
      const message = 'Unable to load the list of apps. Check your connection and try again.';
      ctx.send({ type: 'catalog', reply: { kind: 'failed', message } });
    }
  }

  function launch(appId) {
    // The tile in "Make it yours": no app of the person's, so it is not counted ("@").
    if (appId === 'tenfoot-website') return open('@website', 'Tenfoot website', 'https://tenfoot.derpasticous.com/');
    const app = readJson(files, `apps/${appId}.json`);
    if (!app) {
      return ctx.send({ type: 'launchFailed', appId, message: 'That app is no longer on the home screen.' });
    }
    // The interface opens Tenfoot's own screens itself.
    if (app.launch?.kind === 'builtIn') return;
    open(appId, app.name, addressOf(app.launch));
  }

  return {
    handles: ['launch', 'addApp', 'installedApps', 'catalog'],
    handle(message) {
      if (message.type === 'launch') launch(message.appId);
      if (message.type === 'addApp') addApp(message);
      if (message.type === 'installedApps') {
        const text = 'A web browser can’t see the apps on this device. Add a website instead, or get the Tenfoot app.';
        ctx.send({ type: 'installedApps', apps: [], message: text });
      }
      if (message.type === 'catalog') catalog(message);
    },
    start: load,
  };
}
