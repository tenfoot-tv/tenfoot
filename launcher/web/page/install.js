// Installing Tenfoot from the browser, and starting it without a network.
// Shows nothing by itself: the page asks canInstall() or howToInstall() and draws its own button or line.

export function create(window) {
  const { navigator } = window;
  const listeners = new Set();
  let offer = null;

  function setOffer(value) {
    offer = value;
    for (const fn of listeners) fn();
  }

  window.addEventListener('beforeinstallprompt', (event) => {
    // Not prevented: until Tenfoot has its own place to install from, the browser's own offer must stay.
    setOffer(event);
  });
  window.addEventListener('appinstalled', () => setOffer(null));

  /** True when started from the installed icon. Full screen alone proves nothing: any tab can be full screen. */
  function isInstalled() {
    return navigator.standalone === true
      || ['standalone', 'minimal-ui'].some((mode) => window.matchMedia(`(display-mode: ${mode})`).matches)
      || new URLSearchParams(window.location?.search).get('source') === 'installed';
  }

  return {
    isInstalled,
    canInstall: () => offer !== null,

    /** Opens the browser's own install question. Call it inside a click or key press. True when accepted. */
    async install() {
      if (!offer) return false;
      const event = offer;
      setOffer(null); // The browser lets each offer be used once.
      const { outcome } = await event.prompt();
      return outcome === 'accepted';
    },

    /** One sentence for browsers that install only from their own menu, or null. */
    howToInstall() {
      if (isInstalled()) return null;
      const agent = navigator.userAgent;
      const mac = agent.includes('Macintosh');
      // An iPad calls itself a Mac; only the iPad has a touch screen.
      if (/iPhone|iPad|iPod/.test(agent) || (mac && navigator.maxTouchPoints > 1)) {
        return 'To install Tenfoot, tap Share, then Add to Home Screen.';
      }
      if (mac && agent.includes('Safari/') && !/Chrome|Chromium|Edg/.test(agent)) {
        return 'To install Tenfoot, open the File menu, then choose Add to Dock.';
      }
      return null;
    },

    /** Calls fn when canInstall() may have changed. Returns a function that stops it. */
    onChange(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },

    /** Registers sw.js. The app runs the same without it, so a refusal is not an error. */
    async startOffline() {
      try {
        const worker = new URL('./sw.js', import.meta.url);
        return await navigator.serviceWorker.register(worker, { updateViaCache: 'none' });
      } catch {
        return null;
      }
    },
  };
}
