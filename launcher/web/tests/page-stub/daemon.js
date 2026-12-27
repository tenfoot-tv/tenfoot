// A stand-in for daemon/index.js with the same shape: { send, start, ctx }.
export function createDaemon({ toInterface }) {
  const listeners = {};
  const answer = (message) => queueMicrotask(() => toInterface(JSON.stringify(message)));
  return {
    ctx: {
      store: { files: { read: (path) => (path === "/config/a.json" ? "{}" : null) } },
      on: (event, fn) => (listeners[event] ??= []).push(fn),
    },
    start: () => answer({ type: "early" }),
    send(json) {
      const { type, key = "powerOff" } = JSON.parse(json);
      answer({ type: "echo", of: type });
      if (type === "limitMe") listeners.limit?.forEach((fn) => fn({ key, values: {}, message: "" }));
    },
  };
}
