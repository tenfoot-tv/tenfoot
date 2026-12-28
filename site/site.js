/* Tenfoot website. No libraries.
   1. The TVs: real screens of the app, one picture per focused item, moved with keys, buttons or the phone.
   2. The walk: scrolling brings the first TV from ten feet away to right in front of you.
   3. The white outline: one item is always in focus.
   4. The text size slider, the screensaver, and the pause button.
   5. The download: the visitor's platform, and the newest release on GitHub.
   6. Arrow keys, a TV remote and a controller move the white outline. */
(() => {
const $ = (s, el = document) => el.querySelector(s), $$ = (s, el = document) => [...el.querySelectorAll(s)];
const root = document.documentElement;
root.classList.add('js');
const clamp = (v, a, b) => Math.min(b, Math.max(a, v)), lerp = (a, b, t) => a + (b - a) * t;

/* ---- Less movement: the visitor's system setting, or the pause button in the top bar ---- */
const media = matchMedia('(prefers-reduced-motion: reduce)');
let saved = null; try { saved = localStorage.getItem('less'); } catch {}
let less = saved === null ? media.matches : saved === '1';
const onLess = [];
function setLess(v) { less = v; root.classList.toggle('less', v); $('#less').setAttribute('aria-label', v ? 'Play movement' : 'Pause movement'); onLess.forEach(f => f()); }
$('#less').onclick = () => { saved = less ? '0' : '1'; try { localStorage.setItem('less', saved); } catch {} setLess(!less); };
media.addEventListener('change', e => { if (saved === null) setLess(e.matches); });

/* What the visitor is on. Android TVs and Android phones both say Android: a TV names itself or has no touch screen.
   Phones, tablets, Macs and Chromebooks have no Tenfoot to install, so they get the browser version. */
const agent = navigator.userAgent;
const platform = /Android/.test(agent) ? (/\bTV\b|SmartTV|GoogleTV|AndroidTV|BRAVIA|Chromecast|\bAFT/i.test(agent) || (!navigator.maxTouchPoints && !/Mobile/.test(agent)) ? 'tv' : 'web')
  : /iPhone|iPad|Macintosh|CrOS/.test(agent) ? 'web' : /Linux|X11/.test(agent) ? 'linux' : 'windows';

/* Where nothing can be installed, the browser version comes first */
if (platform === 'web') {
  const [windows, browser] = $$('.pitch .btn');
  windows.before(browser);
  browser.className = 'btn main'; windows.className = 'btn plain';
  browser.toggleAttribute('data-stop', true); windows.removeAttribute('data-stop');
}

/* ---- 1. TVs ---- */
const DIRS = ['up', 'down', 'left', 'right'];
const HOMES = {"living-room":{"title":"Living Room","about":"a clock, the weather and rows of tiles","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","0-5":"Add an app","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden","2-0":"Steam Big Picture","2-1":"Battle.net","2-2":"Epic Games","2-3":"GOG Galaxy"},"moves":{"0-0":{"right":"0-1","down":"1-0"},"0-1":{"left":"0-0","right":"0-2","down":"1-1"},"0-2":{"left":"0-1","right":"0-3","down":"1-2"},"0-3":{"left":"0-2","right":"0-4","down":"1-3"},"0-4":{"left":"0-3","right":"0-5","down":"1-3"},"0-5":{"left":"0-4","down":"1-3"},"1-0":{"right":"1-1","up":"0-0","down":"2-0"},"1-1":{"left":"1-0","right":"1-2","up":"0-1","down":"2-1"},"1-2":{"left":"1-1","right":"1-3","up":"0-2","down":"2-2"},"1-3":{"left":"1-2","up":"0-3","down":"2-3"},"2-0":{"right":"2-1","up":"1-0"},"2-1":{"left":"2-0","right":"2-2","up":"1-1"},"2-2":{"left":"2-1","right":"2-3","up":"1-2"},"2-3":{"left":"2-2","up":"1-3"}}},"one-row":{"title":"Living Room, one row","about":"large tiles with no panel around them","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden"},"moves":{"0-0":{"right":"0-1","down":"1-0"},"0-1":{"left":"0-0","right":"0-2","down":"1-1"},"0-2":{"left":"0-1","right":"0-3","down":"1-2"},"0-3":{"left":"0-2","right":"0-4","down":"1-3"},"0-4":{"left":"0-3","down":"1-3"},"1-0":{"right":"1-1","up":"0-0"},"1-1":{"left":"1-0","right":"1-2","up":"0-1"},"1-2":{"left":"1-1","right":"1-3","up":"0-2"},"1-3":{"left":"1-2","up":"0-3"}}},"nebula":{"title":"Nebula","about":"northern lights over a lake","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio"},"moves":{"0-0":{"right":"0-1"},"0-1":{"left":"0-0","right":"0-2"},"0-2":{"left":"0-1","right":"0-3"},"0-3":{"left":"0-2","right":"0-4"},"0-4":{"left":"0-3"}}},"rainy-window":{"title":"Rainy Window","about":"a painted city at night, with optional rain","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio"},"moves":{"0-0":{"right":"0-1"},"0-1":{"left":"0-0","right":"0-2"},"0-2":{"left":"0-1","right":"0-3"},"0-3":{"left":"0-2","right":"0-4"},"0-4":{"left":"0-3"}}},"crossbar":{"title":"Crossbar","about":"categories crossing a column of apps","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden"},"moves":{"0-0":{"down":"0-1","right":"1-0"},"0-1":{"up":"0-0","down":"0-2","right":"1-0"},"0-2":{"up":"0-1","down":"0-3","right":"1-0"},"0-3":{"up":"0-2","down":"0-4","right":"1-0"},"0-4":{"up":"0-3","right":"1-0"},"1-0":{"down":"1-1","left":"0-0"},"1-1":{"up":"1-0","down":"1-2","left":"0-0"},"1-2":{"up":"1-1","down":"1-3","left":"0-0"},"1-3":{"up":"1-2","left":"0-0"}}},"pop-sticker":{"title":"Pop Sticker","about":"tilted tiles in loud colors","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio"},"moves":{"0-0":{"right":"0-1"},"0-1":{"left":"0-0","right":"0-2"},"0-2":{"left":"0-1","right":"0-3"},"0-3":{"left":"0-2","right":"0-4"},"0-4":{"left":"0-3"}}},"lavender":{"title":"Lavender","about":"the app’s name written large over a city at dusk","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden","2-3":"GOG Galaxy","2-0":"Steam Big Picture","2-1":"Battle.net","2-2":"Epic Games"},"moves":{"0-0":{"right":"0-1","down":"1-0"},"0-1":{"left":"0-0","right":"0-2","down":"1-1"},"0-2":{"left":"0-1","right":"0-3","down":"1-2"},"0-3":{"left":"0-2","right":"0-4","down":"1-3"},"0-4":{"left":"0-3","down":"1-3"},"1-0":{"right":"1-1","up":"0-0","down":"2-0"},"1-1":{"left":"1-0","right":"1-2","up":"0-1","down":"2-1"},"1-2":{"left":"1-1","right":"1-3","up":"0-2","down":"2-2"},"1-3":{"left":"1-2","up":"0-3","down":"2-3"},"2-3":{"left":"2-2","up":"1-3"},"2-0":{"right":"2-1","up":"1-0"},"2-1":{"left":"2-0","right":"2-2","up":"1-1"},"2-2":{"left":"2-1","right":"2-3","up":"1-2"}}},"guide":{"title":"Guide","about":"one line per app, like a TV guide","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden"},"moves":{"0-0":{"down":"0-1"},"0-1":{"up":"0-0","down":"0-2"},"0-2":{"up":"0-1","down":"0-3"},"0-3":{"up":"0-2","down":"0-4"},"0-4":{"up":"0-3","down":"1-0"},"1-0":{"up":"0-4","down":"1-1"},"1-1":{"up":"1-0","down":"1-2"},"1-2":{"up":"1-1","down":"1-3"},"1-3":{"up":"1-2"}}},"split":{"title":"Split","about":"a photo on one side, apps on the other","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-4":"Stremio","1-0":"Spotify","1-2":"TuneIn","2-0":"Steam Big Picture","2-2":"Epic Games"},"moves":{"0-0":{"down":"0-2","right":"0-1"},"0-1":{"left":"0-0"},"0-2":{"up":"0-0","down":"0-4"},"0-4":{"up":"0-2","down":"1-0"},"1-0":{"up":"0-4","down":"1-2"},"1-2":{"up":"1-0","down":"2-0"},"2-0":{"up":"1-2","down":"2-2"},"2-2":{"up":"2-0"}}},"split-horizon":{"title":"Split Horizon","about":"tall tiles with geometric artwork","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio"},"moves":{"0-0":{"right":"0-1"},"0-1":{"left":"0-0","right":"0-2"},"0-2":{"left":"0-1","right":"0-3"},"0-3":{"left":"0-2","right":"0-4"},"0-4":{"left":"0-3"}}},"horizon-minimal":{"title":"Split Horizon Minimal","about":"tall plain tiles under a large clock","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio"},"moves":{"0-0":{"right":"0-1"},"0-1":{"left":"0-0","right":"0-2"},"0-2":{"left":"0-1","right":"0-3"},"0-3":{"left":"0-2","right":"0-4"},"0-4":{"left":"0-3"}}},"discover-rail":{"title":"Discover Rail","about":"a side menu and illustrated cards","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden"},"moves":{"0-0":{"right":"0-1","down":"1-0"},"0-1":{"left":"0-0","right":"0-2","down":"1-1"},"0-2":{"left":"0-1","right":"0-3","down":"1-2"},"0-3":{"left":"0-2","right":"0-4","down":"1-3"},"0-4":{"left":"0-3","down":"1-3"},"1-0":{"right":"1-1","up":"0-0"},"1-1":{"left":"1-0","right":"1-2","up":"0-1"},"1-2":{"left":"1-1","right":"1-3","up":"0-2"},"1-3":{"left":"1-2","up":"0-3"}}},"blue-bar":{"title":"Blue Bar","about":"a classic media center","start":"0-0","names":{"0-0":"Watch","0-1":"Listen","0-2":"Play","0-3":"System"},"moves":{"0-0":{"right":"0-1","left":"0-3"},"0-1":{"right":"0-2","left":"0-0"},"0-2":{"right":"0-3","left":"0-1"},"0-3":{"right":"0-0","left":"0-2"}}},"estuary":{"title":"Estuary","about":"a modern media center","start":"0-0","names":{"0-0":"YouTube","0-1":"Netflix","0-2":"Plex","0-3":"Twitch","0-4":"Stremio","1-0":"Spotify","1-1":"YouTube Music","1-2":"TuneIn","1-3":"Radio Garden"},"moves":{"0-0":{"right":"0-1","down":"1-0"},"0-1":{"left":"0-0","right":"0-2","down":"1-1"},"0-2":{"left":"0-1","right":"0-3","down":"1-2"},"0-3":{"left":"0-2","right":"0-4","down":"1-3"},"0-4":{"left":"0-3","down":"1-3"},"1-0":{"right":"1-1","up":"0-0"},"1-1":{"left":"1-0","right":"1-2","up":"0-1"},"1-2":{"left":"1-1","right":"1-3","up":"0-2"},"1-3":{"left":"1-2","up":"0-3"}}}};
const file = (home, id) => `tv/${home}-${id}.webp`;
const pictures = new Map();
function picture(src) {
  if (!pictures.has(src)) { const i = new Image(); i.src = src; pictures.set(src, i.decode().catch(() => {})); }
  return pictures.get(src);
}
class TV {
  constructor(el) {
    this.el = el; this.screen = $('.screen', el); this.say = $('#' + el.getAttribute('aria-describedby'));
    this.home = el.dataset.home; this.at = HOMES[this.home].start; this.turn = 0;
    el.addEventListener('keydown', e => {
      const k = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', Enter: 'ok', Home: 'home', Escape: 'home' }[e.key];
      if (!k || e.ctrlKey || e.metaKey || e.altKey) return;
      /* where the picture has nothing further that way, the arrow leaves the TV */
      const went = this.press(k, true);
      if (went || !DIRS.includes(k)) { e.preventDefault(); if (went) light(el.id, k); }
    });
    el.addEventListener('click', () => el.focus({ preventScroll: true }));
  }
  near() { Object.values(HOMES[this.home].moves[this.at] || {}).forEach(id => picture(file(this.home, id))); }
  press(key, byPerson) {
    if (byPerson) this.used = true;
    const h = HOMES[this.home];
    if (key === 'ok') { this.tell(`OK opens ${this.app()}. Home brings you back`); return true; }
    const to = key === 'home' ? h.start : (h.moves[this.at] || {})[key];
    if (!to || to === this.at) return false;
    this.show(this.home, to);
    if (byPerson) this.tell(this.app());
    return true;
  }
  app() { return HOMES[this.home].names[this.at]; }
  tell(t) { if (this.say) this.say.textContent = t; }
  async show(home, id) {
    this.home = home; this.at = id;
    const turn = ++this.turn, src = file(home, id);
    await picture(src);
    if (turn !== this.turn) return;
    const old = $$('img', this.screen), img = new Image();
    img.src = src; img.alt = `The ${HOMES[home].title} home screen, with ${this.app()} chosen.`;
    this.screen.append(img);
    img.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 90, easing: 'ease-out' }).finished.then(() => old.forEach(o => o.remove()), () => {});
    this.near();
  }
}
const tvs = Object.fromEntries($$('.tv').map(el => [el.id, new TV(el)]));
function light(id, key) {
  $$(`[data-for="${id}"] [data-key="${key}"]`).forEach(b => { b.classList.add('hit'); clearTimeout(b.t); b.t = setTimeout(() => b.classList.remove('hit'), 140); });
}
$$('[data-for]').forEach(box => box.addEventListener('click', e => {
  const b = e.target.closest('[data-key]'); if (b) tvs[box.dataset.for].press(b.dataset.key, true);
}));

/* Until someone takes over, the first TV is used at the pace of a person */
const PLAY = ['right', 'right', 'down', 'right', 'up', 'right', 'left', 'left', 'left', 'left'];
let step = 0;
setInterval(() => {
  const tv = tvs.tv1;
  if (less || tv.used || document.hidden || !tv.seen) return;
  tv.press(PLAY[step++ % PLAY.length]);
}, 1500);
new IntersectionObserver(es => es.forEach(e => {
  const tv = tvs[e.target.id]; tv.seen = e.isIntersecting; if (tv.seen) tv.near();
}), { rootMargin: '100px' }).observe(tvs.tv1.el);
const later = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { tvs[e.target.id].near(); later.unobserve(e.target); } }));
later.observe(tvs.tv2.el); later.observe(tvs.tv3.el);

/* Names of the home screens */
const names = $('.names');
names.addEventListener('click', e => {
  const b = e.target.closest('button'); if (!b) return;
  $$('button', names).forEach(x => { x.setAttribute('aria-pressed', x === b); x.toggleAttribute('data-stop', x === b); });
  const h = HOMES[b.dataset.home]; tvs.tv2.used = true;
  tvs.tv2.show(b.dataset.home, h.start); tvs.tv2.tell(`${h.title}: ${h.about}`);
  const use = $('#use'); use.href = use.href.replace(/=.*/, `=${b.dataset.home}`); use.textContent = `Use ${h.title} in your browser`;
});

/* ---- 2. The walk ---- */
const room = $('.room'), pitch = $('.pitch'), set = $('.set'), con = $('.console'), feet = $('.feet'), b = $('.feet b');
let W = {};
function measure() {
  const walk = !less && innerHeight >= 560;
  root.classList.toggle('walk', walk);
  [pitch, set, con, feet].forEach(e => e.removeAttribute('style')); pitch.inert = con.inert = false;
  if (!walk) return W = {};
  const vh = $('.stage').clientHeight, vw = root.clientWidth, tall = vh > vw;
  root.classList.toggle('tall', tall);
  /* the cat sits on the TV, so its height (7% of the width, nearly square) counts too */
  const CAT = .0675, bar = 64, below = vw <= 760 ? 150 : 124;
  const tvw = Math.min(vw * .92, (vh - below - bar - 20) / (9 / 16 + CAT)), tvh = tvw * 9 / 16, cat = tvw * CAT;
  root.style.setProperty('--tvw', tvw + 'px');
  const text = pitch.offsetTop + pitch.offsetHeight, gap = 28, floor = 64;
  /* from far away the TV, with the cat on it, fills what's left under the words */
  const s0 = clamp((vh - text - gap - floor) / (tvh + cat), .2, tall ? .62 : .8);
  const spare = Math.max(0, vh - bar - below - tvh - cat - 20), top = bar + 20 + cat + spare / 2;
  const y0 = (tall ? (text + gap + vh - floor + cat * s0) / 2 : vh - floor - tvh / 2 * s0) - vh / 2;
  con.style.top = top + tvh + 36 + 'px';
  W = { vh, tvw, s0, y0, y1: top + tvh / 2 - vh / 2, top: room.offsetTop, len: room.offsetHeight - vh };
  walkTo();
}
let lastFeet;
function walkTo() {
  if (!W.len) return;
  const p = clamp((scrollY - W.top) / (W.len * .8), 0, 1);
  /* things look bigger as one over the distance, so walk at an even pace and let the size follow */
  const d = lerp(10, 10 * W.s0, p), s = 10 * W.s0 / d;
  /* it rises ahead of its growth, into the space the words leave */
  set.style.transform = `translateY(${lerp(W.y0, W.y1, 1 - (1 - p) ** 2)}px) scale(${s})`;
  const words = clamp(1 - p / .22, 0, 1), keys = clamp((p - .72) / .16, 0, 1);
  pitch.style.opacity = words; pitch.style.transform = `translateY(${-p * 90}px)`; pitch.inert = !words;
  con.style.opacity = keys; con.inert = !keys;
  feet.style.opacity = 1 - clamp((p - .6) / .12, 0, 1);
  const f = Math.round(d); if (f !== lastFeet) b.textContent = (lastFeet = f) + ' feet';
}

/* ---- 3. The white outline ---- */
const ring = $('#focus');
let target = null, from = null, t0 = 0, raf = 0, still = 0, hover = null;
const GAP = 5;
let keys = false, cur = null;
let pad = false; /* the last move came from arrows, a remote or a controller */
/* A pressed button shrinks for a moment; the outline keeps to its full size */
const unpressed = el => {
  const r = el.getBoundingClientRect(); if (!el.matches('.btn,.key')) return r;
  const width = el.offsetWidth, height = el.offsetHeight;
  return { left: r.left + (r.width - width) / 2, top: r.top + (r.height - height) / 2, width, height };
};
/* The outline lives in the page, or in the stage while that stays put during the walk. The browser then scrolls it
   together with its item; following the item from here is always a frame or more behind. */
const stage = $('.stage');
let host = document.body;
const corner = h => h === stage ? stage.getBoundingClientRect() : { left: -scrollX, top: -scrollY };
function settle(el) {
  const next = W.len && stage.contains(el) ? stage : document.body;
  if (next === host) return;
  const was = corner(host), now = corner(next);
  if (cur) cur = { ...cur, x: cur.x + was.left - now.left, y: cur.y + was.top - now.top };
  if (from) from = { ...from, x: from.x + was.left - now.left, y: from.y + was.top - now.top };
  (host = next).append(ring);
}
const box = el => {
  el = el.closest('.compare,.frame') || el;
  const r = unpressed(el), tv = el.matches('.tv,.compare,.frame'), g = tv ? 13 : el.matches('.reel') ? -12 : el.closest('.handset,.names,.others') ? 0 : GAP;
  const c = corner(host);
  return { x: r.left - c.left - g - 3, y: r.top - c.top - g - 3, w: r.width + 2 * g + 6, h: r.height + 2 * g + 6, r: Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 8, r.height / 2) + g + 3 };
};
const visible = el => { const r = el.getBoundingClientRect(); return r.width && r.bottom > 70 && r.top < innerHeight - 10 && !el.closest('[inert]') && getComputedStyle(el).visibility !== 'hidden'; };
function choose() {
  const a = document.activeElement;
  keys = a && a !== document.body && (pad || a.matches(':focus-visible'));
  if (keys && a.closest('.bar,.skip')) return null;
  if (keys && visible(a)) return a;
  if (!pad && hover && hover.isConnected && visible(hover)) return hover;
  const mid = innerHeight / 2;
  return $$('[data-stop]').filter(visible).sort((x, y) => { const c = e => { const r = e.getBoundingClientRect(); return Math.abs(r.top + r.height / 2 - mid); }; return c(x) - c(y); })[0] || null;
}
function frame(now) {
  raf = 0;
  walkTo();
  const next = choose();
  if (next) settle(next);
  if (next !== target) {
    from = target && ring.classList.contains('on') ? cur : null; target = next; t0 = now;
  }
  ring.classList.toggle('on', !!target);
  let moving = false;
  if (target) {
    const to = box(target);
    const k = from && !less ? clamp((now - t0) / (keys ? 150 : 300), 0, 1) : 1, e = 1 - Math.pow(1 - k, 4);
    cur = from ? { x: lerp(from.x, to.x, e), y: lerp(from.y, to.y, e), w: lerp(from.w, to.w, e), h: lerp(from.h, to.h, e), r: lerp(from.r, to.r, e) } : to;
    ring.style.transform = `translate(${cur.x}px,${cur.y}px)`; ring.style.width = cur.w + 'px'; ring.style.height = cur.h + 'px'; ring.style.borderRadius = cur.r + 'px';
    moving = k < 1;
  }
  if (moving || now < still) raf = requestAnimationFrame(frame);
}
const wake = () => { still = performance.now() + 250; if (!raf) raf = requestAnimationFrame(frame); };
addEventListener('scroll', wake, { passive: true });
addEventListener('focusin', wake); addEventListener('focusout', wake); addEventListener('click', wake);
if (matchMedia('(hover:hover)').matches) addEventListener('pointerover', e => {
  const el = e.target.closest?.('.btn,.key,.names button,.handset button,.others a'); if (el !== hover) { hover = el; wake(); }
});
/* keyboard users land on something they can see */
pitch.addEventListener('focusin', () => { if (W.len && scrollY > 40) scrollTo({ top: 0 }); });
$('.stage').addEventListener('focusin', e => { if (W.len && (pad || e.target.matches(':focus-visible')) && e.target.closest('.set,.console')) scrollTo({ top: W.top + W.len * .9 }); });

/* ---- 4. Slider, video, screensaver ---- */
const reel = $('.reel');
const turn = d => {
  const [first, second] = reel.children; reel.scrollBy({ left: d * (second.offsetLeft - first.offsetLeft), behavior: less ? 'instant' : 'smooth' });
};
$('.turn').onclick = e => { const d = +e.target.closest('[data-turn]')?.dataset.turn; if (d) turn(d); };
const cmp = $('.compare');
$('input', cmp).addEventListener('input', e => cmp.style.setProperty('--cut', e.target.value + '%'));

const filmPart = $('.film'), movie = $('video', filmPart);
const playFilm = () => { filmPart.classList.add('playing'); movie.controls = true; if (pad) go(movie); else movie.focus({ preventScroll: true });
  /* a controller's button doesn't count as permission to play sound, so the film may have to start muted */
  movie.play().catch(() => { movie.muted = true; movie.play().catch(() => {}); }); };
$('.btn', filmPart).onclick = playFilm;
movie.onclick = () => { if (!movie.controls) playFilm(); };
movie.addEventListener('ended', () => { movie.controls = false; movie.load(); filmPart.classList.remove('playing'); if (document.activeElement === movie) $('.btn', filmPart).focus({ preventScroll: true }); });

const film = $('.loud video'); let filmSeen = false;
const runFilm = () => filmSeen && !less ? film.play().catch(() => {}) : film.pause();
new IntersectionObserver(([e]) => { filmSeen = e.isIntersecting; runFilm(); }, { rootMargin: '200px' }).observe($('.loud'));

const saver = $('.saver'), logo = $('.logo', saver), COLORS = ['#ffc94d', '#7fd6ff', '#ff9d8a', '#9be59b', '#d9b3ff', '#ffffff'];
let sx = 40, sy = 30, vx = 1, vy = 1, hue = 0, sSeen = false, sr = 0, sl = 0;
function bounce(now) {
  sr = 0; if (!sSeen || less) return;
  const dt = Math.min(40, now - sl) * .11, w = saver.clientWidth - logo.offsetWidth, h = saver.clientHeight - logo.offsetHeight; sl = now;
  sx += vx * dt; sy += vy * dt; let hit = false;
  if (sx < 0 || sx > w) { vx = sx < 0 ? 1 : -1; sx = clamp(sx, 0, w); hit = true; }
  if (sy < 0 || sy > h) { vy = sy < 0 ? 1 : -1; sy = clamp(sy, 0, h); hit = true; }
  if (hit) logo.style.background = COLORS[hue = (hue + 1) % COLORS.length];
  logo.style.transform = `translate(${sx}px,${sy}px)`; sr = requestAnimationFrame(bounce);
}
const runSaver = () => { if (sSeen && !less && !sr) { sl = performance.now(); sr = requestAnimationFrame(bounce); } };
new IntersectionObserver(([e]) => { sSeen = e.isIntersecting; runSaver(); }).observe(saver);
logo.style.transform = `translate(${sx}px,${sy}px)`;

/* ---- 5. The download ---- */
const REPO = 'tenfoot-tv/tenfoot', FILES = `https://github.com/${REPO}/releases/download/`;
const get = $('#get'), more = $('#more'), others = $('#others'), choice = Object.fromEntries($$('a', others).map(a => [a.dataset.get, a]));
const KIND = { windows: /^Tenfoot-Setup-[\d.]+\.exe$/, linux: /^tenfoot_[\d.]+_amd64\.deb$/, tv: /^tenfoot_[\d.]+_android\.apk$/, phone: /^tenfoot-remote_[\d.]+_phone\.apk$/ };
const size = { windows: 16, linux: 20, tv: 21 }, about = k => size[k] ? `, about ${size[k]} MB` : '';
const TELL = {
  windows: () => ['Download for Windows', '64-bit Windows 10 and 11' + about('windows'), 'Windows will warn you.', 'The installer isn’t code-signed yet. Choose More info, then Run anyway.'],
  linux: () => ['Download for Linux', 'Debian 13, or Ubuntu 24.04 and newer, 64-bit' + about('linux'), 'To install it,', 'open a terminal in the folder with the file and run ', `sudo apt install ./${choice.linux.href.split('/').pop()}`],
  tv: () => ['Download for Android TV', 'Android TV 8 and newer, 64-bit' + about('tv'), 'Android will ask first.', 'Open the file, allow apps from the app you opened it with, go back and choose Install. Many cheaper boxes run 32-bit Android, which refuses the file.'],
  phone: () => ['Download the phone remote', 'Android 8 and newer' + about('phone'), 'This is only the remote.', 'It controls Tenfoot on your TV. The remote also works without it: on the TV, open Settings, Phone remote and scan the code.'],
  web: () => ['Use it in your browser', 'Nothing to install', 'This device can’t run the full Tenfoot.', 'That runs on Windows, Linux and Android TV. The arrow has the downloads.'],
};
let chosen = 'windows';
function offer(k) {
  chosen = k;
  const [label, needs, strong, how, command] = TELL[k]();
  get.textContent = label; get.href = choice[k].href; $('#needs').textContent = needs;
  const head = document.createElement('strong'); head.textContent = strong;
  $('#how').replaceChildren(head, ' ' + (k === 'web' && platform !== 'web' ? 'It’s a beta, and it can’t open programs on the PC.' : how));
  if (k === 'web' && platform !== 'web') head.textContent = 'It runs in a tab.';
  if (command) { const c = document.createElement('code'); c.textContent = command; $('#how').append(c); }
  Object.entries(choice).forEach(([n, a]) => a.parentElement.hidden = n === k || (n === 'phone' && !size.phone));
}
offer(platform);

/* Every release has its version in its file names, so ask GitHub for the newest one's files.
   If that fails, or a file is missing there, the link in the page stays as it is. */
fetch(`https://api.github.com/repos/${REPO}/releases/latest`).then(r => r.ok ? r.json() : null).then(release => {
  for (const [k, name] of Object.entries(KIND)) {
    const found = release?.assets?.find(a => name.test(a.name) && a.state === 'uploaded' && a.browser_download_url.startsWith(FILES));
    if (!found) continue;
    choice[k].href = found.browser_download_url; size[k] = Math.round(found.size / 1e6);
    const said = $('span', choice[k]); said.textContent = said.textContent.replace(/^([^,]+)(, \d+ MB)?/, `$1, ${size[k]} MB`);
  }
  $('#weight').textContent = `About ${size.windows} MB`;
  offer(chosen); wake();
}).catch(() => {});

const isOpen = () => others.classList.contains('open');
let watcher = null;
function open(v) {
  if (v === isOpen()) return;
  others.classList.toggle('open', v); more.setAttribute('aria-expanded', v);
  /* Back on an Android remote closes the list instead of leaving the page */
  if (v && window.CloseWatcher) { watcher = new CloseWatcher(); watcher.onclose = () => shut(); }
  else if (!v && watcher) { const w = watcher; watcher = null; w.onclose = null; w.destroy(); }
  wake();
}
const shut = () => { if (!isOpen()) return; const inside = others.contains(document.activeElement); open(false); if (inside) more.focus({ preventScroll: true }); };
const shown = () => $$('a', others).filter(a => !a.parentElement.hidden);
more.onclick = e => { open(!isOpen()); if (isOpen() && !e.detail) go(shown()[0]); };
others.addEventListener('click', e => {
  const a = e.target.closest('a'); if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
  /* the link still does its work; the button now shows that platform and how to install it */
  offer(a.dataset.get); get.focus({ preventScroll: true }); open(false);
});
addEventListener('pointerdown', e => { if (!e.target.closest('.get-one')) open(false); });
$('.get-one').addEventListener('focusout', e => { if (e.relatedTarget && !e.relatedTarget.closest('.get-one')) open(false); });
$$('a[href="#download"]').forEach(a => a.addEventListener('click', e => {
  if (e.detail && !pad) return;
  e.preventDefault(); go(get);
}));

/* ---- 6. Arrow keys, a TV remote and a controller ---- */
const TOP = 72;
const usable = el => el.getClientRects().length && !el.closest('[inert]') && getComputedStyle(el).visibility !== 'hidden';
function setPad(v) { if (v !== pad) { pad = v; root.classList.toggle('pad', v); } }
addEventListener('pointerdown', () => setPad(false));
addEventListener('pointermove', e => { if (pad && e.pointerType === 'mouse' && (e.movementX || e.movementY)) { setPad(false); wake(); } });
/* while the page still scrolls to an item, that item counts as the current one, though it isn't in view yet */
let aim = null, aimed = 0;
const onTheWay = () => aim && document.activeElement === aim && performance.now() - aimed < 1500;
function go(el) {
  aim = el; aimed = performance.now();
  if (stage.contains(el) && W.len) {
    if (pitch.contains(el)) { scrollTo({ top: 0, behavior: 'instant' }); walkTo(); }
    el.focus({ preventScroll: true });
  } else {
    el.focus({ preventScroll: true });
    if (!el.closest('.bar')) {
      /* the arrow's list needs room under it */
      const r = (el === get || el === more || others.contains(el) ? $('.get-one') : el).getBoundingClientRect();
      const mid = el.closest('.get-one') ? Math.max(innerHeight * .3, 215) : innerHeight / 2;
      const by = r.top + r.height / 2 - mid;
      if (Math.abs(by) > 8) scrollBy({ top: by, behavior: less ? 'instant' : 'smooth' });
    }
  }
  if (el.matches('.tv')) tvs[el.id].used = true;
  wake();
}
/* the item in the white outline, or in the top bar */
const current = () => { const a = document.activeElement; return a?.closest('.bar') || onTheWay() ? a : choose(); };
function move(dir) {
  const was = pad; setPad(true);
  const el = was || !hover ? current() : (hover && visible(hover) ? hover : current());
  const side = dir === 'left' || dir === 'right';
  if (el?.matches('input') && side) { el.value = +el.value + (dir === 'left' ? -5 : 5); el.dispatchEvent(new Event('input', { bubbles: true })); return; }
  if (el === reel && side) return turn(dir === 'left' ? -1 : 1);
  const vh = innerHeight, o = el ? el.getBoundingClientRect() : { left: 0, right: innerWidth, top: dir === 'down' ? TOP : vh, bottom: dir === 'down' ? TOP : vh };
  const inBar = el?.closest('.bar'), listed = isOpen() && el?.closest('.get-one');
  const all = listed ? [more, ...shown()] : $$('a[href],button,input,.tv,.reel,video').filter(e => (!inBar || !side ? !e.closest('.bar') : e.closest('.bar')) && !e.closest('.skip,.others') && (e.tagName !== 'VIDEO' || e.controls));
  let best = null, least = Infinity;
  for (const c of all) {
    if (c === el || !usable(c)) continue;
    const r = c.getBoundingClientRect();
    const ahead = { down: r.top - o.bottom, up: o.top - r.bottom, right: r.left - o.right, left: o.left - r.right }[dir];
    if (ahead < -10) continue;
    const off = side ? Math.max(r.top - o.bottom, o.top - r.bottom) : Math.max(0, r.left - o.right, o.left - r.right);
    if (side && off >= 0) continue;
    const across = side ? Math.abs(r.top + r.bottom - o.top - o.bottom) / 2 : Math.abs(r.left + r.right - o.left - o.right) / 2;
    const score = Math.max(0, ahead) + (side ? 0 : off * .5) + across * .1;
    if (score < least) { least = score; best = c; }
  }
  if (listed || side) return best && go(best);
  if (best === more) best = get; /* coming from above or below, the main button first */
  if (!best && dir === 'up') {
    if (W.len && stage.contains(el) && !pitch.contains(el)) { scrollTo({ top: 0, behavior: 'instant' }); walkTo(); return go($('.btn', pitch)); }
    if (!inBar && scrollY < 10) return go($$('.bar a').filter(usable)[0]);
  }
  /* something further away than most of a screen: scroll first, so nothing on the way is skipped unseen */
  const r = best?.getBoundingClientRect(), far = r ? r.top + r.height / 2 - (onTheWay() ? (o.top + o.bottom) / 2 : vh / 2) : 0;
  if (best && (Math.abs(far) <= vh * .9 || stage.contains(best))) return go(best);
  aim = null;
  scrollBy({ top: (dir === 'down' ? 1 : -1) * vh * .7, behavior: less ? 'instant' : 'smooth' });
}
const ARROWS = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right' };
let lastKey = 0;
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
  const dir = ARROWS[e.key], a = document.activeElement;
  if (dir || e.key === 'Enter') lastKey = performance.now();
  if (e.defaultPrevented) { if (dir) setPad(true); return; }
  if (e.key === 'Escape') return shut();
  if (dir) {
    if (a === movie && (dir === 'left' || dir === 'right')) return; /* the film's own 10-second skips */
    e.preventDefault(); return move(dir);
  }
  if (e.key !== 'Enter' && e.key !== 'Select' || e.repeat) return;
  /* OK presses what the outline is on, also when nothing has the focus yet or it was scrolled away */
  const on = current();
  if (a === movie && on === a) { e.preventDefault(); return toggleFilm(); }
  if (on && (on !== a || e.key === 'Select')) { e.preventDefault(); setPad(true); press(on); }
});
const toggleFilm = () => { if (movie.paused) movie.play().catch(() => {}); else movie.pause(); };
function press(el) {
  if (document.activeElement !== el) el.focus({ preventScroll: true });
  if (el.matches('.tv')) { tvs[el.id].press('ok', true); light(el.id, 'ok'); }
  else if (el === movie) toggleFilm();
  else el.click();
}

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
  const doubled = now - lastKey < 120; /* some TVs send a controller's buttons as keys too */
  if (dir !== held) { held = dir; again = now + 400; if (dir && !doubled) steer(dir); }
  else if (dir && now > again) { again = now + 130; if (!doubled) steer(dir); }
  const ok = down(0), back = down(1);
  if (ok && !okDown && !doubled) { const was = pad; setPad(true); const on = current(); if (on) press(on); else setPad(was); }
  if (back && !backDown) shut();
  okDown = ok; backDown = back;
}
function steer(dir) {
  const on = current();
  if (on?.matches('.tv') && document.activeElement === on && tvs[on.id].press(dir, true)) { setPad(true); return light(on.id, dir); }
  move(dir);
}
addEventListener('gamepadconnected', () => { if (!polling) polling = requestAnimationFrame(read); });

onLess.push(measure, runFilm, runSaver, wake);
let width = 0, height = 0;
addEventListener('resize', () => { /* phones change height as their bars hide: only follow real changes */
  if (innerWidth === width && Math.abs(innerHeight - height) < 120) return wake();
  width = innerWidth; height = innerHeight; measure(); wake();
});
width = innerWidth; height = innerHeight;
setLess(less);
document.fonts.ready.then(() => { measure(); wake(); });
addEventListener('load', () => { measure(); wake(); });
})();
