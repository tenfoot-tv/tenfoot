# Seven new features: skeletons (owner, 18 December 2026)

The owner picked these from a feature survey (sleep timer, power menu, home after wake, phone remote, resume a
film, fit to the TV's edges, backup). First step: **bare skeletons only**, one branch, no polish. A skeleton is
the types, the messages, an empty or minimal screen wired into navigation, and `todo` notes where the real work
goes; it compiles and passes `cargo check`, but is not tested on a TV and not merged into `main` until the owner
says. Read `CONTRIBUTING.md`, `AGENTS.md`, `docs/MAP.md` and `docs/FEATURES.md` first.

## Ground rules for this work

- Branch: `feature-skeletons`, off `slint-rebuild`. One commit per feature, message in plain words, no tool
  names, no co-author lines.
- Rule 1: only the daemon (`crates/launcherd`) touches other programs, power, sleep and the system. The UI
  (`launcher/slint`) sends a message and shows the answer.
- New messages go in `crates/core/src/protocol.rs` (`UiMessage`, `DaemonMessage`). `docs/contracts.md` changes
  only through the owner: list the new messages at the end of this file instead.
- Every colour, size and duration from `tokens.slint`. Screens use the shared parts in `launcher/slint/ui/core/`
  and the look of the home screen in use (`src/look.rs`), like the Settings pages do.
- Blue Bar, Estuary (Kodi) and Crossbar (PS3) copy their originals: add no new buttons to them beyond the one
  place each feature names.
- Unsafe Rust only in `crates/launcherd/src/platform/`, each block with a `SAFETY` comment. Windows only for
  now; keep the call behind the `platform` module.
- A new screen is registered like the others in `launcher/slint/src/screens/mod.rs`; copy `screens/network`
  for a list screen, `screens/settings` for a settings line.

## 1. Sleep timer

- What: "Turn off in 30 / 60 / 90 minutes / Off". At the end: stop what plays, go Home, then sleep the PC or
  only the screen (a setting).
- UI: a line in Settings, General, and in the power menu (2). A small "Sleeping in 12 min" note on Home.
- Daemon: a timer in the supervisor; at zero, the same path as the power menu's Sleep.
- Messages: `UiMessage::SleepTimer { minutes: Option<u32> }`, `DaemonMessage::SleepTimer { ends_at: Option<..> }`.

## 2. Power menu

- What: Sleep, Restart, Shut down, Close Tenfoot, Cancel. Each asks once ("Shut down this PC?"), focus on Cancel.
- UI: one shared menu (`ui/core/`), opened by every home screen's power button (today it opens Settings) and by
  holding the remote's power-like key if one exists.
- Daemon: `platform::power` with `sleep()`, `restart()`, `shut_down()` (Windows: `SetSuspendState`,
  `ExitWindowsEx` or `shutdown.exe /s /t 0`). Never on a build PC: behind `TV_LAUNCHER_LAPTOP_TEST` it only logs.
- Messages: `UiMessage::Power(PowerAction)`.

## 3. Home after the PC wakes

- What: when Windows resumes from sleep, Tenfoot comes to the front on its home screen.
- Daemon: listen for resume (`WM_POWERBROADCAST` / `PBT_APMRESUMEAUTOMATIC` on a hidden window, or
  `RegisterSuspendResumeNotification`) in `platform`, then the watchdog's existing "bring home back" path.
  A setting to turn it off (Settings, General).
- Messages: none new; reuses going Home.

## 4. Phone as keyboard and remote

- What: Settings shows a QR code and a 4-digit pairing code. The phone opens a small page on the home network
  with a text box (sends typed text to the focused field) and arrows, OK, Back, Home.
- Daemon: a tiny HTTP server on the local network only, off by default, started from Settings, stopped after
  10 minutes idle; the pairing code is required on every request. It feeds the same input path as the remote
  (`crates/launcherd/src/input`), never synthetic Windows input. (Changed for 0.3.0: inside an app the daemon
  presses real keys and moves the real pointer, `platform/windows/hand.rs`, only while the phone remote is on.)
- UI: the QR screen (QR code drawing already exists for the Ko-fi code in Settings).
- Messages: `UiMessage::PhoneRemote { on: bool }`, `DaemonMessage::PhoneRemote { url, code }`.
- Needs the owner's OK before it ships: it opens a port on the home network.

## 5. Resume a film where you left off

- What: Tenfoot's own film player remembers where each file stopped and offers "Resume from 42:10 / Start over".
- Daemon: `crates/launcherd/src/player.rs` passes `--no-resume-playback` on purpose; the skeleton keeps a small
  position file (path, seconds, date; the last 200 films) and starts mpv with `--start=<seconds>` when chosen.
- UI: the choice before the film starts (`screens/player`).

## 6. Fit to the TV's edges

- What: a calibration screen with corner arrows; Left/Right/Up/Down shrink the whole UI inward until all four
  corners show. Saved per PC. Never changes Windows display settings.
- UI: one inset (`Tokens.screen-inset`, a length) applied by the app window around every screen; the
  calibration screen in Settings, Look.
- Config: `screenInset` in config.json (core `config.rs`).

## 7. Back up and restore the setup

- What: save rows, tiles, tile pictures, settings and themes to one file (USB stick or a folder), and restore it.
  Browser sign-ins and the settings code's hash stay out.
- Daemon: zip the config folder's chosen files (it owns config.json); restore replaces them after a confirm and
  restarts the UI.
- UI: two lines in Settings, General ("Save a backup", "Restore a backup"), using the existing folder picker
  (`core/browser.rs`).
- Messages: `UiMessage::Backup { to }`, `UiMessage::Restore { from }`, an answer with what was saved or what
  went wrong and how to fix it.

## New messages (for the owner to add to `docs/contracts.md`)

UI to daemon

- `Power(PowerAction)` with action Sleep, Restart, ShutDown or Close.
- `SleepTimer { minutes: Option<u32> }` with None to cancel.
- `HomeAfterWake { on: bool }` changes the preference. Wake itself reuses Home.
- `SleepScreenOnly { on: bool }` chooses screen power instead of PC sleep.
- `FilmPosition { path: String }` asks where a video stopped.
- `ResumeFilm { path: String, seconds: u64 }` opens a checked local video at this position.
- `Backup { to: String }` and `Restore { from: String }` use folders.
- `ScreenInset { pixels: u32 }` saves the TV margin.
- `PhoneRemote { on: bool }` starts or stops pairing.
- `PhoneField { field: Option<PhoneField> }`, only while the phone remote is on: the open text field (`key`, `title`,
  `text`, `secret`) when it opens, changes or closes. A password field is `secret` and its text is never sent.

Daemon to UI

- `SleepTimer { ends_at: Option<u64> }` in Unix seconds, None when off.
- `SleepScreenOnly { on: bool }` reports the saved choice.
- `HomeAfterWake { on: bool }` reports the saved preference.
- `FilmPosition { path: String, seconds: u64 }`, zero for a new film.
- `ScreenInset { pixels: u32 }` reports the margin on startup and after saving.
- `BackupResult { ok: bool, message: String }` reports either operation.
- `PhoneText { text: String }` is the open Tenfoot text field's whole text, as typed on the phone. Buttons reuse Input.
- `PhoneKey { key: Type | Done }` opens the focused text field, or finishes typing.
- `PhoneRemote { url: String, code: String }` gives the pairing address and four digits.
