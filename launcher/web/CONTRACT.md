# Tenfoot in the browser: how the parts fit

The real interface (`launcher/slint`, compiled to wasm) draws on one canvas. Where the desktop app has `launcherd`,
the page has a small daemon in plain JavaScript modules. Both speak the same JSON messages:
`crates/core/src/protocol.rs` is the only source for their shape (`UiMessage` in, `DaemonMessage` out; camelCase, tagged
by `type`). `launcher/slint/src/link/offline.rs` shows how a daemon answers each one.

People open it and use it at once: no welcome text, no warnings, no accounts, no tracking, nothing sent to a server of
ours. Everything stays visible. When someone picks something a browser can't do, one plain sentence appears in place
(the interface's own `notice` message) and says what is needed; the page shows a link to get the app. No dialogs.

## Rust to page
`window.tenfoot` is made by `page/app.js` before the wasm starts:
- `send(json: string)`: one `UiMessage` from the interface.
- `readFile(path: string): Uint8Array | null`: a file of the virtual config folder (`/config/...`) or a bundled asset (`/assets/...`).
The wasm exports (`launcher/web/src/lib.rs`): `start(options_json)`, `receive(json)` (one `DaemonMessage`),
`theme_export(skin_json, shell, options_json): string`, `theme_import(code): string` (JSON, or throws a sentence).
For a finger: `touched(finger)`, `pull_start(axis, x, y): bool`, `pull_by(way): bool`, `pull_end()` (`launcher/slint/src/app/pull.rs`).
`read_screen()`: the screen in words as JSON (`Told` in the same file); `press(id)`: a screen reader chooses an item.
`add_letters(bytes, scripts)`: a font for writing systems the bundled ones lack (`launcher/slint/src/fonts.rs`).

## Daemon modules (`page/daemon/*.js`, ES modules, no libraries, no build step)
Each module: `export function create(ctx)` returning `{ handles: [message types], handle(message), start?(), stop?() }`.
`ctx`:
- `send(message)`: a `DaemonMessage` object to the interface.
- `store`: `get(key)`, `set(key, value)`, `remove(key)` (JSON values, survives a restart), and `files`: `read(path)` text or null,
  `write(path, text)`, `list(prefix)`; the virtual config folder, with the same file names and JSON as the desktop app (`crates/core/src/config.rs`).
- `on(event, fn)`, `emit(event, value)`: between modules. Events: `sound` (`{owner}`: one sound at a time, others stop),
  `playing` (now playing or null), `home`, `visible` (bool), `gesture`, `launch` (an app from `apps/<id>.json`).
- `limit(key, values?)`: shows the one-line sentence for a thing the browser can't do (`limits.js`).
- `native`: the wasm exports above, once started.
- `logos`, `asset(path)`: the bundled app logos (`logos.js`) and a bundled file's bytes, or null.
- `env`: `window`, `document`, `navigator`, `fetch`, `now()`; always use these, so Node tests can pass fakes.
Anything that opens a tab or an app link must run inside the person's key press or click (browsers block it otherwise):
the interface sends `launch` synchronously from the key event, so do not `await` before opening.

## Who owns what (edit only your own files)
| Part | Files | Messages |
|---|---|---|
| Core | `daemon/index.js`, `daemon/store.js`, `daemon/session.js` | ready, heartbeat, home, running, closeApp, display, network answer, visibility |
| Settings | `daemon/settings.js`, `daemon/defaults.js` | theme, shellSettings, uiSettings, saveApp, deleteApp, saveRows, renameApp, setApp*, *Row, moveApp, recentRow, icons, buttons, screenInset, setup, backup, restore |
| Tile pictures | `daemon/logos.js`: an app's logo, else a Tenfoot symbol, else its letters (settings.js saves them) | |
| Sites | `daemon/sites.js`, `daemon/games.js` | launch, addApp, installedApps, catalog, games |
| Radio and weather | `daemon/radio.js`, `daemon/weather.js` | radio, weather |
| Media | `daemon/media.js`, `daemon/levels.js`, `page/viewer.css` | files, media, visualiser, audioLevels, filmPosition, resumeFilm |
| Letters | `daemon/letters.js`: fetches a font from `site/letters/` when a name needs it; hears the words on screen as the event `words` | |
| Screen reader | `daemon/reader.js`: the screen in words over the picture (`read_screen()`, `press(id)`); looks after every message (the event `told`), key and tap, and tells the event `words` | |
| Input | `daemon/input.js`, `daemon/swipe.js` (what slides follows the finger; on a carousel a swipe is steps of the focus) | gives `input` messages; systemKeyboard |
| Limits | `daemon/limits.js` | power, sleepTimer, homeAfterWake, sleepScreenOnly, phoneRemote, phoneField, eject, autolaunch, shellMode, update, exitToDesktop, goToDesktop, screenMode, callForHelp, wifi, voice |
| Install, offline and new versions | `page/sw.js`, `page/renew.js`, `page/manifest.webmanifest`, `page/install.js`, `page/icons/` | |
| Page | `page/index.html`, `page/app.css`, `page/app.js` | |
| Rust | `launcher/web/Cargo.toml`, `src/`, `build.mjs`, and wasm paths in `launcher/slint/src`, `crates/core` | |
Tests: `launcher/web/tests/<file>.test.mjs`, run with `node --test "launcher/web/tests/*.test.mjs"`.

## Agreed while building
- The first `uiSettings` carries `screenMode: "sharedPc"`; without it the interface shows an offer a browser can't keep.
- Two parts write `config.json` (settings, limits): read it again right before every write.
- `sound` with another owner (also `sleepTimer`) means stop.
- `limit` events carry `{key, values, message}`. No app link for `closePage`, `desktop`, `updates`, `updateOffline`, `signIn`, `screenOnly`, `popupBlocked`, `appLink`, `storageBlocked`, `controllerPress`.
- Event `appSaved` (sites.js to settings.js): an app was added, so it needs a picture.
- `app.js` asks three times for a file that does not arrive, and loads the page again at most twice when a module is missing.
- Keys in `config.json` you don't know are kept. App links are saved as `{kind: "program", command: "steam://…"}`; settings must accept them.
- `Nav.web` is true in the browser (`Nav.linux` is too). "A program or shortcut" takes an app link there; `installed` in a catalog answer lists the Windows apps that have a link of their own, so they can be added.
- `resources/catalog.json` is bundled as `page/assets/catalog.json`.
- Event `mediaControl` (media.js to radio.js): the now playing buttons, `play`, `pause`, `playPause`, `stop`. Weather: weather.js writes `/config/weather.json`, then `configChanged {what: "config"}`; the interface never fetches it itself.
- `window.tenfoot.atHome(bool)` (optional): the wasm calls it when the interface arrives on or leaves its home screen with nothing open; app.js emits `atHome` in the daemon, and input.js uses it instead of counting. Setup messages `inputTest`, `inputDevices`, `saveInputMap` are answered by settings.js, which sends `inputMap {remappedKeys}` after a change.
- Event `filePicture` (`{path, bytes}`, media.js to app.js): the newest picture, served by `readFile` under that path. `icons {action: browse}` is answered by media.js only.
- Event `press` (input.js): every controller press. If a listener returns `true` from `ctx.wake?.()`, the press only woke a darkened page: input.js calls `ctx.wake?.()` before passing on any controller press and drops the press when it returns `true`. limits.js sets `ctx.wake`.
- Limit `controllerPress` ("Press OK on a keyboard or tap the screen to open this."): used by sites.js and media.js instead of `popupBlocked` when `ctx.lastInput === "pad"` (input.js keeps `ctx.lastInput` as `"pad"` or `"key"`). No app link.
- A config file that exists but does not parse is never overwritten.
- `store.files.remove(path)` exists; `rows.json` and `/config/rows.json` are the same file; `list()` gives names without `/config/`. Parts emit `launch {id}` only: session.js sends the states and returns Home after 2 s if the page never got hidden. Answers go out right after the interface's `send` ends, never during it.
- Event `chosenFile` (`{path, answer}`, settings.js to media.js): media.js calls `answer(file)` with the File the person chose, or null.
- `readFile` with a path ending in `/` answers with a JSON list of the names in that folder.
- `ctx.visitFiles` (settings.js): a Map from relative path to text for files whose stored copy is damaged; readers look there first.
