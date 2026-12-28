// The letters the bundled fonts lack. A page can't draw the device's own fonts on a canvas, so it fetches one font for
// a writing system the first time a name needs it (made by scripts/web_letters.py) and keeps it for next time.

const HOME = 'https://tenfoot.derpasticous.com/letters/';
const KEPT = 'tenfoot-letters-1';
const RETRY_MS = 30_000;
const NOT_STARTED_MS = 200;

// `scripts`: ISO 15924 codes, as the interface's text engine names them; "Zsye" is emoji.
const FONTS = [
  { file: 'chinese-japanese.otf', scripts: 'Hani Hira Kana Bopo', has: /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Bopomofo}\u3000-\u303f\uff00-\uffef]/u },
  { file: 'korean.otf', scripts: 'Hang', has: /\p{Script=Hangul}/u },
  { file: 'arabic.ttf', scripts: 'Arab', has: /\p{Script=Arabic}/u },
  { file: 'hebrew.ttf', scripts: 'Hebr', has: /\p{Script=Hebrew}/u },
  { file: 'thai.ttf', scripts: 'Thai', has: /\p{Script=Thai}/u },
  { file: 'hindi.ttf', scripts: 'Deva', has: /\p{Script=Devanagari}/u },
  { file: 'bengali.ttf', scripts: 'Beng', has: /\p{Script=Bengali}/u },
  { file: 'tamil.ttf', scripts: 'Taml', has: /\p{Script=Tamil}/u },
  { file: 'armenian.ttf', scripts: 'Armn', has: /\p{Script=Armenian}/u },
  { file: 'georgian.ttf', scripts: 'Geor', has: /\p{Script=Georgian}/u },
  { file: 'amharic.ttf', scripts: 'Ethi', has: /\p{Script=Ethiopic}/u },
  { file: 'emoji.ttf', scripts: 'Zsye', has: /(?![\u00a9\u00ae\u2122])[\p{Extended_Pictographic}\p{Regional_Indicator}\u2600-\u27bf]/u },
];
// Latin, Greek and Cyrillic are bundled: most text needs no closer look.
const OTHER = /[^\u0000-\u052f\u1e00-\u22ff]/;

/** The fonts a text needs beside the bundled ones. */
export const fontsFor = (text) => (OTHER.test(text) ? FONTS.filter(({ has }) => has.test(text)) : []);

export function create(ctx) {
  const { env } = ctx;
  const { window } = env;
  const asked = new Set();

  function read(text) {
    for (const font of fontsFor(text)) {
      if (asked.has(font.file)) continue;
      asked.add(font.file);
      // No network: the letters stay boxes until it is back.
      bytesOf(HOME + font.file).then((bytes) => give(bytes, font.scripts), () => {
        window.setTimeout(() => {
          asked.delete(font.file);
          read(text);
        }, RETRY_MS);
      });
    }
  }

  async function bytesOf(address) {
    const kept = await window.caches?.open(KEPT).catch(() => null);
    const old = await kept?.match(address);
    if (old) return new Uint8Array(await old.arrayBuffer());
    const answer = await env.fetch(address);
    if (!answer.ok) throw new Error(`${address}: ${answer.status}`);
    const bytes = new Uint8Array(await answer.arrayBuffer());
    await kept?.put(address, new window.Response(bytes)).catch(() => {});
    return bytes;
  }

  function give(bytes, scripts) {
    if (ctx.native) ctx.native.add_letters(bytes, scripts);
    else window.setTimeout(() => give(bytes, scripts), NOT_STARTED_MS);
  }

  const typed = ({ key }) => {
    if (typeof key === 'string' && [...key].length === 1) read(key);
  };
  // What is on screen (reader.js): most names come from the person's files, not in a message.
  ctx.on('words', read);
  return {
    handles: [],
    handle() {},
    start: () => window.addEventListener('keydown', typed, true),
    stop: () => window.removeEventListener('keydown', typed, true),
  };
}
