export const website = (id, url) => ({ schema: 1, id, name: id, launch: { kind: 'website', url } });
export const program = (id, command) => ({ schema: 1, id, name: id, launch: { kind: 'program', command } });

export function fake({ apps = [], files = {}, blocked = false, list = null } = {}) {
  const all = new Map(Object.entries(files));
  for (const app of apps) all.set(`apps/${app.id}.json`, JSON.stringify(app));
  const values = new Map(), hears = {}, timers = [];
  const f = { files: all, sent: [], limits: [], opened: [], launched: [], went: [] };
  f.emit = (event, value) => (hears[event] ?? []).forEach((fn) => fn(value));
  f.tick = () => timers.splice(0).forEach((fn) => fn());
  f.ctx = {
    send: (m) => f.sent.push(m),
    limit: (...args) => f.limits.push(args),
    on: (event, fn) => (hears[event] ??= []).push(fn),
    emit: f.emit,
    store: {
      get: (k) => values.get(k), set: (k, v) => values.set(k, v), remove: (k) => values.delete(k),
      files: { read: (p) => all.get(p) ?? null, write: (p, t) => all.set(p, t),
        list: (prefix) => [...all.keys()].filter((k) => k.startsWith(prefix)) },
    },
    env: {
      window: {
        open: (url) => { if (blocked) return null; f.opened.push(url); return {}; },
        location: { assign: (url) => f.went.push(url) },
        setTimeout: (fn) => timers.push(fn),
        clearTimeout: () => {},
      },
      document: { visibilityState: 'visible', hasFocus: () => true },
      navigator: { userAgent: 'Test' },
      fetch: async () => ({ ok: list !== null, text: async () => list }),
      now: () => 1000,
    },
  };
  f.ctx.on('launch', (app) => f.launched.push(app));
  return f;
}
