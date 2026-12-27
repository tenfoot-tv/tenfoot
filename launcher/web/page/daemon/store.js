// Small JSON values and the virtual config folder, both in localStorage.
// What the browser refuses to keep (blocked or full) lives in memory for this visit.

const VALUE = 'tenfoot:value:';
const FILE = 'tenfoot:file:';

const clean = (path) => String(path).replace(/^\/?config(?:\/|$)/, '').replace(/^\/+/, '');

function openStorage(env) {
  try {
    const storage = env.window.localStorage;
    storage.getItem(VALUE);
    return storage;
  } catch {
    return null;
  }
}

/** `onUnsaved` is called each time the browser refuses to keep something. */
export function createStore(env, onUnsaved = () => {}) {
  const storage = openStorage(env);
  // key -> text, or null for something removed that localStorage could not remove.
  const memory = new Map();

  function read(key) {
    if (memory.has(key)) return memory.get(key);
    try {
      return storage?.getItem(key) ?? null;
    } catch {
      return null;
    }
  }
  /** False: kept for this visit only. */
  function write(key, text) {
    try {
      if (storage) {
        storage.setItem(key, text);
        memory.delete(key);
        return true;
      }
    } catch {
      // Full: memory keeps it.
    }
    memory.set(key, text);
    onUnsaved();
    return false;
  }
  function remove(key) {
    memory.delete(key);
    try {
      storage?.removeItem(key);
    } catch {
      memory.set(key, null);
    }
  }
  function keys() {
    const found = new Set();
    try {
      for (let i = 0; i < (storage?.length ?? 0); i++) found.add(storage.key(i));
    } catch {
      // Memory still answers.
    }
    for (const [key, text] of memory) if (text === null) found.delete(key); else found.add(key);
    return [...found];
  }

  return {
    get(key) {
      try {
        return JSON.parse(read(VALUE + key));
      } catch {
        return null;
      }
    },
    set: (key, value) => write(VALUE + key, JSON.stringify(value ?? null)),
    remove: (key) => remove(VALUE + key),
    // Names are relative to the config folder ('rows.json', 'apps/tv.json'); '/config/rows.json' is the same file.
    files: {
      read: (path) => read(FILE + clean(path)),
      write: (path, text) => write(FILE + clean(path), String(text)),
      remove: (path) => remove(FILE + clean(path)),
      list: (prefix = '') => keys()
        .filter((key) => key.startsWith(FILE + clean(prefix)))
        .map((key) => key.slice(FILE.length))
        .sort(),
    },
  };
}
