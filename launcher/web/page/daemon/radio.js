// Internet radio: the Radio Browser directory, the favorite stations and one audio element.
// The same answers as `crates/launcherd/src/radio.rs` and `supervisor/radio.rs`.

const FILE = '/config/radio.json';
const ALL_SERVERS = 'all.api.radio-browser.info';
const SERVER = /^(?!all\.)[a-z0-9-]+\.api\.radio-browser\.info$/;
const TRIES = 3;
const TIMEOUT_MS = 8000;
const START_MS = 15000;
const LIMIT = 60;
const LONGEST_TEXT = 200;
const LONGEST_ADDRESS = 2048;

const NO_INTERNET = 'There is no internet connection. Connect to the internet, then try again.';
const NO_DIRECTORY = 'The list of radio stations is not answering. Try again in a few minutes.';
const NO_STATION = 'This station is not in the list any more. Choose another one.';
const BAD_ADDRESS = 'This station has no address Tenfoot can play. Choose another one.';
const NOT_STARTED = 'The radio could not start. Try again.';
const NOT_SAVED = 'Your favourite stations could not be saved.';
const notAnswering = (name) => `${name} is not answering. Choose another station, or try again later.`;

const encode = (text) =>
  encodeURIComponent(text).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
const isStationId = (id) => typeof id === 'string' && /^[A-Za-z0-9-]{1,64}$/.test(id);
const tidy = (text) =>
  Array.from(text.split(/[\s\p{Cc}]+/u).filter(Boolean).join(' ')).slice(0, LONGEST_TEXT).join('').trimEnd();

function address(text) {
  const trimmed = text.trim();
  const parts = /^(https?):\/\/([^/?#]+.*)$/i.exec(trimmed);
  if (!parts || trimmed.length > LONGEST_ADDRESS || /[\s\p{Cc}]/u.test(trimmed)) return null;
  return `${parts[1].toLowerCase()}://${parts[2]}`;
}

function searchPath({ query, country, tag }) {
  // A secure page cannot play http streams.
  let path = `/json/stations/search?hidebroken=true&order=clickcount&reverse=true&limit=${LIMIT}&is_https=true`;
  if (query) path += `&name=${encode(query)}`;
  if (/^[a-z]{2}$/i.test(country)) path += `&countrycode=${country.toUpperCase()}`;
  else if (country) path += `&country=${encode(country)}`;
  if (tag) path += `&tag=${encode(tag)}`;
  return path;
}

function stationFrom(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const text = (value) => (value == null ? '' : value);
  const resolved = typeof raw.url_resolved === 'string' && raw.url_resolved.trim() ? raw.url_resolved : raw.url;
  const fields = [raw.stationuuid, raw.name, resolved, text(raw.favicon), text(raw.country), text(raw.tags)];
  if (!fields.every((f) => typeof f === 'string')) return null;
  const urlResolved = address(resolved);
  const name = tidy(raw.name);
  if (!urlResolved || !name || !isStationId(raw.stationuuid)) return null;
  return {
    stationUuid: raw.stationuuid,
    name,
    urlResolved,
    favicon: address(fields[3]) ?? '',
    country: tidy(fields[4]),
    tags: tidy(fields[5]),
    favourite: false,
  };
}

export function create(ctx) {
  const { env, store } = ctx;
  const { window: page, navigator } = env;
  let servers = [];
  let searches = 0;
  // The last play or stop request's number: an answer to an older one is dropped.
  let play = 0;
  let asked = false;
  let found = [];
  let playing = null;
  let audio = null;
  let startTimer = null;

  const reply = (value) => ctx.send({ type: 'radio', reply: value });
  const failed = (message) => reply({ kind: 'failed', message: navigator.onLine === false ? NO_INTERNET : message });

  // ----- the directory

  async function request(url) {
    const { fetch } = env;
    const response = await fetch(url, { signal: AbortSignal.timeout(TIMEOUT_MS), referrerPolicy: 'no-referrer' });
    if (!response.ok) throw new Error(`status ${response.status}`);
    return JSON.parse(await response.text());
  }

  async function findServers() {
    let names = [];
    try {
      const list = await request(`https://${ALL_SERVERS}/json/servers`);
      names = list.map((s) => String(s.name).replace(/\.+$/, '').toLowerCase()).filter((n) => SERVER.test(n));
    } catch { /* no list: no servers */ }
    names = [...new Set(names)].sort();
    const first = Math.floor(Math.random() * names.length);
    return [...names.slice(first), ...names.slice(0, first)];
  }

  // The first server that gives an answer `read` understands (null: it does not).
  async function ask(path, read) {
    const list = servers.length ? servers : await findServers();
    for (let i = 0; i < Math.min(list.length, TRIES); i++) {
      try {
        const value = read(await request(`https://${list[i]}${path}`));
        if (value !== null) {
          servers = [...list.slice(i), ...list.slice(0, i)];
          return value;
        }
      } catch { /* the next server */ }
    }
    servers = [];
    throw new Error(NO_DIRECTORY);
  }

  const playsHls = () => Boolean(element()?.canPlayType('application/vnd.apple.mpegurl'));

  function canPlay(url, isHls = false) {
    if (!url.startsWith('https://')) return false;
    const path = url.split(/[?#]/)[0].toLowerCase();
    if (/\.(pls|m3u|asx|xspf)$/.test(path)) return false;
    return !(isHls || path.endsWith('.m3u8')) || playsHls();
  }

  function playable(list) {
    if (!Array.isArray(list)) return null;
    const stations = new Map();
    for (const raw of list) {
      const station = stationFrom(raw);
      if (station && canPlay(station.urlResolved, Number(raw.hls) === 1) && !stations.has(station.urlResolved)) {
        stations.set(station.urlResolved, station);
      }
    }
    return [...stations.values()];
  }

  async function lookUp(uuid) {
    if (!isStationId(uuid)) throw new Error(NO_STATION);
    const list = await ask(`/json/stations/byuuid?uuids=${uuid}`, (body) => (Array.isArray(body) ? body : null));
    const station = list.map(stationFrom).find((s) => s?.stationUuid === uuid);
    if (!station) throw new Error(NO_STATION);
    return station;
  }

  // ----- favorites

  function load() {
    const text = store.files.read(FILE);
    if (text == null) return { schema: 1, favourites: [] };
    const file = JSON.parse(text);
    if (!Array.isArray(file.favourites ??= [])) throw new Error('favourites is not a list');
    return file;
  }

  function favourites() {
    try {
      return load().favourites;
    } catch {
      return [];
    }
  }

  const isFavourite = (uuid) => favourites().some((s) => s.stationUuid === uuid);

  function editFavourites(change) {
    try {
      const file = load();
      file.favourites = change(file.favourites);
      store.files.write(FILE, JSON.stringify(file, null, 2));
    } catch {
      reply({ kind: 'failed', message: NOT_SAVED });
      return;
    }
    state();
  }

  const add = (station) => editFavourites((list) =>
    (list.some((s) => s.stationUuid === station.stationUuid) ? list : [...list, { ...station, favourite: true }]));

  function known(uuid) {
    return [...found, ...(playing ? [playing.station] : []), ...favourites()].find((s) => s.stationUuid === uuid);
  }

  // ----- the sound

  function element() {
    if (!audio && page.Audio) {
      // No crossOrigin: most stations do not allow it and would not play.
      audio = new page.Audio();
      audio.preload = 'none';
      audio.addEventListener('playing', () => {
        clearStartTimer();
        card();
      });
      audio.addEventListener('pause', () => card());
      audio.addEventListener('error', () => ended(true));
      audio.addEventListener('ended', () => ended(false));
    }
    return audio;
  }

  function clearStartTimer() {
    if (startTimer !== null) page.clearTimeout(startTimer);
    startTimer = null;
  }

  function begin(sound, station, number) {
    sound.src = station.urlResolved;
    clearStartTimer();
    startTimer = page.setTimeout(() => number === play && ended(true), START_MS);
    Promise.resolve(sound.play()).catch((why) => {
      if (number !== play || !playing || why?.name !== 'NotAllowedError') return;
      end();
      state();
      failed(NOT_STARTED);
    });
  }

  function start(number, station) {
    asked = false;
    if (!canPlay(station.urlResolved)) {
      if (playing) {
        end();
        state();
      }
      return failed(BAD_ADDRESS);
    }
    const sound = element();
    if (!sound) return failed(NOT_STARTED);
    ctx.emit('sound', { owner: 'radio' });
    playing = { station };
    begin(sound, station, number);
    state();
    card();
    count(station.stationUuid);
  }

  function end() {
    play += 1;
    asked = false;
    clearStartTimer();
    if (!playing) return;
    playing = null;
    audio.pause();
    // Without this the browser goes on loading the stream.
    audio.removeAttribute('src');
    audio.load();
    card();
  }

  // The stream ended by itself; `broken` when that was not its end.
  function ended(broken) {
    if (!playing) return;
    const { name } = playing.station;
    end();
    state();
    if (broken || navigator.onLine === false) failed(notAnswering(name));
  }

  function makeWay() {
    if (!asked && !playing) return;
    end();
    state();
  }

  function state() {
    const station = playing && { ...playing.station, favourite: isFavourite(playing.station.stationUuid) };
    reply({ kind: 'state', station, playing: Boolean(station) });
  }

  // ----- the now playing card and the media keys

  function pause() {
    if (!playing) return;
    clearStartTimer();
    audio.pause();
    card();
  }

  function resume() {
    if (!playing || !audio.paused) return;
    ctx.emit('sound', { owner: 'radio' });
    // Loaded again: a paused live stream would go on from old sound.
    begin(audio, playing.station, play);
    card();
  }

  let shown = 'null';
  function card() {
    const now = playing && {
      source: 'Tenfoot',
      title: playing.station.name,
      playing: !audio.paused,
      canPlayPause: true,
      canStop: true,
      canSeek: false,
    };
    if (JSON.stringify(now) === shown) return;
    shown = JSON.stringify(now);
    mediaSession(now);
    ctx.emit('playing', now);
  }

  function mediaSession(now) {
    const session = navigator.mediaSession;
    if (!session) return;
    const handlers = { play: resume, pause, stop: makeWay };
    for (const [name, run] of Object.entries(handlers)) {
      try {
        session.setActionHandler(name, now ? run : null);
      } catch { /* a key this browser does not know */ }
    }
    session.metadata = now && page.MediaMetadata ? new page.MediaMetadata({ title: now.title, artist: 'Radio' }) : null;
    session.playbackState = now ? (now.playing ? 'playing' : 'paused') : 'none';
  }

  // ----- the requests

  async function search(message) {
    const number = ++searches;
    const clean = (value) => (value ?? '').trim();
    const wanted = { query: clean(message.query), country: clean(message.country), tag: clean(message.tag) };
    const all = !wanted.query && !wanted.country && !wanted.tag;
    let list = [];
    let problem = null;
    try {
      list = await ask(searchPath(wanted), playable);
    } catch (why) {
      problem = why.message;
    }
    if (number !== searches) return;
    const own = favourites();
    let stations = list.map((s) => ({ ...s, favourite: own.some((f) => f.stationUuid === s.stationUuid) }));
    if (all) stations = [...own.map((s) => ({ ...s, favourite: true })), ...stations.filter((s) => !s.favourite)];
    if (!problem || stations.length) {
      found = stations;
      reply({ kind: 'results', stations });
    }
    if (problem) failed(problem);
  }

  function playStation(uuid) {
    const number = ++play;
    const station = known(uuid);
    // No waiting here: the browser only starts sound inside the key press.
    if (station) return start(number, station);
    asked = true;
    return lookUp(uuid).then(
      (looked) => number === play && start(number, looked),
      (why) => {
        if (number !== play) return;
        asked = false;
        failed(why.message);
      },
    );
  }

  // Tells the directory the station is played, as it asks. Stations move, so a
  // favorite's saved address is looked up again.
  async function count(uuid) {
    if (!isStationId(uuid)) return;
    try {
      await ask(`/json/url/${uuid}`, () => true);
      if (!isFavourite(uuid)) return;
      const fresh = { ...(await lookUp(uuid)), favourite: true };
      const file = load();
      const at = file.favourites.findIndex((s) => s.stationUuid === uuid);
      if (at < 0 || !canPlay(fresh.urlResolved) || JSON.stringify(file.favourites[at]) === JSON.stringify(fresh)) return;
      file.favourites[at] = fresh;
      store.files.write(FILE, JSON.stringify(file, null, 2));
    } catch { /* nobody asked for this */ }
  }

  function favourite(uuid, on) {
    if (!on) return editFavourites((list) => list.filter((s) => s.stationUuid !== uuid));
    const station = known(uuid);
    if (station) return add(station);
    return lookUp(uuid).then(add, (why) => failed(why.message));
  }

  ctx.on('sound', (sound) => {
    if (sound?.owner !== 'radio') makeWay();
  });
  ctx.on('launch', makeWay);
  ctx.on('mediaControl', ({ action }) => {
    if (!playing) return;
    if (action === 'stop') makeWay();
    else if (action === 'pause' || (action === 'playPause' && !audio.paused)) pause();
    else if (action === 'play' || action === 'playPause') resume();
  });

  return {
    handles: ['radio'],
    handle(message) {
      switch (message.action) {
        case 'search': return search(message);
        case 'play': return playStation(message.stationUuid);
        case 'stop':
          end();
          return state();
        case 'favourite': return favourite(message.stationUuid, message.on);
      }
    },
    stop: end,
  };
}
