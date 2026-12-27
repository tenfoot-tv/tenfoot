// How the theme screens talk to the daemon (CONTRIBUTING.md rule 1: the daemon is the
// only writer of config files). Typed so the screens never build messages.
//
// The launcher window uses the daemon adapter: `theme {save, reset, shell,
// export, import}` out; `skin`, `themeCode` and `themeError` back. The browser
// preview and the picture check use the mock, which answers with the same
// rules and messages as the Rust code.

import { setActiveShell } from "../core/activeShell";
import { link } from "../core/link";
import type { DaemonMessage, UiMessage } from "../core/protocol";
import type { SkinV1 } from "../core/skin";
import { themeState } from "./apply";
import { decodeThemeCode, encodeThemeCode } from "./code";
import { validateSkin } from "./validate";

export type ThemeResult = { ok: true; message: string } | { ok: false; message: string };

export interface ThemeAdapter {
  /** The owner's skin for the active shell, or null for the shell's own. */
  current(): Promise<SkinV1 | null>;
  /** Save the skin and make it the active one. */
  save(skin: SkinV1): Promise<ThemeResult>;
  /** Back to the shell's own skin. */
  reset(): Promise<ThemeResult>;
  /** Switch the look; the skin goes back to that look's own. */
  setShell(shellId: string): Promise<ThemeResult>;
  exportCode(skin: SkinV1): Promise<{ ok: true; code: string } | { ok: false; message: string }>;
  /**
   * Read a pasted code. `applied`: the daemon has already saved it and made it
   * the active skin; otherwise call save() with the skin to use it.
   */
  importCode(code: string): Promise<{ ok: true; skin: SkinV1; message: string; applied: boolean } | { ok: false; message: string }>;
}

/** How long the daemon may take to answer a theme request. */
const ANSWER_MS = 10_000;
const NO_ANSWER = "Tenfoot's helper did not answer. Please try again.";

/**
 * Waits for the first daemon message `pick` accepts (returns a value for),
 * or null after ANSWER_MS.
 */
function answer<T>(pick: (m: DaemonMessage) => T | undefined): Promise<T | null> {
  return new Promise((resolve) => {
    const off = link().onMessage((m) => {
      const value = pick(m);
      if (value === undefined) return;
      off();
      window.clearTimeout(timer);
      resolve(value);
    });
    const timer = window.setTimeout(() => {
      off();
      resolve(null);
    }, ANSWER_MS);
  });
}

type Outcome = { ok: true; skin: SkinV1 | null } | { ok: false; message: string };

/** The daemon's answer to a theme change: the new `skin`, or a `themeError`. */
const skinOrError = (m: DaemonMessage): Outcome | undefined =>
  m.type === "skin" ? { ok: true, skin: m.skin } : m.type === "themeError" ? { ok: false, message: m.message } : undefined;

/** The launcher window: every change is a `theme` message; the daemon writes the files. */
export function createDaemonThemeAdapter(): ThemeAdapter {
  // The daemon sends `skin` on ready and after every change; keep the latest.
  let latest: { skin: SkinV1 | null } | null = null;
  link().onMessage((m) => {
    if (m.type === "skin") latest = { skin: m.skin };
  });
  const change = async (message: UiMessage, done: string): Promise<ThemeResult> => {
    const pending = answer(skinOrError);
    link().send(message);
    const result = await pending;
    if (!result) return { ok: false, message: NO_ANSWER };
    return result.ok ? { ok: true, message: done } : result;
  };
  return {
    async current() {
      if (latest) return latest.skin;
      const result = await answer((m) => (m.type === "skin" ? m.skin : undefined));
      return result ?? null;
    },
    save: (skin) => change({ type: "theme", action: "save", skin }, "Saved. The new colours are in use."),
    reset: () => change({ type: "theme", action: "reset" }, "The colours are back to the look's own."),
    setShell: (shell) => change({ type: "theme", action: "shell", shell }, "The new look is in use."),
    // The daemon exports the saved skin: changes not saved yet are not in the code.
    async exportCode() {
      const pending = answer((m) =>
        m.type === "themeCode" ? { ok: true as const, code: m.code } : m.type === "themeError" ? { ok: false as const, message: m.message } : undefined,
      );
      link().send({ type: "theme", action: "export" });
      return (await pending) ?? { ok: false, message: NO_ANSWER };
    },
    async importCode(code) {
      const pending = answer(skinOrError);
      link().send({ type: "theme", action: "import", code: code.trim() });
      const result = await pending;
      if (!result) return { ok: false, message: NO_ANSWER };
      if (!result.ok) return result;
      const skin = result.skin ?? themeState.get().shellDefault;
      if (!skin) return { ok: false, message: NO_ANSWER };
      return { ok: true, skin, applied: true, message: `The theme "${skin.name}" is now in use.` };
    },
  };
}

const STORE_KEY = "tvl-mock-skin";

/** A file name like theme::slug in Rust. */
export function skinFileName(name: string): string {
  const s = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40).replace(/-+$/, "");
  return s || "theme";
}

export function createMockThemeAdapter(): ThemeAdapter {
  const read = (): SkinV1 | null => {
    try {
      const text = localStorage.getItem(STORE_KEY);
      const skin = text ? (JSON.parse(text) as SkinV1) : null;
      return skin && validateSkin(skin).length === 0 ? skin : null;
    } catch {
      return null;
    }
  };
  return {
    async current() {
      return read();
    },
    async save(skin) {
      const problems = validateSkin(skin);
      if (problems.length) return { ok: false, message: `This theme cannot be used: ${problems.join("; ")}.` };
      localStorage.setItem(STORE_KEY, JSON.stringify(skin));
      link().send({ type: "theme", action: "set", skin: skinFileName(skin.name) });
      // A skin for another look switches the look too, as theme::set_active_skin does.
      if (document.documentElement.dataset.shell && skin.shell !== document.documentElement.dataset.shell) {
        return this.setShell(skin.shell);
      }
      return { ok: true, message: "Saved. The new colours are in use." };
    },
    async reset() {
      localStorage.removeItem(STORE_KEY);
      link().send({ type: "theme", action: "reset" });
      return { ok: true, message: "The colours are back to the look's own." };
    },
    async setShell(shellId) {
      if (read()?.shell !== shellId) localStorage.removeItem(STORE_KEY);
      // App switches at once; the address keeps the choice for a reload of the preview.
      const q = new URLSearchParams(location.search);
      q.set("shell", shellId);
      history.replaceState(null, "", `${location.pathname}?${q}`);
      setActiveShell(shellId);
      return { ok: true, message: "The new look is in use." };
    },
    async exportCode(skin) {
      return encodeThemeCode(skin);
    },
    async importCode(code) {
      const result = await decodeThemeCode(code);
      if (!result.ok) return result;
      let message = `This code has the theme "${result.skin.name}".`;
      if (result.skin.wallpaper.ref.startsWith("pack:")) {
        message += " Its picture comes with a theme pack, so a built-in picture is shown until the pack is added.";
      }
      return { ok: true, skin: result.skin, message, applied: false };
    },
  };
}

let current: ThemeAdapter | null = null;

/** For the Tauri bridge, once the protocol has the theme messages. */
export function setThemeAdapter(next: ThemeAdapter): void {
  current = next;
}

export function themeAdapter(): ThemeAdapter {
  if (!current) current = createMockThemeAdapter();
  return current;
}
