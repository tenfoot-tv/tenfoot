// The wizard's only way to the outside world (CONTRIBUTING.md rule 1: the UI never
// installs, reads disks or starts programs; the daemon does). Two
// implementations: the daemon link (Tauri app) and a mock (browser preview,
// picture check), chosen by setupApi().

import { stores } from "../core/data/store";
import { link } from "../core/link";
import { createMockSetupApi } from "./mock";
import type {
  AppEntry,
  AutolaunchRequest,
  AutolaunchStatus,
  DaemonMessage,
  SetupEvent,
  SetupRequest,
  SetupResults,
} from "../core/protocol";

export type SetupKind = SetupRequest["kind"];
export type RequestOf<K extends SetupKind> = Extract<SetupRequest, { kind: K }>;

/** How an app window ended when it was opened for signing in. */
export type OpenOutcome = { ok: true } | { ok: false; message: string };

export interface SetupApi {
  call<K extends SetupKind>(request: RequestOf<K>): Promise<SetupResults[K]>;
  onEvent(listener: (event: SetupEvent) => void): () => void;
  /** Existing message saveApp; the daemon fetches the icon itself (feature A). */
  saveApp(app: AppEntry): void;
  /** Existing message launch; resolves when the launcher is back home. */
  openApp(appId: string): Promise<OpenOutcome>;
  /** Existing message autolaunch; resolves with the daemon's status answer. */
  autolaunch(action: AutolaunchRequest["action"]): Promise<AutolaunchStatus | null>;
}

/** Waits this long for an answer before calling it a failure. */
const TIMEOUT_MS: Partial<Record<SetupKind, number>> = {
  install: 15 * 60_000,
  selfTest: 90_000,
};
const DEFAULT_TIMEOUT_MS = 30_000;
/** Signing in can take a while; after this the wizard stops waiting. */
const OPEN_APP_TIMEOUT_MS = 30 * 60_000;

/** The real adapter over the daemon link (`setup` / `setupReply` / `setupEvent`). */
export function createLinkSetupApi(): SetupApi {
  const daemon = link();
  const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  const listeners = new Set<(e: SetupEvent) => void>();
  let nextId = 1;

  daemon.onMessage((m) => {
    if (m.type === "setupEvent") for (const l of listeners) l(m.event);
    if (m.type === "setupReply") {
      const p = pending.get(m.id);
      if (!p) return;
      pending.delete(m.id);
      if (m.ok) p.resolve(m.result);
      else p.reject(new Error(m.message));
    }
  });

  return {
    call(request) {
      const id = nextId++;
      return new Promise((resolve, reject) => {
        const timer = window.setTimeout(() => {
          if (pending.delete(id)) reject(new Error("Tenfoot's helper did not answer."));
        }, TIMEOUT_MS[request.kind] ?? DEFAULT_TIMEOUT_MS);
        pending.set(id, {
          resolve: (v) => {
            window.clearTimeout(timer);
            // The daemon answers each request kind with that kind's result (SetupResults).
            resolve(v as never);
          },
          reject: (e) => {
            window.clearTimeout(timer);
            reject(e);
          },
        });
        daemon.send({ type: "setup", id, request });
      });
    },
    onEvent(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    saveApp(app) {
      daemon.send({ type: "saveApp", app });
    },
    openApp(appId) {
      return new Promise((resolve) => {
        let left = false;
        const finish = (outcome: OpenOutcome) => {
          offState();
          offLink();
          window.clearTimeout(timer);
          resolve(outcome);
        };
        const offState = stores.session.subscribe(() => {
          const s = stores.session.get();
          if (s.name !== "home") left = true;
          else if (left) finish({ ok: true });
        });
        const offLink = daemon.onMessage((m: DaemonMessage) => {
          if (m.type === "launchFailed" && m.appId === appId) finish({ ok: false, message: m.message });
        });
        const timer = window.setTimeout(() => finish({ ok: false, message: "The app did not come back." }), OPEN_APP_TIMEOUT_MS);
        daemon.send({ type: "launch", appId });
      });
    },
    autolaunch(action) {
      return new Promise((resolve) => {
        const off = daemon.onMessage((m) => {
          if (m.type !== "autolaunch") return;
          off();
          window.clearTimeout(timer);
          resolve(m.status);
        });
        const timer = window.setTimeout(() => {
          off();
          resolve(null);
        }, DEFAULT_TIMEOUT_MS);
        daemon.send({ type: "autolaunch", action });
      });
    },
  };
}

let current: SetupApi | null = null;

/** The Tauri app has a daemon; a plain browser (preview, picture check) gets the mock. */
export function setupApi(): SetupApi {
  if (!current) current = "__TAURI_INTERNALS__" in window ? createLinkSetupApi() : createMockSetupApi();
  return current;
}

/** For tests and for the lead's hook-up. */
export function setSetupApi(api: SetupApi): void {
  current = api;
}
