# Map: what is wired to what

Start here in a new session, with any tool. One page on purpose: it names the parts and where they meet.
Details live in the code's own header comments (`//!`) and in the files listed at the end. Change this page
only when a part is added, removed or moved. `scripts/check_map.py` fails when a path here no longer exists.

## The programs

```text
 sign-in ──starts──> launcherd ──starts──> tenfoot        the window on the TV
                      │     ▲                 │
                      │     └──JSON lines─────┘            pipe "tv-launcher-ui"
                      │     ▲
                      │     └──JSON lines── launcherctl    pipe "tv-launcher-ctl" (command line)
                      │
                      ├──starts, shows, closes──> browsers, players, games
                      └──asks──> the system: windows, network, media, keyboard, sign-in
```

| Program | Code | Job |
|---|---|---|
| `launcherd` | `crates/launcherd` | Everything that touches other programs or the system. Only it may (CONTRIBUTING.md rule 1). |
| `tenfoot` | `launcher/slint` | Draws the screens, moves the focus, sends requests. Works offline without the daemon. |
| `launcherctl` | `crates/launcherd/src/bin/launcherctl.rs` | The same requests from a command line. |
| shared library | `crates/core` | File formats, messages, themes, icons. No windows, no processes. |

Settings live in one folder: `%APPDATA%\tv-launcher` on Windows, `~/.config/tv-launcher` elsewhere
(`crates/core/src/config.rs`). `TV_LAUNCHER_CONFIG` moves it for tests.

## One button press

1. `launcherd` reads the remote or gamepad (`crates/launcherd/src/input`) and turns it into an action.
   Keyboard keys reach the window directly (`launcher/slint/src/core/input.rs`).
2. `launcher/slint/src/app/mod.rs` gives the action to the focus core (`launcher/slint/src/core/focus.rs`)
   and to the screen on top (`launcher/slint/src/screens/mod.rs` has the contract every screen follows).
3. OK on an app sends a message from `crates/core/src/protocol.rs`.
4. `crates/launcherd/src/supervisor.rs` starts the app, makes it fullscreen and watches it.
5. Home: the daemon closes the app and the window comes back.

## Where each feature lives

| Feature | On screen | In the daemon | Shared |
|---|---|---|---|
| Home screens | `launcher/slint/src/screens`, `launcher/slint/ui/screens` | | `crates/core/src/theme/shells.rs` |
| Colors and themes | `launcher/slint/src/skin.rs`, `launcher/slint/src/look.rs` (settings in each home screen's look; its fonts and shapes in `launcher/slint/ui/core/look`), `launcher/slint/src/screens/themes` | | `crates/core/src/skin.rs`, `crates/core/src/theme` |
| Files and the file picker | `launcher/slint/src/screens/files`, `launcher/slint/src/core/picker.rs` | `crates/launcherd/src/supervisor/files.rs` | `crates/core/src/files.rs` |
| Games | `launcher/slint/src/screens/games` | `crates/launcherd/src/supervisor/games.rs` | `crates/core/src/games` |
| Icons | `launcher/slint/src/data.rs`, `launcher/slint/src/screens/icons` | `crates/launcherd/src/supervisor/requests.rs` | `crates/core/src/icons` |
| Apps and rows | `launcher/slint/src/screens/add_app` | `crates/launcherd/src/registry.rs`, `crates/launcherd/src/library.rs` | `crates/core/src/apps.rs`, `crates/core/src/catalog.rs` |
| Starting and closing apps | `launcher/slint/src/app/daemon.rs` | `crates/launcherd/src/supervisor.rs`, `crates/launcherd/src/supervisor/background.rs`, `crates/launcherd/src/watchdog.rs` | `crates/core/src/browsers.rs` |
| Now playing | `launcher/slint/src/screens/now_playing.rs` | `crates/launcherd/src/media.rs` | `crates/core/src/protocol.rs` |
| Buttons and remotes | `launcher/slint/src/screens/buttons` | `crates/launcherd/src/input` | `crates/core/src/buttons.rs` |
| Network and Wi-Fi | `launcher/slint/src/screens/network` | `crates/launcherd/src/network.rs` | `crates/core/src/protocol.rs` |
| Voice | `launcher/slint/src/app/voice.rs` | `crates/launcherd/src/voice` | `crates/core/src/voice.rs` |
| On-screen keyboard | `launcher/slint/src/core/keyboard.rs` | | |
| Sounds | `launcher/slint/src/sounds.rs` | | `crates/core/src/config.rs` |
| Setup | `launcher/slint/src/screens/setup` | `crates/launcherd/src/setup.rs` | |
| Power, sleep timer and wake | `launcher/slint/ui/core/power.slint`, `launcher/slint/src/screens/settings` | `crates/launcherd/src/platform/power.rs`, `crates/launcherd/src/supervisor/sleep_timer.rs`, `crates/launcherd/src/platform/windows/wake.rs` | `crates/core/src/protocol.rs` |
| Resume a film | `launcher/slint/src/screens/files` | `crates/launcherd/assets/video-controls.lua`, `crates/launcherd/src/supervisor/films.rs` | |
| Backup and restore | `launcher/slint/src/screens/settings` | `crates/launcherd/src/supervisor.rs` | `crates/core/src/backup.rs` |
| TV edges | `launcher/slint/src/screens/themes`, `launcher/slint/ui/app.slint` | `crates/launcherd/src/supervisor.rs` | `crates/core/src/config.rs` |
| Phone remote | `launcher/slint/src/screens/settings/qr.rs` | `crates/launcherd/src/supervisor/phone.rs`, `crates/launcherd/assets/phone.html`, `crates/launcherd/src/platform/linux/hand.rs` | `crates/core/src/protocol.rs` |
| Paired phones | `launcher/slint/src/screens/settings/phones.rs` | `crates/launcherd/src/supervisor/phone_pairs.rs`, `crates/launcherd/src/supervisor/phone_door.rs` | `crates/core/src/protocol.rs` |
| Updates | `launcher/slint/src/screens/settings` | `crates/launcherd/src/update` | `crates/core/src/changelog.rs` |

Colours, sizes and durations come from `tokens.slint` files only; `scripts/check_tokens.py` enforces it.

## What another system needs (Linux, Android)

Everything above is written against traits. `crates/launcherd/src/platform/mod.rs` lists them;
`crates/launcherd/src/platform/fake` is the test version and the shortest example of each.

| To replace | Windows | Linux |
|---|---|---|
| Windows on screen, fullscreen, processes, sign-in, network, media, keyboard, app scan | `crates/launcherd/src/platform/windows` | `crates/launcherd/src/platform/linux` |
| Remote and gamepad reading | `crates/launcherd/src/input/windows.rs` | `crates/launcherd/src/input/linux.rs` |
| The two pipes | `crates/launcherd/src/ipc/pipe.rs`, `launcher/slint/src/link/pipe.rs` | `crates/launcherd/src/ipc/socket.rs`, `launcher/slint/src/link/pipe.rs` |
| Microphone | `crates/launcherd/src/voice/microphone.rs` | `crates/launcherd/src/platform/linux/sound.rs` |
| The window's few system calls | `launcher/slint/src/platform` | the same file |
| Setup scripts and the installer | `scripts/setup`, `installer` | `crates/launcherd/src/platform/linux/scripts.rs`, `installer/linux` |

Android TV replaces the same parts in `crates/launcherd/src/platform/android`; there the daemon is a thread of the app
(`launcher/android/src/lib.rs`), and `launcher/android/build.mjs` builds the package.

What works where, feature by feature: `docs/port-checklist.md`. The plans: `docs/linux-plan.md` and
`docs/android-tv-plan.md`; Android's app is `launcher/android`.

## Not part of the product

`launcher/ui` and `launcher/src-tauri` are the old web-based window, replaced by `launcher/slint`.
`spikes` holds trials.

## Which document answers what

| Question | File |
|---|---|
| Did we already talk about this? | run `python scripts/recall.py <words>` |
| What are the rules? | `CONTRIBUTING.md` |
| What already exists? | `docs/FEATURES.md` |
| What is left to do? | `docs/BACKLOG.md` |
| What works, and what was never tested on a device? | `docs/STATUS.md` |
| What exactly do two parts promise each other? | `docs/contracts.md` |
| Why was it decided? | `docs/decisions.md`, `docs/plan-amendments.md` |
| How is it tested? | `docs/testing.md` |
