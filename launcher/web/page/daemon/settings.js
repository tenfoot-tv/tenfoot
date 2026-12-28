// The settings: the files of the config folder and the messages that change them, with the desktop's rules and words
// (crates/launcherd/src/registry.rs, supervisor/requests.rs; crates/core/src/config.rs, buttons.rs, skin.rs, theme/, backup.rs).

import { CONFIG, INPUT, SHELLS, SKINS, writeDefaults } from './defaults.js';
import { drawLogo, logoFor, symbolFor, pngUrl, readSiteIcons, siteIconFor } from './logos.js';
import { countries, placeFromWire, placesInCountry } from './weather.js';

const DEFAULT_SHELL = 'living-room';
const TEXT_SCALES = [0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2];
const BUILT_IN_SCREENS = ['files', 'games'];
const CODES = 'theme-codes/';
const PARTS = ['config.json', 'rows.json', 'input.json', 'apps', 'skins', 'themes', 'icons', 'wallpapers'];
const BACKUP_LIMIT = 256 * 1024 * 1024;

const fail = (message) => { throw new Error(message); };
const said = (error) => (typeof error === 'string' ? error : error?.message ?? String(error));
const length = (text) => [...String(text ?? '').trim()].length;
const validId = (id) => typeof id === 'string' && /^(?!-)[a-z0-9-]{1,40}(?<!-)$/.test(id);
const widgetId = (id) => typeof id === 'string' && /^[a-z0-9-]{1,40}$/.test(id);
const slug = (text, empty) => String(text).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-/, '').slice(0, 40).replace(/-+$/, '') || empty;
const findShell = (id) => SHELLS.find((s) => s.id === id);
const lookOf = (shell) => structuredClone(SKINS[shell] ?? SKINS[DEFAULT_SHELL]);

// ----- apps and rows -----

function checkApp(app) {
  const p = [];
  if (app.schema > 1) p.push(`this app file was written by a newer launcher (schema ${app.schema})`);
  if (!validId(app.id)) p.push(`app ID "${app.id}" may use only a-z, 0-9 and -, up to 40 characters`);
  if (length(app.name) < 1 || length(app.name) > 40) p.push('the name must have 1 to 40 characters');
  const l = app.launch ?? {};
  if (l.kind === 'website' && !/^https?:\/\//.test(l.url ?? '') && !(l.url === '' && l.installedAppId)) {
    p.push('a website address must start with https:// or http://');
  } else if (l.kind === 'program' && !l.command?.trim()) p.push('a program needs a command');
  else if (l.kind === 'shortcut' && !/\.(lnk|url)$/i.test(l.path ?? '')) p.push('a shortcut must be a .lnk or .url file');
  else if (l.kind === 'builtIn' && !BUILT_IN_SCREENS.includes(l.screen)) p.push(`Tenfoot has no screen called "${l.screen}"`);
  else if (l.kind === 'storeApp' && !l.appUserModelId?.includes('!')) p.push('a Store app ID looks like Publisher.App_hash!App');
  if (p.length) fail(p.join('; '));
}

function checkRows(file) {
  const p = [];
  const seen = new Set();
  for (const row of file.rows) {
    if (!validId(row.id)) p.push(`row ID "${row.id}" is not valid`);
    if (seen.has(row.id)) p.push(`row ID "${row.id}" is used twice`);
    seen.add(row.id);
    if (length(row.title) < 1 || length(row.title) > 40) p.push(`row "${row.id}" needs a title of 1 to 40 characters`);
  }
  if (p.length) fail(`rows.json would not be valid: ${p.join('; ')}`);
}

function rowAt(file, id) {
  const at = file.rows.findIndex((r) => r.id === id);
  return at < 0 ? fail(`there is no row called ${id}`) : at;
}

function addRow(file, title) {
  title = String(title).trim();
  if (length(title) < 1 || length(title) > 40) fail('a row needs a title of 1 to 40 characters');
  const base = slug(title, 'row');
  let id = base;
  for (let n = 2; file.rows.some((r) => r.id === id); n++) id = `${base.slice(0, 39 - String(n).length).replace(/-+$/, '')}-${n}`;
  file.rows.push({ id, title, apps: [] });
  return id;
}

function moveApp(file, app, rowId, index) {
  const to = rowAt(file, rowId);
  if (!file.rows.some((r) => r.apps.includes(app))) fail(`there is no tile called ${app} on the home screen`);
  for (const row of file.rows) row.apps = row.apps.filter((a) => a !== app);
  file.rows[to].apps.splice(index ?? Infinity, 0, app);
}

/** The next place from `at` that `ok` accepts, or -1. */
function nextShown(list, at, by, ok) {
  const step = by < 0 ? -1 : 1;
  for (let i = at + step; i >= 0 && i < list.length; i += step) if (ok(list[i])) return i;
  return -1;
}

const swap = (list, a, b) => { [list[a], list[b]] = [list[b], list[a]]; };

// ----- looks -----

const HEX = /^#([0-9a-f]{6}|[0-9a-f]{8})$/i;
const COLOR_ROLES = ['background', 'surface', 'surfaceStrong', 'text', 'textMuted', 'accent', 'onAccent', 'focus', 'focusInner', 'scrim', 'warning'];

function skinProblems(skin) {
  const p = [];
  const between = (v, lo, hi) => typeof v === 'number' && v >= lo && v <= hi;
  const shell = findShell(skin.shell);
  if (!shell) p.push(`this launcher has no look called "${skin.shell}"`);
  if (skin.version !== 1) p.push(`this skin is version ${skin.version}; this launcher reads version 1`);
  if (length(skin.name) < 1 || length(skin.name) > 40) p.push('the skin name must have 1 to 40 characters');
  for (const role of COLOR_ROLES) if (!HEX.test(skin.colors?.[role] ?? '')) p.push(`"${skin.colors?.[role]}" is not a #rrggbb color`);
  for (const font of ['body', 'display']) {
    if (!/^[A-Za-z0-9 -]{1,40}$/.test(skin.fonts?.[font] ?? '')) p.push(`the ${font} font name "${skin.fonts?.[font]}" is not allowed`);
  }
  for (const r of ['tile', 'card', 'dock']) if (!between(skin.radii?.[r], 0, 4)) p.push(`the ${r} corner radius must be 0 to 4 rem`);
  const ref = skin.wallpaper?.ref ?? '';
  if (ref !== 'none' && !(/^(bundled|pack|user):[^/\\:][^\\:]{0,119}$/.test(ref) && !ref.includes('..'))) {
    p.push(`wallpaper "${ref}" must be none, bundled:<id>, pack:<file> or user:<file>`);
  }
  if (!between(skin.motion?.focusMs, 0, 150)) p.push('focus movement may take at most 150 ms');
  if (!between(skin.motion?.screenMs, 0, 200)) p.push('screen changes may take at most 200 ms');
  if (!between(skin.motion?.focusScale, 1, 1.06)) p.push('the focused tile may grow by at most 6 %');
  for (const [name, value] of Object.entries(skin.shellTokens ?? {})) {
    if (shell && !shell.tokens.includes(name)) p.push(`shell ${skin.shell} has no token called "${name}"`);
    else if (!HEX.test(value) && !/^\d+(\.\d+)?(rem|%|ms)?$/.test(value)) p.push(`token ${name}: "${value}" is not a color or size`);
  }
  return p;
}

const checkSkin = (skin) => {
  const p = skinProblems(skin);
  if (p.length) fail(`This theme cannot be used: ${p.join('; ')}.`);
};

const optionDefault = (o) => (o.choices.some(([v]) => v === o.default) ? o.default : o.choices[0]?.[0] ?? '');
/** Only what the shell offers, without the defaults. */
function keptOptions(shell, options = {}) {
  const allows = (o, v) => o.choices.some(([c]) => c === v) || (o.color && /^#[0-9a-f]{6}$/.test(v));
  return Object.fromEntries(shell.options
    .filter((o) => options[o.id] !== undefined && allows(o, options[o.id]) && options[o.id] !== optionDefault(o))
    .map((o) => [o.id, options[o.id]]));
}

function cleanWidgets(widgets) {
  return Object.fromEntries(Object.entries(widgets).filter(([shell]) => widgetId(shell)).slice(0, 16).map(([shell, list]) => {
    const seen = new Set();
    const kept = list.filter((w) => widgetId(w.widget) && widgetId(w.slot) && !seen.has(w.widget) && seen.add(w.widget));
    return [shell, kept.slice(0, 16).map((w) => ({ widget: w.widget, slot: w.slot, on: w.on ?? true }))];
  }));
}

// ----- buttons -----

const LOCKED = { 38: 'up', 40: 'down', 37: 'left', 39: 'right', 13: 'ok', 27: 'back', 36: 'home' };
const KEYS = {
  ...LOCKED, 32: 'ok', 8: 'back', 166: 'back', 172: 'home', 93: 'menu', 33: 'rowPrev', 34: 'rowNext', 179: 'playPause', 250: 'playPause',
  178: 'stop', 176: 'fastForward', 177: 'rewind', 175: 'volumeUp', 174: 'volumeDown', 173: 'mute', 170: 'voice', '13:10': 'home', '68:3': 'desktop',
};
for (let i = 0; i < 10; i++) KEYS[48 + i] = KEYS[96 + i] = `digit${i}`;
const HID = {
  '12:64': 'menu', '12:65': 'ok', '12:66': 'up', '12:67': 'down', '12:68': 'left', '12:69': 'right', '12:70': 'back', '12:207': 'voice', '65468:13': 'home',
};
const PAD = { a: 'ok', b: 'back', lb: 'rowPrev', rb: 'rowNext', guide: 'home', back: 'back', start: 'menu' };
const PAD_NAMES = {
  a: 'A', b: 'B', x: 'X', y: 'Y', lb: 'left bumper', rb: 'right bumper', ls: 'left stick press', rs: 'right stick press',
  guide: 'middle button', back: 'Back (View)', start: 'Start (Menu)',
};
const ACTION_NAMES = {
  up: 'Up', down: 'Down', left: 'Left', right: 'Right', ok: 'OK', back: 'Back', home: 'Home', desktop: 'Go to the desktop', menu: 'Menu',
  voice: 'Voice', voiceEnd: 'Voice (let go)', rowPrev: 'Previous row', rowNext: 'Next row', playPause: 'Play or pause', stop: 'Stop',
  fastForward: 'Fast forward', rewind: 'Rewind', volumeUp: 'Volume up', volumeDown: 'Volume down', mute: 'Mute',
};
const KEY_NAMES = {
  8: 'Backspace', 9: 'Tab', 13: 'Enter', 27: 'Escape', 32: 'Space', 33: 'Page Up', 34: 'Page Down', 35: 'End', 36: 'Home', 37: 'Left arrow',
  38: 'Up arrow', 39: 'Right arrow', 40: 'Down arrow', 45: 'Insert', 46: 'Delete', 93: 'Menu', 166: 'Browser back', 167: 'Browser forward',
  168: 'Browser refresh', 169: 'Browser stop', 170: 'Search', 171: 'Favourites', 172: 'Browser home', 173: 'Mute', 174: 'Volume down',
  175: 'Volume up', 176: 'Next track', 177: 'Previous track', 178: 'Stop', 179: 'Play/Pause', 180: 'Mail', 181: 'Media', 250: 'Play',
};
const HID_NAMES = {
  '12:64': 'Menu', '12:65': 'OK', '12:66': 'Up', '12:67': 'Down', '12:68': 'Left', '12:69': 'Right', '12:70': 'Back', '12:207': 'Voice',
  '12:545': 'Search', '65468:13': 'Green start',
};

const actionName = (a) => ACTION_NAMES[a] ?? `Number ${a.replace('digit', '')}`;
const modsOf = (b) => (b.ctrl ? 1 : 0) | (b.alt ? 2 : 0) | (b.shift ? 4 : 0) | (b.win ? 8 : 0);
const keyId = (vk, mods) => (mods ? `${vk}:${mods}` : `${vk}`);

function parseButton(text) {
  if (text.startsWith('dpad')) fail('The cross-shaped pad always moves; it cannot be changed.');
  const key = /^key:(0|[1-9]\d*)(?::([1-9]|1[0-5]))?$/.exec(text);
  if (key && +key[1] < 65536) return { type: 'key', vk: +key[1], mods: +(key[2] ?? 0) };
  const hid = /^hid:(0|[1-9]\d*):(0|[1-9]\d*)$/.exec(text);
  if (hid && +hid[1] < 65536 && +hid[2] < 65536) return { type: 'hid', page: +hid[1], usage: +hid[2] };
  if (Object.hasOwn(PAD_NAMES, text)) return { type: 'pad', button: text };
  return fail(`"${text.slice(0, 40)}" is not a button Tenfoot knows.`);
}

function keyName(vk) {
  if (KEY_NAMES[vk]) return KEY_NAMES[vk];
  if ((vk >= 48 && vk <= 57) || (vk >= 65 && vk <= 90)) return String.fromCharCode(vk);
  if (vk >= 96 && vk <= 105) return `Number pad ${vk - 96}`;
  return vk >= 112 && vk <= 135 ? `F${vk - 111}` : `Key ${vk}`;
}

function buttonName(b) {
  if (b.type === 'pad') return `Controller ${PAD_NAMES[b.button]}`;
  if (b.type === 'hid') {
    const known = HID_NAMES[`${b.page}:${b.usage}`];
    return known ? `Remote ${known} button` : `Remote button ${b.page}:${b.usage}`;
  }
  const held = ['Ctrl+', 'Alt+', 'Shift+', 'Windows+'].filter((_, i) => b.mods & (1 << i)).join('');
  return `${held}${keyName(b.vk)} key`;
}

const lockedKey = (vk, mods) => (mods ? undefined : LOCKED[vk]);
const slotOf = (device) => (/^xinput-[0-3]$/.test(device) ? +device.at(-1) : null);
const isPad = (device) => device === 'xinput' || slotOf(device) !== null;
const samePad = (b, button, slot) => b.button === button && (b.slot ?? null) === slot;
const lastOf = (list, fits) => list.filter(fits).at(-1);
const padAt = (file, button, slot) => {
  const entry = (slot !== null && lastOf(file.gamepad, (b) => samePad(b, button, slot))) || lastOf(file.gamepad, (b) => samePad(b, button, null));
  return entry ? entry.action : PAD[button] ?? null;
};
const padLacks = (file, slot, action) => !Object.keys(PAD_NAMES).some((b) => padAt(file, b, slot) === action);

function jobOf(file, device, b) {
  if (device === 'keyboard' && b.type === 'key') {
    const own = lastOf(file.keyboard, (k) => k.vk === b.vk && modsOf(k) === b.mods);
    return own ? own.action : KEYS[keyId(b.vk, b.mods)] ?? null;
  }
  if (device === 'keyboard' && b.type === 'hid') {
    const own = lastOf(file.hid, (h) => h.page === b.page && h.usage === b.usage);
    return own ? own.action : HID[`${b.page}:${b.usage}`] ?? null;
  }
  if (b.type !== 'pad' || !isPad(device)) return null;
  const slot = slotOf(device);
  // A file edited by hand never leaves a controller without OK and Back.
  if (slot !== null && b.button === 'a' && padLacks(file, slot, 'ok')) return 'ok';
  if (slot !== null && b.button === 'b' && padLacks(file, slot, 'back')) return 'back';
  return padAt(file, b.button, slot);
}

/** `input.json` with one button changed, or throws the sentence that says why not. */
function assign(file, device, text, action) {
  const b = parseButton(text);
  const name = buttonName(b);
  if (device === 'keyboard' && b.type === 'key' && lockedKey(b.vk, b.mods)) {
    fail(`The ${name} always means ${actionName(lockedKey(b.vk, b.mods))}, so there is always a way to move, choose and go back.`);
  }
  const now = jobOf(file, device, b);
  if (now === action) return file;
  if (now === 'home') fail(`The ${name} is a Home button. Home buttons always go home.`);
  if (action === 'voiceEnd') fail('Voice (let go) comes by itself from the voice button.');
  const next = structuredClone(file);
  if (b.type === 'key' && device === 'keyboard') {
    next.keyboard = next.keyboard.filter((k) => !(k.vk === b.vk && modsOf(k) === b.mods));
    if ((KEYS[keyId(b.vk, b.mods)] ?? null) !== action) {
      next.keyboard.push({ vk: b.vk, ctrl: !!(b.mods & 1), alt: !!(b.mods & 2), shift: !!(b.mods & 4), win: !!(b.mods & 8), action });
    }
  } else if (b.type === 'hid' && device === 'keyboard') {
    next.hid = next.hid.filter((h) => !(h.page === b.page && h.usage === b.usage));
    if ((HID[`${b.page}:${b.usage}`] ?? null) !== action) next.hid.push({ page: b.page, usage: b.usage, action });
  } else if (b.type === 'pad' && isPad(device)) {
    const slot = slotOf(device);
    next.gamepad = next.gamepad.filter((g) => !samePad(g, b.button, slot));
    const usual = slot === null ? PAD[b.button] ?? null : padAt(next, b.button, null);
    if (usual !== action) next.gamepad.push({ button: b.button, ...(slot === null ? {} : { slot }), action });
    for (const need of ['ok', 'back']) {
      if ((slot === null ? [0, 1, 2, 3] : [slot]).some((s) => padLacks(next, s, need))) {
        fail(`That is the controller's last ${actionName(need)} button. Give another button ${actionName(need)} first.`);
      }
    }
  } else fail(`The ${name} is not a button of this device.`);
  return next;
}

function resetButtons(file, device) {
  if (device == null) return { ...file, keyboard: [], hid: [], gamepad: [], voiceMode: 'tap' };
  if (device === 'keyboard') return { ...file, keyboard: [], hid: [] };
  return isPad(device) ? { ...file, gamepad: file.gamepad.filter((b) => (b.slot ?? null) !== slotOf(device)) } : file;
}

const remappedKeys = (file) => [...new Set(file.keyboard.filter((b) => !modsOf(b) && !lockedKey(b.vk, 0)).map((b) => b.vk))].sort((a, b) => a - b);

// ----- the backup: a zip the desktop reads, and the desktop's -----

let crcTable;
function crc32(bytes) {
  crcTable ??= Uint32Array.from({ length: 256 }, (_, n) => {
    for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1;
    return n;
  });
  let c = ~0;
  for (const b of bytes) c = crcTable[(c ^ b) & 255] ^ (c >>> 8);
  return ~c >>> 0;
}

/** `[[name, bytes]]` as a zip without compression. */
export function writeZip(entries) {
  const chunks = [];
  const central = [];
  let at = 0;
  for (const [name, bytes] of entries) {
    const label = new TextEncoder().encode(name);
    // The 26 bytes a local and a central header share, from "version needed" to the extra field's length.
    const common = new DataView(new ArrayBuffer(26));
    common.setUint16(0, 20, true);
    common.setUint16(2, 0x800, true);
    common.setUint16(8, 33, true);
    common.setUint32(10, crc32(bytes), true);
    common.setUint32(14, bytes.length, true);
    common.setUint32(18, bytes.length, true);
    common.setUint16(22, label.length, true);
    const fields = new Uint8Array(common.buffer);
    const tail = new DataView(new ArrayBuffer(14));
    tail.setUint32(10, at, true);
    central.push(Uint8Array.of(80, 75, 1, 2, 20, 0), fields, new Uint8Array(tail.buffer), label);
    chunks.push(Uint8Array.of(80, 75, 3, 4), fields, label, bytes);
    at += 30 + label.length + bytes.length;
  }
  const size = central.reduce((n, c) => n + c.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, entries.length, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, at, true);
  const out = new Uint8Array(at + size + 22);
  let to = 0;
  for (const c of [...chunks, ...central, new Uint8Array(end.buffer)]) { out.set(c, to); to += c.length; }
  return out;
}

const allowedPath = (name) => {
  const pieces = name.split('/');
  return name.length <= 1024 && pieces.length <= 17 && PARTS.includes(pieces[0]) && pieces[0].endsWith('.json') === (pieces.length === 1)
    && pieces.every((p) => p && !/[. ]$/.test(p) && !/[:\\\u0000-\u001f]/.test(p));
};

async function inflate(bytes, limit) {
  const reader = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader();
  const parts = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > limit) { await reader.cancel(); fail('Invalid Tenfoot backup'); }
    parts.push(value);
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}

/** The files of a backup by path; throws for anything that is not one. */
export async function readZip(bytes) {
  const invalid = () => fail('Invalid Tenfoot backup');
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  let end = bytes.length - 22;
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) invalid();
  const count = view.getUint16(end + 10, true);
  if (count > 10000) invalid();
  const files = new Map();
  const names = new Set();
  let left = BACKUP_LIMIT;
  let at = view.getUint32(end + 16, true);
  for (let i = 0; i < count; i++) {
    if (view.getUint32(at, true) !== 0x02014b50 || view.getUint16(at + 8, true) & 1) invalid();
    const [method, crc, packed] = [view.getUint16(at + 10, true), view.getUint32(at + 16, true), view.getUint32(at + 20, true)];
    const nameLength = view.getUint16(at + 28, true);
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength));
    if (!allowedPath(name) || names.has(name.toLowerCase())) invalid();
    names.add(name.toLowerCase());
    const local = view.getUint32(at + 42, true);
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    const raw = bytes.slice(start, start + packed);
    const data = method === 0 ? raw : method === 8 ? await inflate(raw, left) : invalid();
    left -= data.length;
    if (left < 0 || crc32(data) !== crc) invalid();
    files.set(name, data);
    at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  return files;
}

// Pictures sit in the virtual folder as data addresses, because it holds text.
const DATA = /^data:[^,]*;base64,/;
const PICTURE_TYPES = { jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', webp: 'image/webp', svg: 'image/svg+xml', ico: 'image/x-icon' };
function toBytes(text) {
  if (!DATA.test(text)) return new TextEncoder().encode(text);
  return Uint8Array.from(atob(text.slice(text.indexOf(',') + 1)), (c) => c.charCodeAt(0));
}
function toText(path, bytes) {
  const type = PICTURE_TYPES[path.split('.').pop().toLowerCase()];
  if (!type) return new TextDecoder().decode(bytes);
  let raw = '';
  for (let i = 0; i < bytes.length; i += 8192) raw += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return `data:${type};base64,${btoa(raw)}`;
}

// ----- the module -----

const MONOGRAM = ['#1f4e8c', '#7a2e8e', '#922e1a', '#185a42', '#7a420d', '#3b3f9e', '#9c2950', '#285664'];
function monogramColor(id) {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(id)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  return MONOGRAM[h % MONOGRAM.length];
}

export function create(ctx) {
  const { files } = ctx.store;
  const { env } = ctx;
  let busy = false;

  const send = (type, rest) => ctx.send({ type, ...rest });
  const notice = (message) => send('notice', { message });
  const changed = (what) => send('configChanged', { what });
  const parsed = (text) => { try { return { value: JSON.parse(text) }; } catch { return null; } };
  // A file that is there but does not parse is never overwritten: what replaces it lasts for this visit, here.
  const visit = ctx.visitFiles ??= new Map();
  function read(path) {
    const text = files.read(path);
    if (text === null) return null;
    return (parsed(text) ?? parsed(visit.get(path)) ?? fail(`${nameOf(path)} can’t be read`)).value;
  }
  // The store keeps what the browser refuses in memory and says so itself, so a refused write still counts.
  function write(path, value) {
    const text = `${JSON.stringify(value, null, 2)}\n`;
    const there = files.read(path);
    if (there !== null && !parsed(there)) visit.set(path, text);
    else files.write(path, text);
  }
  const nameOf = (path) => path.split('/').pop();

  // Other parts write config.json too: it is read again before every change, and keys this part doesn't know stay.
  function config() {
    let saved = null;
    try { saved = read('config.json'); } catch { /* a damaged file: the defaults */ }
    const c = { ...structuredClone(CONFIG), ...saved };
    if (!findShell(c.activeShell)) Object.assign(c, { activeShell: DEFAULT_SHELL, activeSkin: 'default' });
    return c;
  }
  const put = (change) => { const c = config(); change(c); write('config.json', c); };
  /** Changes config.json; says so, or says why not. */
  function saveConfig(change) {
    try { put(change); } catch { return notice('The settings could not be saved. Reload the page and try again.'); }
    changed('config');
  }

  const app = (id) => (validId(id) && read(`apps/${id}.json`)) || fail(`there is no app called ${id}`);
  const appIds = () => files.list('apps/').filter((p) => p.endsWith('.json')).map((p) => nameOf(p).slice(0, -5));
  const saveApp = (entry) => { checkApp(entry); write(`apps/${entry.id}.json`, entry); };
  const savedRows = () => { try { return read('rows.json'); } catch { return null; } };
  const rows = () => savedRows() ?? { schema: 1, rows: [{ id: 'watch', title: 'Watch', apps: appIds() }] };
  const saveRows = (file) => { checkRows(file); write('rows.json', file); };
  let siteIcons;
  const website = (entry) => entry.launch.kind === 'website' && !entry.launch.profile?.userProfile;

  /** The site's own icon and its color, as the Windows app finds them (build.mjs). A page can't fetch another site's. */
  function siteIcon(entry) {
    siteIcons ??= readSiteIcons(ctx);
    const icon = siteIconFor(entry, siteIcons);
    const file = icon && `site-${icon.file}`;
    if (!icon) return null;
    if (files.read(`icons/${file}`) === null) {
      const picture = ctx.asset(`site-icons/${icon.file}`);
      if (!picture || files.write(`icons/${file}`, pngUrl(picture)) === false) return null;
    }
    return { source: icon.source, file, ...(icon.dominantColor && { dominantColor: icon.dominantColor }) };
  }

  /** What a tile shows until the person picks something: its icon, its logo, a symbol that fits, or its letters. */
  function automatic(entry) {
    const own = siteIcon(entry);
    if (own) return own;
    const keep = (file, content) => (files.read(`icons/${file}`) !== null || (content() && files.write(`icons/${file}`, content()) !== false));
    const logo = logoFor(entry, ctx.logos ?? new Map());
    if (logo && keep(`logo-${logo}.png`, () => drawLogo(env.document, ctx.logos.get(logo)))) {
      return { source: 'bundled', file: `logo-${logo}.png` };
    }
    const symbol = symbolFor(entry);
    const drawing = symbol && ctx.asset?.(`icons/${symbol}.svg`);
    const svg = drawing && new TextDecoder().decode(drawing);
    if (svg && keep(`symbol-${symbol}.svg`, () => svg)) {
      // No color for the whole tile: the tiles with a logo have none either.
      return { source: 'bundled', file: `symbol-${symbol}.svg` };
    }
    return { source: 'monogram', file: '' };
  }
  function fillPictures() {
    for (const id of appIds()) {
      let entry;
      try { entry = app(id); } catch { continue; }
      if (entry.name === 'YouTube in the browser') write(`apps/${id}.json`, entry = { ...entry, name: 'YouTube' }); // its first name here
      // Tiles from before the real icons came along get theirs now.
      const plain = ['bundled', 'monogram'].includes(entry.icon?.resolved?.source) && siteIcon(entry);
      if (!entry.icon?.resolved || plain) write(`apps/${id}.json`, { ...entry, icon: { ...entry.icon, resolved: automatic(entry) } });
    }
  }
  ctx.on('appSaved', fillPictures); // before the interface hears of the new app

  function changeApp(message, failed, change) {
    try {
      const entry = app(message.appId);
      change(entry);
      saveApp(entry);
    } catch (e) { return notice(`${failed}: ${said(e)}.`); }
    changed('apps');
  }
  function changeRows(failed, change) {
    try {
      const file = rows();
      const there = new Set(appIds());
      change(file, (id) => there.has(id));
      saveRows(file);
    } catch (e) { return notice(`${failed}: ${said(e)}.`); }
    changed('rows');
  }

  // Looks
  function savedSkin(name) {
    if (!validId(name)) fail(`"${name}" is not a theme name.`);
    const skin = read(`skins/${name}.json`) ?? fail(`There is no saved theme called "${name}".`);
    checkSkin(skin);
    return skin;
  }
  const skinFor = (name, shell) => {
    try { const s = savedSkin(name); return s.shell === shell ? s : null; } catch { return null; }
  };
  /** The active look: its skin, and the saved file's name or null for the look's own. */
  function active(c = config()) {
    const skin = c.activeSkin === 'default' ? null : skinFor(c.activeSkin, c.activeShell);
    return { skin: skin ?? lookOf(c.activeShell), name: skin ? c.activeSkin : null };
  }
  function sendSkin() {
    const c = config();
    const { skin, name } = active(c);
    send('skin', { shell: c.activeShell, skin: name ? skin : null, safe: false });
  }
  function sendShells() {
    const c = config();
    const skins = Object.entries(c.shellSkins).map(([shell, name]) => [shell, skinFor(name, shell)]).filter(([, s]) => s);
    send('shellSettings', { options: c.shellOptions, skins: Object.fromEntries(skins) });
  }
  function sendUi() {
    const c = config();
    send('uiSettings', {
      onScreenKeyboard: c.onScreenKeyboard, homeWidgets: c.homeWidgets, codeAsks: c.codeAsks, showNowPlaying: c.showNowPlaying,
      uiSounds: c.uiSounds, screenMode: c.screenMode ?? 'sharedPc',
    });
  }
  const sendDisplay = () => { const { textScale, reduceMotion, lite } = config(); send('display', { textScale, reduceMotion, lite }); };

  function useSkin(name) {
    if (name === 'default') return put((c) => { c.activeSkin = 'default'; delete c.shellSkins[c.activeShell]; });
    const { shell } = savedSkin(name);
    put((c) => { c.shellSkins[shell] = name; c.activeShell = shell; c.activeSkin = name; });
  }
  function useShell(shell) {
    if (!findShell(shell)) fail(`There is no look called "${shell}". Choose one of: ${SHELLS.map((s) => s.id).join(', ')}.`);
    put((c) => {
      c.activeSkin = skinFor(c.shellSkins[shell], shell) ? c.shellSkins[shell] : 'default';
      c.activeShell = shell;
    });
  }
  /** The website links to a home screen as `?home=<id>`. The address is cleaned, so a reload keeps what was chosen since. */
  function openAsked() {
    const { location, history } = ctx.env.window;
    if (!location?.href) return;
    const address = new URL(location.href);
    const home = address.searchParams.get('home');
    if (home === null) return;
    address.searchParams.delete('home');
    history.replaceState(history.state, '', address);
    if (findShell(home) && config().activeShell !== home) useShell(home);
  }
  /** Saves a look under a free name (`own`: over the person's earlier one of that name) and gives the name. */
  function saveSkin(skin, own = false) {
    skin = { ...skin, textScale: 1 };
    checkSkin(skin);
    const base = slug(skin.name, 'theme');
    // A damaged file counts as another look's: the name after it is used.
    const saved = (name) => { try { return read(`skins/${name}.json`); } catch { return {}; } };
    const same = (a) => a?.name === skin.name && a?.shell === skin.shell;
    if (own) {
      for (const name of [config().activeSkin, base]) {
        if (name !== 'default' && validId(name) && same(saved(name))) { write(`skins/${name}.json`, skin); return name; }
      }
    }
    for (let n = 1; n < 1000; n++) {
      const name = n === 1 ? base : `${base.slice(0, 36).replace(/-+$/, '')}-${n}`;
      if (name === 'default') continue;
      const there = saved(name);
      if (there && JSON.stringify(there) !== JSON.stringify(skin)) continue;
      write(`skins/${name}.json`, skin);
      return name;
    }
    return fail('There are too many saved themes with this name.');
  }

  const setOptions = (c, shell, kept) => { if (Object.keys(kept).length) c.shellOptions[shell] = kept; else delete c.shellOptions[shell]; };
  function importCode(code) {
    const result = ctx.native.theme_import(code);
    const found = typeof result === 'string' ? JSON.parse(result) : result;
    const { skin, options = {} } = found.look ?? found;
    useSkin(saveSkin(skin));
    put((c) => setOptions(c, skin.shell, keptOptions(findShell(skin.shell), options)));
    return [`The look “${skin.name}” is in use.`, ...(found.notes ?? [])].join(' ');
  }
  function exportCode() {
    const { skin } = active();
    const options = keptOptions(findShell(skin.shell), config().shellOptions[skin.shell]);
    return ctx.native.theme_export(JSON.stringify(skin), skin.shell, JSON.stringify(options));
  }
  const codeFiles = (saved) => {
    const when = ctx.store.get?.('themeCodeTimes') ?? {};
    const list = files.list(CODES).map(nameOf).sort((a, b) => (when[b] ?? 0) - (when[a] ?? 0));
    send('themeCodeFiles', { folder: CODES.slice(0, -1), files: list.slice(0, 20), ...(saved ? { saved } : {}) });
  };

  async function useWallpaper(path) {
    const chosen = path == null ? null : await smallPicture(await chosenFile(path), 1920, 1080, 'image/jpeg');
    const { skin, name } = active();
    const own = lookOf(skin.shell);
    if (chosen) {
      const file = `picture-${crc32(new TextEncoder().encode(chosen)).toString(16).padStart(8, '0')}.jpg`;
      if (files.write(`wallpapers/${file}`, chosen) === false) fail('The picture could not be kept (this browser has no space left for it).');
      skin.wallpaper = { ref: `user:${file}`, accent: 'auto' };
    } else {
      if (skin.wallpaper.accent === 'auto') Object.assign(skin.colors, { accent: own.colors.accent, onAccent: own.colors.onAccent });
      skin.wallpaper = own.wallpaper;
    }
    if (name && skin.name !== own.name) {
      checkSkin(skin);
      write(`skins/${name}.json`, skin);
      return useSkin(name);
    }
    if (skin.name === own.name) skin.name = `${own.name} (my colors)`.slice(0, 40);
    useSkin(saveSkin(skin));
  }

  const themeActions = {
    set: (m) => useSkin(m.skin),
    reset: () => useSkin('default'),
    save: (m) => useSkin(saveSkin(m.skin, true)),
    shell: (m) => useShell(m.shell),
    import: (m) => importCode(m.code),
    importFile: (m) => importCode(files.read(CODES + nameOf(m.file)) ?? fail(`The file "${m.file}" is not there any more.`)),
    wallpaper: (m) => useWallpaper(m.file),
    resetShell(m) {
      if (!findShell(m.shell)) fail(`There is no look called "${m.shell}".`);
      put((c) => {
        for (const key of ['shellSkins', 'shellOptions', 'homeWidgets']) delete c[key][m.shell];
        if (c.activeShell === m.shell) c.activeSkin = 'default';
      });
    },
  };
  async function theme(m) {
    if (m.action === 'lite') { saveConfig((c) => { c.lite = m.on; }); return sendDisplay(); }
    if (m.action === 'codeFiles') return codeFiles();
    let note;
    try {
      if (m.action === 'export') return send('themeCode', { code: exportCode() });
      if (m.action === 'exportFile') {
        const code = exportCode();
        const file = `${slug(active().skin.name, 'theme')}.txt`;
        if (files.write(CODES + file, `${code}\r\n`) === false) fail('The code could not be saved to a file.');
        ctx.store.set?.('themeCodeTimes', { ...ctx.store.get?.('themeCodeTimes'), [file]: env.now() });
        send('themeCode', { code });
        return codeFiles(file);
      }
      note = await themeActions[m.action]?.(m);
    } catch (e) { return send('themeError', { message: said(e) }); }
    if (m.action === 'shell' || m.action === 'resetShell') changed('config');
    changed('skin');
    sendSkin();
    sendShells();
    if (m.action === 'resetShell') sendUi();
    if (note) notice(note);
  }

  // Buttons
  const buttonsFile = () => {
    try { return { ...structuredClone(INPUT), ...read('input.json') }; } catch { return structuredClone(INPUT); }
  };
  const sendMap = () => send('inputMap', { remappedKeys: remappedKeys(buttonsFile()) });
  function buttons(m) {
    const before = buttonsFile();
    let [file, message] = [before, undefined];
    try {
      if (m.action === 'set') {
        file = assign(before, m.device, m.button, m.to ?? null);
        message = `The ${buttonName(parseButton(m.button))} now does ${m.to ? actionName(m.to) : 'nothing'}.`;
      } else if (m.action === 'reset') {
        file = resetButtons(before, m.device);
        message = 'The buttons work as they came again.';
      } else if (m.action === 'voiceMode') file = { ...before, voiceMode: m.mode };
      else if (m.action === 'holdForHome') file = { ...before, holdForHome: m.on };
      if (file !== before) write('input.json', file);
    } catch (e) { return send('buttons', { file: before, ok: false, message: said(e) }); }
    send('buttons', { file, ok: true, ...(message ? { message } : {}) });
    if (String(remappedKeys(file)) !== String(remappedKeys(before))) sendMap();
  }

  // Files from this device: always asked for inside the key press, before anything is awaited.
  function pickFile(accept) {
    return new Promise((done) => {
      const input = env.document.createElement('input');
      Object.assign(input, { type: 'file', accept });
      input.style.display = 'none';
      const end = () => { input.remove(); done([...input.files ?? []]); };
      input.addEventListener('change', end);
      input.addEventListener('cancel', end);
      env.document.body.append(input);
      input.click();
    });
  }
  // The Media part holds the person's files: it calls `answer` with the File (or a promise of it) at once.
  async function chosenFile(path) {
    let file = null;
    ctx.emit('chosenFile', { path, answer: (f) => { file = f; } });
    return (await file) ?? fail('That picture is not there any more.');
  }
  async function smallPicture(file, width, height, type) {
    let image;
    try { image = await env.window.createImageBitmap(file); } catch { fail('This file is not a picture.'); }
    const scale = Math.min(1, width / image.width, height / image.height);
    const canvas = env.document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(image.width * scale));
    canvas.height = Math.max(1, Math.round(image.height * scale));
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL(type, 0.85);
  }

  async function icons(request) {
    // The Media part answers `browse`: it holds the folders.
    if (request.action === 'browse') return;
    const appId = request.appId ?? null;
    const reply = (kind, rest) => send('icons', { reply: { kind, ...rest } });
    const done = (message) => { reply('done', { appId, message }); changed('apps'); };
    const load = () => (validId(appId) && read(`apps/${appId}.json`)) || fail('That tile could not be found.');
    const dropPicture = (entry) => { if (entry.icon?.custom?.from === 'cached') files.remove(`icons/${entry.icon.custom.file}`); };
    const pictureOf = async (pick) => {
      if (pick.from === 'logo') {
        const logo = ctx.logos?.get(pick.name) ?? fail('There is no app logo by that name.');
        return drawLogo(env.document, logo, pick.ink, pick.plate) ?? fail('This browser could not draw the logo.');
      }
      if (pick.from !== 'file') fail('This picture cannot be used in the browser. Choose one from this device.');
      return smallPicture(await chosenFile(pick.path), 256, 256, 'image/png');
    };
    try {
      if (request.action === 'describe') {
        const entry = load();
        const source = entry.icon?.custom ? 'custom' : entry.icon?.resolved?.source ?? 'monogram';
        reply('tile', {
          appId, source, background: entry.tile?.background ?? { mode: 'auto' },
          autoColors: { background: monogramColor(entry.id), foreground: '#ffffff' },
          ...(website(entry) ? { browser: entry.launch.browser ?? 'auto', browsers: ['auto'], blockAds: entry.launch.blockAds ?? false } : {}),
          ...(entry.launch.kind === 'builtIn' ? {} : { keepOpen: entry.keepOpen ?? false }), onlinePictures: config().onlinePictures,
        });
      } else if (request.action === 'preview') {
        reply('preview', { appId, image: await pictureOf(request.pick), colors: { background: monogramColor(appId), foreground: '#ffffff' } });
      } else if (request.action === 'set') {
        load();
        const { pick } = request;
        let custom = { from: 'bundled', name: pick.name };
        if (pick.from !== 'bundled') {
          const image = await pictureOf(pick);
          custom = { from: 'cached', ...(pick.from === 'logo' ? { themable: true } : {}), file: `${appId}-${crc32(new TextEncoder().encode(image)).toString(16)}.png` };
          if (files.write(`icons/${custom.file}`, image) === false) fail('The picture could not be kept (this browser has no space left for it).');
        }
        const entry = load();
        if (entry.icon?.custom?.file !== custom.file) dropPicture(entry);
        entry.icon = { ...entry.icon, custom };
        saveApp(entry);
        done('The new picture is saved.');
      } else if (request.action === 'reset') {
        const entry = load();
        dropPicture(entry);
        delete entry.icon?.custom;
        saveApp(entry);
        done('The tile uses its automatic picture again.');
      } else if (request.action === 'background') {
        const entry = load();
        entry.tile = { ...entry.tile, background: request.background };
        saveApp(entry);
        done('The tile color is saved.');
      } else if (request.action === 'refresh') {
        done('The automatic pictures are up to date.');
      } else if (request.action === 'allowOnline') {
        saveConfig((c) => { c.onlinePictures = true; });
        reply('done', { appId: null, message: 'Tenfoot can search for pictures online now.' });
      } else if (request.action === 'search') {
        reply('found', { query: request.query.trim(), icons: [], reachable: false });
      }
    } catch (e) { reply('failed', { appId, message: said(e) }); }
  }

  // Setup
  async function adminCode(code) {
    const hex = (bytes) => [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, '0')).join('');
    const { crypto } = env.window;
    const salt = hex(crypto.getRandomValues(new Uint8Array(16)));
    return `sha256:${salt}:${hex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(salt + code)))}`;
  }
  const devices = () => [
    { id: 'keyboard', kind: 'remote', name: 'Remote or keyboard' },
    ...[...env.navigator?.getGamepads?.() ?? []].filter((p) => p && p.index < 4)
      .map((p) => ({ id: `xinput-${p.index}`, kind: 'gamepad', name: `Controller ${p.index + 1}` })),
    { id: 'mouse', kind: 'mouse', name: 'Mouse' },
  ];
  async function setup({ id, request }) {
    const ok = (result = null) => send('setupReply', { id, ok: true, result });
    const no = (message) => send('setupReply', { id, ok: false, message });
    try {
      switch (request.kind) {
        case 'loadProgress': return ok(read('setup.json'));
        case 'saveProgress': write('setup.json', request.progress); return ok();
        case 'setAdminCode': case 'clearAdminCode': {
          if (request.kind === 'setAdminCode' && !/^\d{4}$/.test(request.code)) return no('The code must be four digits.');
          const hash = request.kind === 'setAdminCode' ? await adminCode(request.code) : null;
          put((c) => { c.adminCodeHash = hash; });
          ok();
          return changed('config');
        }
        case 'systemCheck': case 'jellyfinDiscover': return ok([]);
        case 'inputTest': return ok();
        case 'inputDevices': return ok(devices());
        case 'saveInputMap': {
          let file = buttonsFile();
          for (const [action, button] of Object.entries(request.map)) {
            if ((parseButton(button).type === 'pad') !== isPad(request.deviceId)) fail(`"${button}" is not a button of ${request.deviceId}`);
            file = assign(file, isPad(request.deviceId) ? 'xinput' : request.deviceId, button, action);
          }
          write('input.json', file);
          ok();
          return sendMap();
        }
        case 'weatherCountries': return ok(countries());
        case 'weatherPlaces':
          try { return ok(await placesInCountry(request.country, request.name, env.fetch)); } catch (e) {
            return no(`The towns could not be loaded: ${said(e)}.`);
          }
        case 'setWeatherPlace': saveConfig((c) => { c.weather = placeFromWire(request.place); }); return ok();
        case 'tvAccount': return ok({ exists: false });
        case 'setLook':
          useShell(request.shell);
          saveConfig((c) => { c.textScale = TEXT_SCALES.reduce((a, b) => (Math.abs(b - request.textScale) < Math.abs(a - request.textScale) ? b : a)); });
          sendSkin();
          sendDisplay();
          return ok();
        default: return no('This needs the Tenfoot app. A browser can’t do it.');
      }
    } catch (e) { no(said(e)); }
  }

  // Backup
  const live = () => files.list('').filter(allowedPath);
  async function backup() {
    const entries = live().filter((p) => p !== 'config.json').map((p) => [p, toBytes(files.read(p))]);
    const { adminCodeHash: _hash, ...rest } = config();
    entries.unshift(['config.json', new TextEncoder().encode(JSON.stringify(rest))]);
    const { Blob, URL } = env.window;
    const url = URL.createObjectURL(new Blob([writeZip(entries)], { type: 'application/zip' }));
    const link = env.document.createElement('a');
    Object.assign(link, { href: url, download: 'Tenfoot.zip' });
    env.document.body.append(link);
    link.click();
    link.remove();
    env.window.setTimeout(() => URL.revokeObjectURL(url), 60_000);
    return `Saved ${entries.length} files in Tenfoot.zip.`;
  }
  async function unpack(file) {
    if (file.size > BACKUP_LIMIT) fail('Invalid Tenfoot backup');
    const unpacked = await readZip(new Uint8Array(await file.arrayBuffer()));
    const json = (path) => JSON.parse(new TextDecoder().decode(unpacked.get(path)));
    const { schema } = json('config.json');
    if (schema > 1) throw Object.assign(new Error(), { newer: true });
    if (schema !== 1) fail('Invalid Tenfoot backup');
    for (const path of unpacked.keys()) if (/^apps\/[^/]+\.json$/.test(path)) checkApp(json(path));
    if (unpacked.has('rows.json')) checkRows(json('rows.json'));
    return unpacked;
  }
  async function restore() {
    const [file] = await pickFile('.zip,application/zip');
    if (!file) fail('Choose your Tenfoot.zip to bring your setup back.');
    const unpacked = await unpack(file).catch((e) => fail(e.newer
      ? 'This backup needs a newer Tenfoot. Update Tenfoot and try again.' : 'Could not read Tenfoot.zip. Try another backup.'));
    const { shellMode, autolaunch, adminCodeHash, codeAsks, screenInset } = config();
    const old = live().map((p) => [p, files.read(p)]);
    old.forEach(([p]) => files.remove(p));
    if (![...unpacked].every(([p, bytes]) => files.write(p, toText(p, bytes)) !== false)) {
      for (const p of unpacked.keys()) files.remove(p);
      for (const [p, text] of old) files.write(p, text);
      fail('This browser has no space left for this backup.');
    }
    put((c) => Object.assign(c, { shellMode, autolaunch, adminCodeHash, codeAsks, screenInset }));
    return 'Setup restored.';
  }
  async function zip(work, restored) {
    if (busy) return notice('Wait for the current backup to finish.');
    busy = true;
    try {
      send('backupResult', { ok: true, message: await work() });
      if (restored) {
        ['config', 'apps', 'rows', 'skin'].forEach(changed);
        sendDisplay();
        tellAll();
      }
    } catch (e) { send('backupResult', { ok: false, message: said(e) }); } finally { busy = false; }
  }

  function tellAll() {
    sendSkin();
    sendUi();
    send('screenInset', { pixels: Math.min(config().screenInset, 80) });
    sendShells();
    sendMap();
  }

  const on = {
    ready: tellAll,
    theme,
    buttons,
    setup,
    icons: (m) => icons(m.request),
    backup: () => zip(backup),
    restore: () => zip(restore, true),
    shellSettings(m) {
      const shell = findShell(m.shell);
      if (shell) saveConfig((c) => setOptions(c, shell.id, keptOptions(shell, m.options)));
      sendShells();
    },
    uiSettings(m) {
      saveConfig((c) => {
        for (const key of ['onScreenKeyboard', 'codeAsks', 'showNowPlaying', 'uiSounds']) if (m[key] != null) c[key] = m[key];
        if (m.homeWidgets) c.homeWidgets = cleanWidgets({ ...c.homeWidgets, ...m.homeWidgets });
      });
      sendUi();
    },
    screenInset(m) {
      saveConfig((c) => { c.screenInset = Math.min(m.pixels, 80); });
      send('screenInset', { pixels: config().screenInset });
    },
    saveApp({ app: entry }) {
      try {
        checkApp(entry);
        const file = files.read(`apps/${entry.id}.json`) === null ? rows() : null;
        if (file && !file.rows.some((r) => r.apps.includes(entry.id))) {
          if (!file.rows.length) file.rows.push({ id: 'watch', title: 'Watch', apps: [] });
          file.rows[0].apps.push(entry.id);
          checkRows(file);
          saveApp(entry);
          saveRows(file);
        } else saveApp(entry);
      } catch (e) { return notice(`There was a problem saving the app ${entry.name}: ${said(e)}`); }
      changed('apps');
    },
    deleteApp({ appId }) {
      try {
        app(appId);
        const file = rows();
        for (const row of file.rows) row.apps = row.apps.filter((a) => a !== appId);
        saveRows(file);
        files.remove(`apps/${appId}.json`);
      } catch (e) { return notice(`The app was not removed: ${said(e)}`); }
      changed('apps');
    },
    saveRows(m) {
      try { saveRows(m.rows); } catch (e) { return notice(`The rows were not saved: ${said(e)}`); }
      changed('rows');
    },
    renameApp: (m) => changeApp(m, 'The tile was not renamed', (a) => { a.name = m.name.trim(); }),
    setAppBrowser: (m) => changeApp(m, 'The browser was not changed', (a) => {
      if (!website(a)) fail(`${a.name} is not a website with its own browser`);
      a.launch.browser = m.browser;
    }),
    setAppBlockAds: (m) => changeApp(m, 'Ad blocking was not changed', (a) => {
      if (!website(a)) fail(`${a.name} is not a website with its own browser`);
      a.launch.blockAds = m.block;
    }),
    setAppKeepOpen: (m) => changeApp(m, 'The tile was not changed', (a) => {
      if (a.launch.kind === 'builtIn') fail(`${a.name} is part of Tenfoot`);
      a.keepOpen = m.on;
      if (!m.on) delete a.startHidden;
    }),
    renameRow: (m) => changeRows('The row was not renamed', (f) => { f.rows[rowAt(f, m.rowId)].title = m.title.trim(); }),
    addRow: (m) => changeRows('The row was not added', (f) => {
      const id = addRow(f, m.title);
      if (m.appId != null) moveApp(f, m.appId, id);
    }),
    removeRow: (m) => changeRows('The row was not removed', (f) => {
      const at = rowAt(f, m.rowId);
      if (f.rows.length === 1) fail('the last row cannot be removed');
      const [gone] = f.rows.splice(at, 1);
      f.rows[0].apps.push(...gone.apps.filter((a) => !f.rows[0].apps.includes(a)));
    }),
    moveRow: (m) => changeRows('The row was not moved', (f, shown) => {
      const at = rowAt(f, m.rowId);
      if (!m.pastHidden) return swap(f.rows, at, Math.min(Math.max(at + Math.sign(m.by), 0), f.rows.length - 1));
      const to = nextShown(f.rows, at, m.by, (r) => r.apps.some(shown));
      if (to < 0) fail(`this row is already ${m.by < 0 ? 'at the top' : 'at the bottom'}`);
      f.rows.splice(to, 0, ...f.rows.splice(at, 1));
    }),
    moveApp: (m) => changeRows('The tile was not moved', (f, shown) => {
      if (m.by == null) return moveApp(f, m.appId, m.rowId, m.index);
      const list = f.rows.find((r) => r.apps.includes(m.appId))?.apps ?? fail(`there is no tile called ${m.appId} on the home screen`);
      const at = list.indexOf(m.appId);
      const to = nextShown(list, at, m.by, shown);
      if (to < 0) fail(`it is already ${m.by < 0 ? 'first' : 'last'} in its row`);
      swap(list, at, to);
    }),
    setRowOrder: (m) => changeRows("The row's order was not changed", (f) => {
      const row = f.rows[rowAt(f, m.rowId)];
      if (m.order === 'own') delete row.order; else row.order = m.order;
    }),
    recentRow: (m) => changeRows('The Recently used row was not changed', (f) => {
      if (m.on) f.recentlyUsed = true; else delete f.recentlyUsed;
    }),
  };

  return { handles: Object.keys(on), handle: (m) => on[m.type]?.(m), start: () => { writeDefaults(files); openAsked(); fillPictures(); } };
}
