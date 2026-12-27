// What is in front (home or an opened site), the display settings and the network.

const TEXT_SCALES = [0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2];
// A site that opened in another window never hides this page: "Opening ..." ends after this long.
const OPENING_MS = 2000;
// config.json starts with `reduceMotion: false`, which is not yet the person's choice.
const MOTION_CHOSEN = 'motionChosen';

const snapTextScale = (value) =>
  Number.isFinite(value) ? TEXT_SCALES.reduce((a, b) => (Math.abs(b - value) < Math.abs(a - value) ? b : a)) : 1;

export function create(ctx) {
  const { window, navigator } = ctx.env;
  let away = null;
  let opening = null;
  let lastNetwork = '';

  const state = (name, rest = {}) => ctx.send({ type: 'state', state: { name, ...rest } });

  function goHome() {
    window.clearTimeout(opening);
    if (away !== null) state('returning');
    away = null;
    state('home');
  }

  function launched(app) {
    away = app?.id ?? app?.appId ?? String(app);
    state('launching', { appId: away });
    window.clearTimeout(opening);
    opening = window.setTimeout(goHome, OPENING_MS);
  }

  function visible(on) {
    if (away === null) return;
    if (on) return goHome();
    window.clearTimeout(opening);
    state('app', { appIds: [away] });
  }

  // A damaged config.json is left as it is; changes then last for this visit.
  const forThisVisit = {};

  /** config.json, {} when there is none, null when it can't be read. */
  function savedConfig() {
    const text = ctx.store.files.read('config.json');
    if (text === null) return {};
    try {
      const value = JSON.parse(text);
      return value && typeof value === 'object' && !Array.isArray(value) ? value : null;
    } catch {
      return null;
    }
  }

  const systemReducesMotion = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true;

  function sendDisplay(now = savedConfig() ?? forThisVisit) {
    ctx.send({
      type: 'display',
      textScale: snapTextScale(now.textScale),
      reduceMotion: now.reduceMotion === true || (!ctx.store.get(MOTION_CHOSEN) && systemReducesMotion()),
      lite: now.lite === true,
    });
  }

  function display({ textScale, reduceMotion, lite }) {
    const saved = savedConfig();
    const now = saved ?? forThisVisit;
    if (textScale != null) now.textScale = snapTextScale(textScale);
    if (reduceMotion != null) {
      now.reduceMotion = reduceMotion;
      ctx.store.set(MOTION_CHOSEN, true);
    }
    if (lite != null) now.lite = lite;
    if (saved) ctx.store.files.write('config.json', JSON.stringify(now, null, 2));
    sendDisplay(now);
  }

  function networkStatus() {
    const internet = navigator.onLine !== false;
    const kind = !internet ? 'none' : navigator.connection?.type === 'wifi' ? 'wifi' : 'wired';
    // The page can't scan for or join networks, so there is no adapter to offer.
    return { kind, internet, wifiAdapter: false };
  }

  function sendNetwork(always) {
    const status = networkStatus();
    const text = JSON.stringify(status);
    if (!always && text === lastNetwork) return;
    lastNetwork = text;
    ctx.send({ type: 'network', status });
  }
  const networkChanged = () => sendNetwork(false);

  // The browser does not say which tabs are still open, so none are listed.
  const running = () => ctx.send({ type: 'running', appIds: [], background: [] });

  const handlers = {
    ready() {
      goHome();
      running();
      sendDisplay();
      sendNetwork(true);
    },
    heartbeat() {},
    home() {
      ctx.emit('home');
      goHome();
    },
    running,
    closeApp({ appId }) {
      if (away === appId) {
        ctx.emit('home');
        goHome();
      } else {
        ctx.send({ type: 'notice', message: 'That app is not open.' });
      }
    },
    display,
  };

  return {
    handles: Object.keys(handlers),
    handle: (message) => handlers[message.type](message),
    start() {
      lastNetwork = JSON.stringify(networkStatus());
      ctx.on('launch', launched);
      ctx.on('visible', visible);
      window.addEventListener('online', networkChanged);
      window.addEventListener('offline', networkChanged);
      navigator.connection?.addEventListener?.('change', networkChanged);
    },
    stop() {
      window.clearTimeout(opening);
      window.removeEventListener('online', networkChanged);
      window.removeEventListener('offline', networkChanged);
      navigator.connection?.removeEventListener?.('change', networkChanged);
    },
  };
}
