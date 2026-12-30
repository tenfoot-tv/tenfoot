// What shells read (docs/contracts.md §6). Shells get these through the hooks
// in ./hooks.ts and never fetch or start anything themselves.

/** A tile's icon, already resolved by the daemon (feature A order). */
export type TileIcon =
  | { kind: "image"; url: string }
  /** Last resort: a generated monogram tile. */
  | { kind: "monogram"; letters: string }
  /** A built-in symbol for launcher actions (settings, add, wallpaper ...). */
  | { kind: "symbol"; name: SymbolName };

export type SymbolName = "settings" | "add" | "picture" | "themes" | "power" | "usb";

export interface Tile {
  id: string;
  name: string;
  icon: TileIcon;
  /** Tile background, already contrast-checked against `foreground`. */
  background: string;
  foreground: string;
  size: "normal" | "large";
  /** An app tile starts an app; an action tile opens a launcher screen. */
  action: { kind: "app" } | { kind: "screen"; screen: ScreenName };
  running: boolean;
}

export type ScreenName = "settings" | "addApp" | "addRow" | "wallpaper" | "themes" | "setup";

export interface Row {
  id: string;
  title: string;
  tiles: Tile[];
}

export type WeatherKind = "clear" | "partlyCloudy" | "cloudy" | "rain" | "snow" | "storm" | "fog";

export interface WeatherDay {
  /** ISO date, local. */
  date: string;
  kind: WeatherKind;
  high: number;
  low: number;
}

export interface Weather {
  place: string;
  unit: "C" | "F";
  now: { temperature: number; feelsLike?: number; kind: WeatherKind; description: string };
  /** The next two days by the hour; missing in an older answer. */
  hours?: { time: string; kind: WeatherKind; temperature: number; night: boolean }[];
  /** Today first, five days. */
  days: WeatherDay[];
  /** When the answer was fetched (ISO). Old data is still shown, marked as old. */
  fetchedAt: string;
  stale: boolean;
  /** Open-Meteo licence credit (plan §4.12); shells must show it. */
  attribution: string;
}

export interface Status {
  network: "online" | "offline";
  /** A USB drive is plugged in. */
  usb: boolean;
}

export interface NowPlaying {
  source: string;
  title: string;
  artist?: string;
  artworkUrl?: string;
  playing: boolean;
}

export interface DisplaySettings {
  lite: boolean;
  reduceMotion: boolean;
  /** 1, 1.25 or 1.5 from the setup screen; the skin's scale multiplies it. */
  textScale: number;
}

/** What useDisplay() gives shells: the settings plus the text size on screen. */
export interface DisplayView extends DisplaySettings {
  /** The skin's textScale times the owner's `textScale` (what --text-scale-total holds). */
  textScaleTotal: number;
}
