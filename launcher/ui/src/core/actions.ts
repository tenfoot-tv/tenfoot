// What choosing a tile does. Shells call openTile(); they never start
// anything themselves (CONTRIBUTING.md rule 1: only the daemon starts programs).

import { link } from "./link";
import { createStore, stores } from "./data/store";
import type { ScreenName, Tile } from "./data/types";

/** The launcher screen shown over the home screen, if any. */
export const screen = createStore<ScreenName | null>(null);

export function openTile(tile: Tile): void {
  // An app is already starting: a second OK must not start another (one app at a time).
  if (stores.session.get().name === "launching") return;
  if (tile.action.kind === "app") link().send({ type: "launch", appId: tile.id });
  else screen.set(tile.action.screen);
}
