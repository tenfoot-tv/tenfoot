// Shows a new version as soon as nobody would notice: at the start, before the first press, else while the page is
// out of sight, at home and silent. sw.js has fetched it by then.

const LOOK_AGAIN_MS = 3_600_000;

/** `events(name, fn)`: the daemon's `atHome` and `sound` events. `worker`: what sw.js was registered as. */
export function renewer({ window, events, worker, now = Date.now }) {
  const { document, navigator, location } = window;
  let running = navigator.serviceWorker?.controller ?? null; // null on the first visit: that is the newest already
  let newer = false;
  let touched = false;
  let atHome = true;
  let sounded = false;
  let looked = now();

  const hidden = () => document.visibilityState === 'hidden';
  function renew() {
    if (!newer || (touched && !(hidden() && atHome && !sounded))) return;
    newer = false;
    location.reload();
  }

  navigator.serviceWorker?.addEventListener('controllerchange', () => {
    newer = running !== null;
    running = navigator.serviceWorker.controller;
    renew();
  });
  for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, () => { touched = true; }, { capture: true, passive: true });
  events('atHome', (value) => { atHome = value; });
  events('sound', () => { sounded = true; });
  document.addEventListener('visibilitychange', () => {
    renew();
    // A tab left open for days never asks by itself.
    if (hidden() || now() - looked < LOOK_AGAIN_MS) return;
    looked = now();
    worker.then((registration) => registration?.update()).catch(() => {});
  });
}
