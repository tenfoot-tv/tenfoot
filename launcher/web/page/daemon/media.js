// The person's own films, music and pictures. Nothing is uploaded: the browser
// hands over files the person chose, and they play in this page.
//
// Paths: `/files/<chosen folder>/...`. `/This device/Folder` and `/This device/Files` open the
// browser's own picker.
// `icons {action: browse}` is answered here too, as it lists these folders; the
// other `icons` actions are settings.js's.

const VIDEO = 'mp4 m4v mkv webm avi mov wmv mpg mpeg m2v ts m2ts mts vob flv 3gp ogv divx asf f4v'.split(' ');
const MUSIC = 'mp3 flac m4a m4b aac ogg oga opus wav wma aif aiff ape wv mka'.split(' ');
const PICTURE = 'jpg jpeg png webp bmp'.split(' ');
const MAX_ENTRIES = 400;
const CONFIG = '/config/config.json';
const VIDEO_APP = '@video';
const SKIP = 10;
const CONTROLS_MS = 3000;
const NOT_MEDIA = "Tenfoot can't open this kind of file. It plays videos and music, and shows pictures.";
const FILE_GONE = 'That file is not there any more. Choose its folder again.';
const NOT_HERE = 'That folder could not be opened. Choose it again.';
const PICKED = 'Chosen files';

export function mediaKind(name) {
  const type = name.includes('.') ? name.split('.').pop().toLowerCase() : '';
  if (VIDEO.includes(type)) return 'video';
  if (MUSIC.includes(type)) return 'music';
  return PICTURE.includes(type) ? 'picture' : null;
}

const byName = new Intl.Collator('en', { numeric: true, sensitivity: 'base' });
const nameOf = (path) => path.slice(path.lastIndexOf('/') + 1);
const folderOf = (path) => path.slice(0, path.lastIndexOf('/'));
const titleOf = (path) => nameOf(path).replace(/\.[^.]+$/, '');
const clock = (seconds) => {
  const s = Math.floor(seconds || 0);
  const two = (n) => String(n).padStart(2, '0');
  const hours = Math.floor(s / 3600);
  return `${hours ? `${hours}:${two(Math.floor(s / 60) % 60)}` : Math.floor(s / 60)}:${two(s % 60)}`;
};

export function create(ctx) {
  const { env, store } = ctx;
  const { window, document } = env;
  const roots = new Map(); // name -> folder handle, or Map of files
  let song = null; // { path, url, list }
  let film = null; // { path, url, video, saved }
  let picture = null; // { path, url, list, img }
  let audio = null;
  let radio = null;
  let telling = false;
  let opened = 0;
  let pictured = 0;
  const browsed = [0, 0]; // the places, and a folder: a screen may wait for one of each
  let viewer = null;
  let hide;
  let woke = false;
  let musicFolder = null;

  const files = (reply) => ctx.send({ type: 'files', reply });
  const failed = (path, message) => files({ kind: 'failed', path, message });
  const icons = (reply) => ctx.send({ type: 'icons', reply });

  // ----- folders kept for the next visit --------------------------------------------

  function database() {
    return new Promise((resolve, reject) => {
      const ask = window.indexedDB.open('tenfoot-files', 1);
      ask.onupgradeneeded = () => ask.result.createObjectStore('folders');
      ask.onsuccess = () => resolve(ask.result);
      ask.onerror = () => reject(ask.error);
    });
  }

  async function keep(name, handle) {
    if (!window.indexedDB) return;
    try {
      (await database()).transaction('folders', 'readwrite').objectStore('folders').put(handle, name);
    } catch {
      // A private window keeps nothing; the folder still works on this visit.
    }
  }

  async function recall() {
    if (!window.indexedDB) return;
    try {
      const ask = (await database()).transaction('folders').objectStore('folders').openCursor();
      await new Promise((resolve, reject) => {
        ask.onerror = reject;
        ask.onsuccess = () => {
          const at = ask.result;
          if (!at) return resolve();
          if (!roots.has(at.key)) roots.set(at.key, at.value);
          at.continue();
        };
      });
    } catch {
      // As above.
    }
  }
  const recalled = recall();

  // ----- choosing and listing -------------------------------------------------------

  // Called straight from the key press: nothing may be awaited before the picker.
  async function pickFolder() {
    if (!window.showDirectoryPicker) return pickFiles(true);
    const handle = await window.showDirectoryPicker({ mode: 'read' });
    let name = handle.name || 'Folder';
    for (let n = 2; roots.has(name); n++) {
      if (await roots.get(name).isSameEntry?.(handle)) break;
      name = `${handle.name} ${n}`;
    }
    roots.set(name, handle);
    keep(name, handle);
    return name;
  }

  function pickFiles(folder) {
    // A refused file input stays silent and would be waited for without end.
    if (env.navigator.userActivation?.isActive === false) {
      return Promise.reject(Object.assign(new Error('no key press'), { name: 'SecurityError' }));
    }
    return new Promise((resolve, reject) => {
      const input = document.createElement('input');
      input.type = 'file';
      input.multiple = true;
      if (folder && 'webkitdirectory' in input) input.webkitdirectory = true;
      else input.accept = 'video/*,audio/*,image/*,.mkv,.flac';
      input.addEventListener('cancel', () => reject(new Error('cancelled')));
      input.addEventListener('change', () => {
        const chosen = [...input.files];
        const name = chosen[0]?.webkitRelativePath?.split('/')[0] || PICKED;
        roots.set(name, new Map(chosen.map((f) => [f.webkitRelativePath?.split('/').slice(1).join('/') || f.name, f])));
        resolve(name);
      });
      input.click();
    });
  }

  const folder = (name, path) => ({ name, path, kind: 'folder' });
  const answerOf = (path, parent, entries) =>
    ({ kind: 'folder', path, parent, entries: entries.slice(0, MAX_ENTRIES), more: entries.length > MAX_ENTRIES });
  const places = () =>
    answerOf(null, null, [...[...roots.keys()].map((name) => folder(name, `/files/${name}`)), folder('On this device', '/This device')]);
  // One step inside a place: some looks open a place as soon as it has the focus,
  // and the browser's picker must wait for OK.
  const choices = (path) =>
    answerOf(path, path === '/This device' ? '' : '/This device', [folder('Choose a folder', '/This device/Folder'), folder('Choose files', '/This device/Files')]);

  function split(path) {
    const [, top, root, ...rest] = path.split('/');
    const place = top === 'files' && roots.get(root);
    if (!place) throw new Error(NOT_HERE);
    return { place, rest };
  }

  async function folderAt({ place, rest }) {
    if (place.queryPermission && (await place.queryPermission({ mode: 'read' })) !== 'granted') {
      if ((await place.requestPermission({ mode: 'read' })) !== 'granted') throw new Error(NOT_HERE);
    }
    let at = place;
    for (const name of rest) at = await at.getDirectoryHandle(name);
    return at;
  }

  /** What a folder holds, folders first, names in the order people count. */
  async function list(path, want) {
    const place = split(path);
    const found = new Map();
    if (place.place instanceof Map) {
      const under = place.rest.map((part) => `${part}/`).join('');
      for (const [name, file] of place.place) {
        if (!name.startsWith(under)) continue;
        const [first, ...deeper] = name.slice(under.length).split('/');
        found.set(first, deeper.length ? { folder: true } : { size: file.size });
      }
    } else {
      for await (const entry of (await folderAt(place)).values()) {
        found.set(entry.name, { folder: entry.kind === 'directory' });
      }
    }
    const folders = [];
    const media = [];
    for (const [name, { folder: isFolder, size }] of found) {
      if (name.startsWith('.') || name.startsWith('$')) continue;
      const kind = isFolder ? 'folder' : mediaKind(name);
      const wanted = want === 'media' || (want === 'picture' && kind === 'picture');
      if (isFolder) folders.push({ name, path: `${path}/${name}`, kind });
      else if (kind && wanted) media.push({ name, path: `${path}/${name}`, kind, ...(size === undefined ? {} : { size }) });
    }
    const order = (a, b) => byName.compare(a.name, b.name);
    return [...folders.sort(order), ...media.sort(order)];
  }

  async function fileAt(path) {
    const { place, rest } = split(path);
    if (place instanceof Map) {
      const file = place.get(rest.join('/'));
      if (!file) throw new Error(FILE_GONE);
      return file;
    }
    const parent = await folderAt({ place, rest: rest.slice(0, -1) });
    return (await parent.getFileHandle(rest.at(-1))).getFile();
  }

  // The interface takes only an answer that carries the path it asked for.
  async function browse({ path, want }) {
    const which = path ? 1 : 0;
    const number = ++browsed[which];
    const answer = (reply) => number === browsed[which] && icons(reply);
    try {
      if (!path) {
        await recalled;
        return answer(places());
      }
      if (path === '/This device') return answer(choices(path));
      let from = path;
      if (path === '/This device/Folder' || path === '/This device/Files') {
        try {
          from = `/files/${await (path === '/This device/Folder' ? pickFolder() : pickFiles(false))}`;
        } catch (error) {
          // Closing the picker is an AbortError. Browsers don't count a controller's button as a press.
          const refused = error.name === 'SecurityError' || error.name === 'NotAllowedError';
          if (refused && ctx.lastInput === 'pad') ctx.limit('controllerPress');
          return answer(choices(path));
        }
      }
      const parent = from !== path ? '/This device' : path.split('/').length > 3 ? folderOf(path) : '';
      answer(answerOf(path, parent, await list(from, want)));
    } catch {
      answer({ kind: 'failed', appId: null, message: NOT_HERE });
    }
  }

  const alike = async (path, kind) =>
    (await list(folderOf(path), 'media').catch(() => [])).filter((e) => e.kind === kind).map((e) => e.path);
  const beside = (now, step) => now.list[now.list.indexOf(now.path) + step];

  // ----- what plays -----------------------------------------------------------------

  function session() {
    const now = film ?? song;
    if (!now) return radio;
    const player = film ? film.video : audio;
    const out = {
      source: 'Tenfoot',
      title: titleOf(now.path),
      playing: !player.paused,
      canPlayPause: true,
      canStop: true,
      canSeek: Number.isFinite(player.duration),
      canNext: Boolean(song && !film && beside(song, 1)),
      canPrevious: Boolean(song && !film && beside(song, -1)),
      positionMs: Math.round(player.currentTime * 1000),
      positionAt: Math.round(env.now()),
    };
    if (out.canSeek) out.durationMs = Math.round(player.duration * 1000);
    return out;
  }

  function tell() {
    const now = session();
    ctx.send({ type: 'nowPlaying', session: now });
    if (now === radio && now) return;
    telling = true;
    ctx.emit('playing', now);
    telling = false;
  }

  function release(player, url) {
    player.pause();
    player.removeAttribute('src');
    player.load();
    window.URL.revokeObjectURL(url);
  }

  function songEnd(say = true) {
    if (!song) return;
    const { url } = song;
    song = null;
    release(audio, url);
    if (say) {
      files({ kind: 'playing', path: null });
      tell();
    }
  }

  function songPlayer() {
    if (audio) return audio;
    audio = document.createElement('audio');
    for (const event of ['play', 'pause', 'seeked', 'loadedmetadata']) audio.addEventListener(event, () => song && tell());
    audio.addEventListener('ended', () => song && !songStep(1) && songEnd());
    audio.addEventListener('error', () => {
      if (!song) return;
      const { path } = song;
      songEnd();
      cannotPlay(path);
    });
    return audio;
  }

  function songStart(path, file, songs) {
    filmEnd();
    songEnd(false);
    ctx.emit('sound', { owner: 'song' });
    const player = songPlayer();
    ctx.emit('songElement', player);
    song = { path, url: window.URL.createObjectURL(file), list: songs };
    player.src = song.url;
    files({ kind: 'playing', path });
    player.play().catch(() => song && tell());
  }

  function songStep(step) {
    const path = song && beside(song, step);
    if (path) open(path, 0);
    return Boolean(path);
  }

  function cannotPlay(path) {
    ctx.limit('notPlayable', { name: nameOf(path) });
  }

  async function open(path, start) {
    const number = ++opened;
    const kind = mediaKind(nameOf(path));
    if (kind !== 'video' && kind !== 'music') return failed(path, kind ? 'Pictures open inside Tenfoot.' : NOT_MEDIA);
    try {
      const file = await fileAt(path);
      const songs = kind === 'music' ? await alike(path, 'music') : [];
      if (number !== opened) return;
      if (kind === 'music') songStart(path, file, songs);
      else filmStart(path, file, start);
    } catch {
      if (number === opened) failed(path, FILE_GONE);
    }
  }

  // ----- the screen over the canvas ---------------------------------------------------

  function element(tag, className, parent) {
    const e = document.createElement(tag);
    e.className = className;
    parent?.append(e);
    return e;
  }

  function button(label, press, parent) {
    const b = element('button', 'viewer-button', parent);
    b.type = 'button';
    b.textContent = label;
    b.addEventListener('click', press);
    return b;
  }

  function viewerOpen(label, close) {
    const root = element('div', 'viewer');
    root.setAttribute('role', 'dialog');
    root.setAttribute('aria-modal', 'true');
    root.setAttribute('aria-label', label);
    root.tabIndex = -1;
    // The page behind must not take focus or be read out meanwhile.
    const host = document.fullscreenElement ?? document.body;
    const behind = [...host.children].filter((e) => !e.inert);
    for (const e of behind) e.inert = true;
    viewer = { root, behind, close, before: document.activeElement };
    host.append(root);
    root.addEventListener('pointerdown', () => {
      woke = root.dataset.quiet === 'true';
      wake();
    });
    // The tap that brings the buttons back must not press the one that appears under it.
    root.addEventListener('click', (event) => {
      if (!woke) return;
      woke = false;
      event.preventDefault();
      event.stopPropagation();
    }, true);
    root.addEventListener('pointermove', wake);
    root.addEventListener('focusin', wake);
    ctx.emit('viewer', true);
    return root;
  }

  function viewerClose() {
    const { root, behind, before } = viewer;
    viewer = null;
    window.clearTimeout(hide);
    for (const e of behind) e.inert = false;
    root.remove();
    before?.focus?.();
    ctx.emit('viewer', false);
  }

  function wake() {
    if (!viewer) return;
    viewer.root.dataset.quiet = 'false';
    window.clearTimeout(hide);
    hide = window.setTimeout(() => {
      if (viewer && !film?.video.paused) viewer.root.dataset.quiet = 'true';
    }, CONTROLS_MS);
  }

  // ----- a film ----------------------------------------------------------------------

  const filmPlaces = () => store.get('filmPlaces') ?? {};

  function remember() {
    const { currentTime, duration } = film.video;
    const all = filmPlaces();
    // The first moments and the closing titles are nothing to come back to.
    if (currentTime < 5 || currentTime > duration * 0.95) delete all[film.path];
    else all[film.path] = Math.floor(currentTime);
    store.set('filmPlaces', all);
  }

  function filmStart(path, file, start) {
    songEnd();
    filmEnd();
    if (picture) pictureEnd();
    ctx.emit('sound', { owner: 'video' });
    const root = viewerOpen(titleOf(path), filmEnd);
    const video = element('video', 'viewer-media', root);
    video.playsInline = true;
    const bar = element('div', 'viewer-bar', root);
    const title = element('p', 'viewer-title', bar);
    title.textContent = titleOf(path);
    const line = element('div', 'viewer-line', bar);
    line.setAttribute('aria-hidden', 'true');
    const done = element('div', 'viewer-done', line);
    const row = element('div', 'viewer-row', bar);
    button('Back 10 seconds', () => skip(-SKIP), row);
    const pause = button('Pause', toggle, row);
    button('Forward 10 seconds', () => skip(SKIP), row);
    button('Close', filmEnd, row);
    const time = element('span', 'viewer-time', row);

    film = { path, video, url: window.URL.createObjectURL(file), saved: 0 };
    const mine = film;
    const on = (event, then) => video.addEventListener(event, () => film === mine && then());
    const draw = () => {
      time.textContent = `${clock(video.currentTime)} / ${clock(video.duration)}`;
      done.style.transform = `scaleX(${video.duration > 0 ? video.currentTime / video.duration : 0})`;
    };
    on('loadedmetadata', () => {
      if (start > 0 && start < video.duration) video.currentTime = start;
      draw();
      tell();
    });
    on('timeupdate', () => {
      draw();
      if (Math.abs(video.currentTime - film.saved) < 5) return;
      film.saved = video.currentTime;
      remember();
    });
    for (const event of ['play', 'pause']) {
      on(event, () => {
        pause.textContent = video.paused ? 'Play' : 'Pause';
        wake();
        tell();
      });
    }
    on('seeked', tell);
    on('ended', filmEnd);
    on('error', () => {
      filmEnd();
      cannotPlay(path);
    });
    video.src = film.url;
    pause.focus();
    files({ kind: 'playing', path: null });
    ctx.send({ type: 'state', state: { name: 'app', appIds: [VIDEO_APP] } });
    wake();
    video.play().catch(() => film === mine && tell());
  }

  function filmEnd() {
    if (!film) return;
    if (film.video.duration > 0) remember();
    const { video, url } = film;
    film = null;
    release(video, url);
    viewerClose();
    ctx.send({ type: 'state', state: { name: 'home' } });
    tell();
  }

  function seek(seconds) {
    const player = film ? film.video : audio;
    const end = Number.isFinite(player.duration) ? player.duration : seconds;
    player.currentTime = Math.min(Math.max(seconds, 0), end);
  }

  function skip(seconds) {
    seek(film.video.currentTime + seconds);
    wake();
  }

  function toggle() {
    const player = film ? film.video : audio;
    if (player.paused) player.play().catch(() => {});
    else player.pause();
  }

  // ----- a picture --------------------------------------------------------------------

  async function pictureRequest({ path, width, height }) {
    const number = ++pictured;
    try {
      if (mediaKind(nameOf(path)) !== 'picture') return failed(path, NOT_MEDIA);
      const file = await fileAt(path);
      if (number !== pictured) return;
      // The size asked for is in the screen's own pixels; a preview is far narrower than the page.
      const across = window.innerWidth * (window.devicePixelRatio || 1);
      if (width >= across * 0.9) await pictureShow(path, file, number);
      const bytes = await shrink(file, width, height);
      if (number !== pictured) return;
      // readFile in app.js answers with these bytes when the interface asks for `name`.
      const name = `/config/cache/pictures/${number}.jpg`;
      if (bytes) ctx.emit('filePicture', { path: name, bytes });
      files({ kind: 'picture', path, file: bytes ? name : '' });
    } catch {
      if (number === pictured) failed(path, FILE_GONE);
    }
  }

  async function shrink(file, width, height) {
    if (!window.createImageBitmap) return null;
    const image = await window.createImageBitmap(file);
    const scale = Math.min(1, width / image.width, height / image.height);
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(image.width * scale));
    canvas.height = Math.max(1, Math.round(image.height * scale));
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    image.close();
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.9));
    return blob && new Uint8Array(await blob.arrayBuffer());
  }

  async function pictureShow(path, file, number) {
    const pictures = await alike(path, 'picture');
    if (number !== pictured || film) return;
    if (!picture) {
      const root = viewerOpen('Picture', pictureBack);
      picture = { img: element('img', 'viewer-media', root), url: null };
      const bar = element('div', 'viewer-bar', root);
      picture.title = element('p', 'viewer-title', bar);
      picture.title.setAttribute('role', 'status');
      const row = element('div', 'viewer-row', bar);
      button('Previous', () => pictureStep(-1), row);
      button('Next', () => pictureStep(1), row);
      button('Close', pictureBack, row);
      root.focus();
    }
    if (picture.url) window.URL.revokeObjectURL(picture.url);
    Object.assign(picture, { path, list: pictures, url: window.URL.createObjectURL(file) });
    picture.img.src = picture.url;
    picture.img.alt = nameOf(path);
    picture.title.textContent = `${nameOf(path)}, ${pictures.indexOf(path) + 1} of ${pictures.length}`;
    wake();
  }

  async function pictureStep(step) {
    const path = beside(picture, step);
    wake();
    if (!path) return;
    const number = ++pictured;
    try {
      const file = await fileAt(path);
      if (picture) await pictureShow(path, file, number);
    } catch {
      if (number === pictured) failed(path, FILE_GONE);
    }
  }

  function pictureEnd() {
    if (!picture) return;
    pictured++;
    window.URL.revokeObjectURL(picture.url);
    picture = null;
    viewerClose();
  }

  // The interface has its own picture screen open underneath: Back leaves both.
  function pictureBack() {
    pictureEnd();
    ctx.send({ type: 'input', action: 'back' });
  }

  // ----- keys while a film or picture is open -------------------------------------------

  const KEYS = {
    ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Enter: 'ok', ' ': 'ok',
    Escape: 'back', Backspace: 'back', BrowserBack: 'back', GoBack: 'back', Home: 'back', MediaPlayPause: 'playPause',
  };

  function act(action) {
    if (!viewer) return false;
    woke = false;
    if (action === 'back' || action === 'home') viewer.close();
    else if (action === 'left' || action === 'right') {
      const way = action === 'left' ? -1 : 1;
      if (film) skip(way * SKIP);
      else pictureStep(way);
    } else if (action === 'ok') {
      // The pause button has focus from the start; Tab can reach the others.
      const on = document.activeElement;
      if (on?.className === 'viewer-button' && viewer.root.contains(on)) on.click();
      else if (film) toggle();
      wake();
    } else if (film && action === 'playPause') toggle();
    else wake();
    return true;
  }

  function key(event) {
    const action = viewer && KEYS[event.key];
    if (!action) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.repeat && (action === 'ok' || action === 'back')) return;
    act(action);
  }
  window.addEventListener('keydown', key, true);

  // ----- messages --------------------------------------------------------------------

  function control(message) {
    if (!film && !song) {
      ctx.emit('mediaControl', message);
      if (message.action === 'stop') ctx.emit('sound', { owner: 'none' });
      return;
    }
    const player = film ? film.video : audio;
    switch (message.action) {
      case 'playPause': return toggle();
      case 'play': return void player.play().catch(() => {});
      case 'pause': return player.pause();
      case 'next': return void (song && songStep(1));
      case 'previous': return void (song && songStep(-1));
      case 'seek': return seek(message.ms / 1000);
      case 'stop': return film ? filmEnd() : songEnd();
    }
  }

  /** config.json as an object; null when it is there and can't be read, and must then stay as it is. */
  function config() {
    try {
      const all = JSON.parse(store.files.read(CONFIG) ?? '{}');
      return all && typeof all === 'object' && !Array.isArray(all) ? all : null;
    } catch {
      return null;
    }
  }
  const settings = () => files({ kind: 'settings', musicFolder: config()?.musicFolder ?? musicFolder });

  function saveMusicFolder(path) {
    musicFolder = path;
    const all = config();
    if (all) store.files.write(CONFIG, JSON.stringify({ ...all, musicFolder }, null, 2));
  }

  function filesRequest(message) {
    switch (message.action) {
      case 'open': return void open(message.path, 0);
      case 'stop':
        opened++;
        return song ? songEnd() : files({ kind: 'playing', path: null });
      case 'picture': return void pictureRequest(message);
      case 'musicFolder':
        if (message.path) saveMusicFolder(message.path);
        return settings();
    }
  }

  ctx.on('viewerAction', act);
  // settings.js, for a background or a tile's picture. The answer is a promise: a File, or null when it is gone.
  ctx.on('chosenFile', ({ path, answer }) => answer(fileAt(path).catch(() => null)));
  ctx.on('home', () => {
    filmEnd();
    pictureEnd();
  });
  function quiet() {
    opened++;
    songEnd();
    filmEnd();
    pictureEnd();
  }
  ctx.on('launch', quiet);
  ctx.on('sound', ({ owner }) => owner === 'song' || owner === 'video' || quiet());
  ctx.on('playing', (now) => {
    if (telling) return;
    radio = now;
    if (!film && !song) ctx.send({ type: 'nowPlaying', session: radio });
  });

  return {
    handles: ['ready', 'icons', 'files', 'media', 'filmPosition', 'resumeFilm'],
    handle(message) {
      switch (message.type) {
        case 'ready':
          settings();
          return void (song && files({ kind: 'playing', path: song.path }));
        case 'icons': return void (message.request?.action === 'browse' && browse(message.request));
        case 'files': return filesRequest(message);
        case 'media': return control(message);
        case 'filmPosition':
          return ctx.send({ type: 'filmPosition', path: message.path, seconds: filmPlaces()[message.path] ?? 0 });
        case 'resumeFilm': return void open(message.path, message.seconds);
      }
    },
    stop() {
      filmEnd();
      pictureEnd();
      songEnd();
      window.removeEventListener('keydown', key, true);
    },
  };
}
