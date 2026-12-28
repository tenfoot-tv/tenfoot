// The app logos that come with Tenfoot (resources/logos, crates/core/src/icons/logos.rs), drawn as tile pictures.
// A page may not read another site's icon, so a tile gets the site's logo from this pack, or keeps its letters.

const INK = '#ffffff';
const PLATE = '#171a2b'; // logo-plate in launcher/slint/ui/screens/icons/tokens.slint
const SIZE = 256;
/** Sites whose name and address both differ from their logo's name. */
const KNOWN_AS = { 'archive.org': 'internetarchive' };

/** The packed file as a Map of slug to `{ title, path }`; empty when this browser can't unpack it. */
export async function readLogos(packed, Unpacker = globalThis.DecompressionStream) {
  const logos = new Map();
  if (!packed || !Unpacker) return logos;
  try {
    const text = await new Response(new Blob([packed]).stream().pipeThrough(new Unpacker('gzip'))).text();
    for (const line of text.split('\n').slice(1)) {
      const [slug, title, , path] = line.trimEnd().split('\t');
      if (path) logos.set(slug, { title, path });
    }
  } catch (error) {
    console.warn(error);
  }
  return logos;
}

/** Tenfoot's own symbols and the words that pick one: `ICONS` in crates/core/src/icons/bundled.rs (a test compares them). */
export const SYMBOLS = {
  tv: ['tv', 'television', 'channel', 'live', 'iptv'],
  film: ['film', 'movie', 'cinema', 'stremio', 'flix'],
  music: ['music', 'song', 'spotify', 'tunes'],
  radio: ['radio', 'podcast', 'fm'],
  game: ['game', 'games', 'play', 'arcade', 'steam', 'retro'],
  web: ['web', 'browser', 'internet', 'search'],
  news: ['news', 'paper', 'times', 'post', 'headlines'],
  photos: ['photo', 'photos', 'pictures', 'camera', 'gallery'],
  weather: ['weather', 'forecast', 'met'],
  book: ['book', 'books', 'read', 'library'],
  chat: ['call', 'chat', 'video call', 'skype', 'zoom', 'meet'],
  sport: ['sport', 'sports', 'football', 'golf', 'cricket'],
  folder: ['files', 'folder', 'documents', 'usb'],
  settings: ['settings', 'control', 'setup'],
};

/** The symbol whose words are in an app's name or address, as `BundledSet::guess` finds it; null when none is. */
export function symbolFor(app) {
  const { launch } = app;
  let text = app.name;
  if (launch?.kind === 'builtIn') text += ` ${launch.screen}`;
  if (launch?.kind === 'website') {
    try { const { hostname, pathname } = new URL(launch.url); text += ` ${hostname} ${pathname}`; } catch { /* the name alone */ }
  }
  text = text.toLowerCase();
  const words = text.split(/[^\p{L}\p{N}]+/u);
  const said = (key) => (key.includes(' ') ? text.includes(key) : words.some((w) => w === key || (key.length >= 5 && w.includes(key))));
  return Object.keys(SYMBOLS).find((name) => SYMBOLS[name].some(said)) ?? null;
}

const fold = (text) => text.normalize('NFD').toLowerCase().replace(/[^a-z0-9]/g, '');

/** The slug of the logo for an app: by its name first ("YouTube Music"), then by its address (youtube.com). */
export function logoFor(app, logos) {
  if (app.launch?.kind === 'builtIn') return null; // "Files" is also a brand
  const name = fold(app.name);
  if (logos.has(name)) return name;
  if (app.launch?.kind !== 'website') return null;
  let host;
  try { host = new URL(app.launch.url).hostname.replace(/^www\./, ''); } catch { return null; }
  if (logos.has(KNOWN_AS[host])) return KNOWN_AS[host];
  // Only a plain name.ending: music.example.com is another thing than example.com.
  const [label, ending, more] = host.split('.');
  return ending && !more && logos.has(label) ? label : null;
}

/** The logo as a PNG data address, with a sixth of the square around it as on a PC; null where nothing can draw. */
export function drawLogo(document, logo, ink = INK, plate = PLATE) {
  const canvas = document.createElement?.('canvas');
  const paint = canvas?.getContext?.('2d');
  if (!paint) return null;
  canvas.width = canvas.height = SIZE;
  paint.fillStyle = plate.slice(0, 7);
  paint.fillRect(0, 0, SIZE, SIZE);
  paint.scale(SIZE / 36, SIZE / 36);
  paint.translate(6, 6);
  paint.fillStyle = ink.slice(0, 7);
  paint.fill(new (document.defaultView.Path2D)(logo.path));
  return canvas.toDataURL('image/png');
}

/** The websites' own icons that came with this build: `{ host, source, file, dominantColor }` by app ID. */
export function readSiteIcons(ctx) {
  try { return JSON.parse(new TextDecoder().decode(ctx.asset('site-icons/index.json'))); } catch { return {}; }
}

const hostOf = (url) => { try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return null; } };

/** The icon of an app from Tenfoot's list, or of any website at the same address. */
export function siteIconFor(app, icons) {
  if (app.launch.kind !== 'website') return null;
  const host = hostOf(app.launch.url);
  if (icons[app.id]?.host === host) return icons[app.id];
  return Object.values(icons).find((icon) => icon.host === host) ?? null;
}

export function pngUrl(bytes) {
  let text = '';
  for (const byte of new Uint8Array(bytes)) text += String.fromCharCode(byte);
  return `data:image/png;base64,${btoa(text)}`;
}
