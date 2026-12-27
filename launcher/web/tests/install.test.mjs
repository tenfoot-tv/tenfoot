import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { create } from '../page/install.js';

function page({ userAgent = 'Chrome', maxTouchPoints = 0, mode = 'browser', standalone, serviceWorker } = {}) {
  const window = new EventTarget();
  window.matchMedia = (q) => ({ matches: q === `(display-mode: ${mode})` });
  window.navigator = { userAgent, maxTouchPoints, standalone, serviceWorker };
  return window;
}
function offer(window, outcome) {
  const event = new Event('beforeinstallprompt', { cancelable: true });
  event.prompt = async () => ({ outcome });
  window.dispatchEvent(event);
  return event;
}

test("keeps the browser's own offer and can also make it from the page", async () => {
  const window = page();
  const app = create(window);
  let changes = 0;
  app.onChange(() => { changes += 1; });
  assert.equal(app.canInstall(), false);
  assert.equal(await app.install(), false);
  assert.equal(offer(window, 'accepted').defaultPrevented, false);
  assert.equal(app.canInstall(), true);
  assert.equal(changes, 1);
  assert.equal(await app.install(), true);
  assert.equal(app.canInstall(), false);
});

test('a refusal is not an install, and the used offer is gone', async () => {
  const window = page();
  const app = create(window);
  offer(window, 'dismissed');
  assert.equal(await app.install(), false);
  assert.equal(app.canInstall(), false);
});

test('knows when it runs installed', () => {
  assert.equal(create(page()).isInstalled(), false);
  assert.equal(create(page({ mode: 'fullscreen' })).isInstalled(), false);
  assert.equal(create(page({ mode: 'standalone' })).isInstalled(), true);
  assert.equal(create(page({ standalone: true })).isInstalled(), true);
});

test('a start from the installed icon counts even in full screen', () => {
  const window = page({ mode: 'fullscreen' });
  window.location = { search: '?source=installed' };
  assert.equal(create(window).isInstalled(), true);
});

test('an install in this tab ends the offer', () => {
  const window = page();
  const app = create(window);
  offer(window, 'accepted');
  window.dispatchEvent(new Event('appinstalled'));
  assert.equal(app.canInstall(), false);
});

test('says how to install where the browser has no offer', () => {
  const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15';
  assert.match(create(page({ userAgent: 'iPhone' })).howToInstall(), /Share.*Add to Home Screen/);
  assert.match(create(page({ userAgent: mac, maxTouchPoints: 5 })).howToInstall(), /Share.*Add to Home Screen/);
  assert.match(create(page({ userAgent: mac })).howToInstall(), /Add to Dock/);
  assert.equal(create(page({ userAgent: 'iPhone', standalone: true })).howToInstall(), null);
  assert.equal(create(page()).howToInstall(), null);
});

test('registers the worker beside it, and never throws', async () => {
  const calls = [];
  const serviceWorker = { register: async (...a) => { calls.push(a); return 'ok'; } };
  assert.equal(await create(page({ serviceWorker })).startOffline(), 'ok');
  assert.ok(calls[0][0].href.endsWith('/page/sw.js'));
  assert.equal(calls[0][1].updateViaCache, 'none');
  assert.equal(await create(page()).startOffline(), null);
  const broken = { register: async () => { throw new Error('blocked'); } };
  assert.equal(await create(page({ serviceWorker: broken })).startOffline(), null);
});

test('the manifest fits any folder the page is put in, and its icons exist at the size it says', () => {
  const at = new URL('../page/manifest.webmanifest', import.meta.url);
  const m = JSON.parse(readFileSync(at, 'utf8'));
  assert.equal(m.id, 'tenfoot');
  assert.equal(m.scope, './');
  assert.ok(m.start_url.startsWith('./'));
  assert.equal(m.display, 'fullscreen');
  assert.equal(m.orientation, 'any');
  for (const purpose of ['any', 'maskable']) {
    assert.deepEqual(m.icons.filter((i) => i.purpose === purpose).map((i) => i.sizes), ['192x192', '512x512']);
  }
  for (const icon of m.icons) {
    const file = new URL(icon.src, at);
    assert.ok(existsSync(file), icon.src);
    const png = readFileSync(file);
    assert.equal(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`, icon.sizes);
  }
});
