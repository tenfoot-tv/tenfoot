/* The download button, and arrow keys, a TV remote and a controller. No libraries.
   A page may set Page.step(direction), which returns true when it handled a move that found nothing to focus. */
const $ = (s, el = document) => el.querySelector(s), $$ = (s, el = document) => [...el.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const Page = { step: null, skip: null, went: null, reach: .9 };
// oxlint-disable-next-line no-unused-vars -- page.js uses it
const HOMES = [
  ['rainy-window', 'Rainy Window', 'A painted city at night, with optional rain'],
  ['dock', 'Dock', 'A cat’s shadow on the wall, over a see-through bar of apps'],
  ['no-dock', 'No Dock', 'A large clock and just the logos of the apps'],
  ['app-grid', 'App Grid', 'Every row of apps on one page'],
  ['nebula', 'Nebula', 'Northern lights over a lake'],
  ['pop-sticker', 'Pop Sticker', 'Tilted tiles in loud colors'],
  ['lavender', 'Lavender', 'The app’s name written large over a city at dusk'],
  ['discover-rail', 'Discover Rail', 'A side menu and cards filled by the apps’ logos'],
  ['split-horizon', 'Split Horizon', 'Tall cards filled by the apps’ logos'],
  ['crossbar', 'Crossbar', 'Categories crossing a column of apps'],
  ['split', 'Split', 'A photo on one side, apps on the other'],
  ['estuary', 'Estuary', 'A modern media center'],
  ['blue-bar', 'Blue Bar', 'A classic media center'],
  ['one-row', 'One row', 'Large tiles with no panel around them'],
];
// oxlint-disable-next-line no-unused-vars -- page.js uses it
const shot = id => `tv/${id}.webp`;

/* ---- The download ---- */
const agent = navigator.userAgent;
const platform = /Android/.test(agent) ? (/\bTV\b|SmartTV|GoogleTV|AndroidTV|BRAVIA|Chromecast|\bAFT/i.test(agent) || (!navigator.maxTouchPoints && !/Mobile/.test(agent)) ? 'tv' : 'web')
  : /iPhone|iPad|Macintosh|CrOS/.test(agent) ? 'web' : /Linux|X11/.test(agent) ? 'linux' : 'windows';
const FILES = 'https://github.com/tenfoot-tv/tenfoot/releases/download/';
const KIND = { windows: /^Tenfoot-Setup-[\d.]+\.exe$/, linux: /^tenfoot_[\d.]+_amd64\.deb$/, tv: /^tenfoot_[\d.]+_android\.apk$/, phone: /^tenfoot-remote_[\d.]+_phone\.apk$/ };
const size = { windows: 16, linux: 21, tv: 21, phone: 1 }, mb = k => size[k] ? `, about ${size[k]} MB` : '';
const TELL = {
  windows: () => ['Download for Windows', '64-bit Windows 10 and 11' + mb('windows'), 'Windows will warn you, because the installer isn’t code-signed yet. Choose More info, then Run anyway.'],
  linux: a => ['Download for Linux', 'Debian 13, or Ubuntu 24.04 and newer, 64-bit' + mb('linux'), 'To install it, open a terminal in the folder with the file and run', `sudo apt install ./${a.href.split('/').pop()}`],
  tv: () => ['Download for Android TV', 'Android TV 8 and newer, 64-bit' + mb('tv'), 'Open the file, allow apps from the app you opened it with, go back and choose Install. Many cheaper boxes run 32-bit Android, which refuses the file.'],
  phone: () => ['Download the phone remote', 'Android 8 and newer' + mb('phone'), 'This is only the remote. It controls Tenfoot on your TV.'],
  web: () => ['Use it in your browser', 'Nothing to install', platform === 'web' ? 'This device can’t run the full Tenfoot, which is for Windows, Linux and Android TV. The arrow has those downloads.' : 'It’s a beta, and it can’t open programs on the PC.'],
};
const gets = $$('.get').map(box => ({ box, main: $('.btn', box), more: $('.more', box), list: $('.list', box), links: Object.fromEntries($$('.list a', box).map(a => [a.dataset.get, a])) }));
let chosen = platform;
function offer(k) {
  chosen = k;
  for (const g of gets) {
    const [label, needs, how, command] = TELL[k](g.links[k]);
    g.main.textContent = label; g.main.href = g.links[k].href;
    for (const [n, a] of Object.entries(g.links)) a.parentElement.hidden = n === k || (n === 'phone' && !size.phone);
    $$('[data-needs]').forEach(e => e.textContent = needs);
    $$('[data-how]').forEach(e => { e.textContent = how; if (command) { const c = document.createElement('code'); c.textContent = command; e.append(' ', c); } });
  }
}
offer(platform);
/* Every release has its version in its file names, so ask GitHub for the newest one. If that fails, the links stay as they are. */
fetch('https://api.github.com/repos/tenfoot-tv/tenfoot/releases/latest').then(r => r.ok ? r.json() : null).then(rel => {
  for (const [k, name] of Object.entries(KIND)) {
    const f = rel?.assets?.find(a => name.test(a.name) && a.state === 'uploaded' && a.browser_download_url.startsWith(FILES));
    if (!f) continue;
    size[k] = Math.round(f.size / 1e6);
    for (const g of gets) { g.links[k].href = f.browser_download_url; const s = $('span', g.links[k]); s.textContent = s.textContent.replace(/^([^,]+)(, \d+ MB)?/, `$1, ${size[k]} MB`); }
  }
  offer(chosen);
}).catch(() => {});
const opened = () => gets.find(g => g.list.classList.contains('open'));
function show(g, v) {
  if (v) { const r = g.box.getBoundingClientRect(); g.list.classList.toggle('up', innerHeight - r.bottom < g.list.offsetHeight + 16 && r.top > g.list.offsetHeight + 80); }
  g.list.classList.toggle('open', v); g.more.setAttribute('aria-expanded', v);
}
function shut() { const g = opened(); if (!g) return false; const inside = g.list.contains(document.activeElement); show(g, false); if (inside) g.more.focus({ preventScroll: true }); return true; }
for (const g of gets) {
  g.more.onclick = e => { const v = !g.list.classList.contains('open'); shut(); show(g, v); if (v && !e.detail) $$('a', g.list).find(usable)?.focus({ preventScroll: true }); };
  g.list.onclick = e => { const a = e.target.closest('a'); if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return; offer(a.dataset.get); g.main.focus({ preventScroll: true }); show(g, false); };
  g.box.addEventListener('focusout', e => { if (e.relatedTarget && !g.box.contains(e.relatedTarget)) show(g, false); });
}
addEventListener('pointerdown', e => { const g = opened(); if (g && !g.box.contains(e.target)) show(g, false); });

/* ---- Arrow keys, a TV remote and a controller ---- */
function usable(el) { return el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden' && !el.closest('[inert]') && !Page.skip?.(el); }
const seen = el => { const r = el.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight; };
function go(el) {
  el.focus({ preventScroll: true });
  if (!el.closest('[data-fixed]')) el.scrollIntoView({ block: 'center', inline: 'center', behavior: calm.matches ? 'instant' : 'smooth' });
  Page.went?.(el);
}
function move(dir) {
  const a = document.activeElement, on = a && a !== document.body && seen(a) && usable(a) ? a : null;
  if (!on && dir === 'down' && scrollY < 40) return go(gets[0].main); /* the first press lands on the download */
  const side = dir === 'left' || dir === 'right', g = opened(), listed = g && g.box.contains(on);
  const o = on ? on.getBoundingClientRect() : dir === 'up' ? { left: 0, right: innerWidth, top: innerHeight, bottom: innerHeight } : { left: 0, right: innerWidth, top: -1, bottom: -1 };
  let best = null, least = Infinity;
  for (const c of listed ? [g.more, ...$$('a', g.list)] : $$('a[href],button').filter(e => !e.closest('.list,.skip'))) {
    if (c === on || !usable(c)) continue;
    const r = c.getBoundingClientRect();
    const ahead = { down: r.top - o.bottom, up: o.top - r.bottom, right: r.left - o.right, left: o.left - r.right }[dir];
    if (ahead < -10) continue;
    const off = side ? Math.max(r.top - o.bottom, o.top - r.bottom) : Math.max(0, r.left - o.right, o.left - r.right);
    if (side && off >= 0) continue;
    const score = Math.max(0, ahead) + (side ? 0 : off * .5) + Math.abs(side ? r.top + r.bottom - o.top - o.bottom : r.left + r.right - o.left - o.right) * .05;
    if (score < least) { least = score; best = c; }
  }
  if (listed || side) return best ? go(best) : undefined;
  if (best?.matches('.more')) best = best.previousElementSibling;
  if (best && (seen(best) || best.closest('[data-fixed]') || Math.min(Math.abs(best.getBoundingClientRect().top - (o.top + o.bottom) / 2)) < innerHeight * Page.reach)) return go(best);
  if (Page.step?.(dir)) return;
  /* what comes next is further away than most of a screen: scroll first, so nothing is passed unseen */
  scrollBy({ top: (dir === 'down' ? .7 : -.7) * innerHeight, behavior: calm.matches ? 'instant' : 'smooth' });
}
const ARROWS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' };
let lastKey = 0;
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.defaultPrevented) return;
  if (ARROWS[e.key] || e.key === 'Enter') lastKey = performance.now();
  if (e.key === 'Escape') shut();
  else if (ARROWS[e.key]) { e.preventDefault(); move(ARROWS[e.key]); }
  else if (e.key === 'Select') { e.preventDefault(); document.activeElement?.click(); }
});
/* Controllers send no events, so they are read every frame, but only while one is connected */
let polling = 0, held = null, again = 0, okDown = false, backDown = false;
function read(now) {
  polling = 0;
  const pads = [...navigator.getGamepads()].filter(Boolean); if (!pads.length) return;
  polling = requestAnimationFrame(read);
  if (!document.hasFocus()) { held = null; return; }
  const down = n => pads.some(p => p.buttons[n]?.pressed), lean = n => pads.reduce((s, p) => Math.abs(p.axes[n] || 0) > Math.abs(s) ? p.axes[n] : s, 0);
  const x = lean(0), y = lean(1), wide = Math.abs(x) > Math.abs(y);
  const dir = down(12) ? 'up' : down(13) ? 'down' : down(14) ? 'left' : down(15) ? 'right' : Math.abs(wide ? x : y) < .5 ? null : wide ? (x < 0 ? 'left' : 'right') : (y < 0 ? 'up' : 'down');
  const twice = now - lastKey < 120; /* some TVs send a controller's buttons as keys too */
  if (dir !== held) { held = dir; again = now + 400; if (dir && !twice) move(dir); }
  else if (dir && now > again) { again = now + 180; if (!twice) move(dir); }
  const ok = down(0), back = down(1);
  if (ok && !okDown && !twice) { const a = document.activeElement; if (a && a !== document.body) a.click(); }
  if (back && !backDown) shut();
  okDown = ok; backDown = back;
}
addEventListener('gamepadconnected', () => { if (!polling) polling = requestAnimationFrame(read); });
