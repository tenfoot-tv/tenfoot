# Real-app launch test, 8 December 2026 (the owner's gaming desktop)

A short, repeated test of starting real apps from Tenfoot, on the owner's own PC (Windows 11 Pro), with the
owner's permission to open and close real apps. **A baseline only (CONTRIBUTING.md rule 6): the Wyse decides.**
The intended behaviour is in `app-launch-behaviour.md`.

## How it was run

- Release build of this branch: `launcherd`, `launcherctl`, `tenfoot.exe`. The daemon ran only with
  `TV_LAUNCHER_LAPTOP_TEST=1`, `TV_LAUNCHER_WINDOWED=1` and a fresh temporary `TV_LAUNCHER_CONFIG`.
- **Adding** went through the daemon as the UI does it. A first daemon ran without a UI, and the script
  spoke the UI protocol on `\\.\pipe\tv-launcher-ui`: `installedApps` (the scan: 318 apps, 48 of them
  Store apps, in about 0.8 s), then `addApp` per tile with the scanned target, or `catalog add` for Steam
  Big Picture. Every add answered `appAdded ok`.
- **Launching**: a second daemon with `tenfoot.exe`, then per app, three times: `launcherctl launch <id>`,
  wait for state `app`, check the new processes, wait 4 s and look at the front window, `launcherctl
  launch <id>` again (rounds 2 and 3, the second-launch check), `launcherctl inject home`, wait for
  `home`, check that Tenfoot is in front and the app's processes are gone. Nothing was sent to the
  desktop. Checks were read-only (process list, window list, `launcherctl status`, Tenfoot's
  `TENFOOT_TEST_STATE` file).
- **Closing**: after each app's three rounds, the script closed only processes that did not exist at the
  start and belong to the app (name and path): WM_CLOSE first (`CloseMainWindow`), then ended the
  process if it stayed. In the final run WM_CLOSE was always enough.
- **The session was disconnected** (`quser`: `Disc`; the owner was away). Windows then reports no
  foreground window at all. "In front" is therefore the **front-most visible, uncloaked window in
  z-order**, not the foreground. That is a weaker check: the Wyse (or this PC with someone at it) must
  confirm the foreground and keyboard focus.

## The test set

| App | Kind | How it was added |
|---|---|---|
| Stremio | `.lnk` (Start menu) | scan → `addApp` |
| Character Map | `.exe` (`charmap.exe`) | `addApp` program |
| Calculator | Store app | scan → `addApp` |
| Spotify | Store app | scan → `addApp` |
| FreeCAD Wiki | `.url` (web) | scan → `addApp` |
| YouTube TV | website tile, full screen | `addApp` website |
| YouTube Music | web app window (PWA mode, `windowMode: app`) | `addApp` website |
| Steam Big Picture | `.exe` with options (`steam.exe -bigpicture`), game launcher | `catalog add` |
| Battle.net | `.lnk`, game launcher (stub hands over) | scan → `addApp` |
| Epic Games Launcher | `.lnk`, game launcher (stub hands over) | scan → `addApp` |

No installed PWAs were found (`Get-StartApps` lists none), so PWA mode is a website tile with
`windowMode: app`. Steam, Battle.net, Epic, Spotify, Stremio and Edge were not running before the test.
Chrome (the owner's) was.

## Results (final run, with the fix below; times from the request)

| App | Launch (×3) | In front (z-order) | Home → home, Tenfoot in front | Second launch while open | App closed by Home |
|---|---|---|---|---|---|
| Stremio | PASS 1.5 / 1.2 / 1.2 s | PASS ×3 | PASS 0.8 / 0.3 / 0.5 s | refused: "Another app is still open or starting." | PASS (0 left) |
| Character Map | PASS 0.8 / 0.5 / 0.5 s | PASS ×3 | PASS 0.5 s ×3 | refused (same message) | PASS |
| Calculator | **FAIL** ×3: 20 s time-out, "The app did not open…" | FAIL | PASS (already home) | not reached | PASS (ended at the time-out) |
| Spotify | #1 PASS 0.9 s; #2, #3 **FAIL** (20 s time-out) | #1 PASS ("Spotify Premium") | #1 PASS after 8.6 s (forced home); #2, #3 PASS | not reached | **NO**: 7 processes left (laptop-test mode, see below) |
| FreeCAD Wiki (`.url`) | **FAIL** ×3: 20 s time-out | FAIL | PASS (already home) | not reached | the page opened as a tab in the owner's running Chrome |
| YouTube TV | PASS 0.9 / 0.6 / 0.6 s | PASS ×3 ("YouTube TV") | PASS 2.5 / 0.9 / 0.8 s | refused | PASS |
| YouTube Music (PWA) | PASS 0.7 / 0.5 / 0.7 s | PASS ×3 (in an earlier run, Edge welcome tabs came first: see 5) | PASS 0.9 s ×3 | refused | PASS |
| Steam Big Picture | PASS 0.8 s ×3 | PASS ×3 (updater window, then "Steam Big Picture Mode") | PASS 4.2 s ×3 (WM_CLOSE ignored, tree ended after 3 s) | refused | PASS |
| Battle.net | PASS 2.6 / 3.1 / 2.8 s | PASS ×3 ("Battle.net Login") | PASS 4.1 / 3.9 / 3.9 s (tree ended after 3 s) | refused | PASS |
| Epic Games Launcher | state `app` after 1.0 s, then home by itself | FAIL ×3 | PASS (already home) | not reached | PASS (it had ended) |

Before the fix (two full runs): Spotify failed all three rounds within 0.4 to 1.4 s with "The app closed
before it opened. Try again." while its window opened anyway behind Tenfoot, and 7 Spotify processes
were left running. The other rows were the same as above.

Raw logs (per step, with the daemon's log) stayed on the test PC; they name local paths.

## Failures and their causes

1. **Fixed: a Store app that hands over is reported as "closed before it opened"** (Spotify). Activation
   returns a Spotify process that starts the real one and ends with code 0 before any window exists. The
   real process is outside the job. The run loop counted the end of the started process as the app's
   exit while launching, because only a non-empty tree counted as "still starting". For shortcuts and
   Store apps the window may come from outside the tree (the contracts and `fullscreen.rs` already say so).
   *Fix:* while a shortcut or Store app launches, an empty tree is not an exit. The 20 s launch time-out
   still catches one that never shows a window (`supervisor.rs`, two tests in `tests/run_loop.rs`).
   After the fix, Spotify's window was found and put in front in 0.9 s.
2. **Not a Tenfoot bug here: Epic Games Launcher quits by itself.** Epic's own log says
   `RequestExit(... PlatformPreInit.ResolutionTooLow)`: the disconnected session's screen is too small
   for it. It quit the same way when started as a plain program (`Win32` or `Win64` `.exe`, all children
   inside the job). Tenfoot handled it correctly (the app ended, so home). **Needs a connected screen.**
3. **Not decidable here: Calculator (and probably every UWP app) shows no usable window.** Activation
   works and `CalculatorApp.exe` starts, but its window is shell-cloaked (`DWMWA_CLOAKED` = 2) and
   129×36. Tenfoot rightly ignores cloaked and tiny windows, so it times out after 20 s with "The app did
   not open". Most likely the disconnected session (the shell does not show UWP frames). **Needs a
   connected session or the Wyse.** If it repeats there, the cause is in how UWP frames are matched
   (frame window of `ApplicationFrameHost.exe`, uncloaked late).
4. **Fixed after the test (owner decision, 8 Dec): a web `.url` opened in the default browser, which may already run** (FreeCAD Wiki). Adding a `.url` whose address is http(s) now makes a full-screen website tile with its own profile (`library.rs`, `web_address`); other `.url` files (for example `steam://`) stay shortcuts. The
   page became a new tab in the owner's running Chrome. No new window, so a 20 s time-out and "The app
   did not open". The tabs were left in the owner's Chrome. Even with the browser closed, the `.url`
   would run in the browser's normal profile (rule 2). See `app-launch-behaviour.md`, notes 1 and 3.
   **Not fixed** (a decision: e.g. turn a web `.url` into a website tile when it is added).
5. **Edge signs new profiles in and opens extension welcome tabs.** In the first full run, YouTube Music's
   new profile opened extension pages ("Adblock for Youtube", "Tampermonkey", from "Personal - Microsoft
   Edge") that came in front of the app for a moment. In the final run (profiles already created) it did
   not happen. Edge seems to sign each new `--user-data-dir` in with the Windows account and sync its
   extensions. **Not fixed**; on the Wyse with a local account it may not happen.
   Worth a look: `--no-first-run` alone does not stop sync.
6. **Already-running behaviour (Spotify #2, #3) is unspecified.** In laptop-test mode Home could not close
   Spotify's window (it belongs to a process outside the tree, so laptop-test mode refused). The daemon
   went home after 8 s and left Spotify running. The next launch re-activated the running copy: no new
   window, so a 20 s time-out and "The app did not open". In normal mode WM_CLOSE goes to that window.
   Whether Spotify then quits or hides in the tray is a **device test**. What a launch should do with an
   app that already runs (focus it?) is not decided anywhere.
7. **A risk seen in the code, not in this test:** a `.lnk` is started through `ShellExecuteExW` and is put
   in the job only after it already runs, so a child it starts at once can escape the tree (unlike a
   program, which starts suspended). Battle.net's processes did end with its tree here. A launcher that
   escapes and keeps a tray process could survive Home. **Not fixed** (bigger: resolve the `.lnk` target
   and start it suspended in the job, like a program).
8. Minor: "Add an app" hides shortcuts whose names contain "website", "support" or "help"
   (`is_helper_shortcut`), so a real app with such a name is not offered.

## What only the Wyse (or a connected screen) can answer

- Foreground and keyboard focus after launch and after Home (here only z-order could be read).
- Calculator and other UWP Store apps; Epic Games Launcher at a real resolution.
- F11 and borderless full screen. Here F11 was never sent ("the window is not in front"), so Battle.net
  stayed windowed.
- Whether Home really closes Spotify and Battle.net (WM_CLOSE to windows outside the tree is refused in
  laptop-test mode), and what tray apps do.
- Steam Big Picture on first run with a controller; Edge sign-in on a local account.

## Add-on: more full-screen web apps and web-app windows (same evening)

The owner asked for more full-screen browser tiles and PWAs, because many people use them as light
utilities. Same method and rules as above: added with `addApp` over the UI pipe, three rounds each,
read-only checks. The final daemon build includes the fix.

**Installed PWAs (`--app-id`): not tested.** The PWAs on this PC are Chrome's preinstalled Google apps
in the owner's own Chrome profile (no Start-menu shortcuts, so the scan does not offer them). The owner
asked not to open PWAs that hold personal or work data. A PWA could only have been installed into a
separate test profile with clicks (synthetic input) or a browser policy (registry), and both are ruled
out, so this path was skipped. Two findings from the code:
- `installedAppId` (`--app-id`) always runs in Tenfoot's own new profile folder (`--user-data-dir` per
  tile), where no PWA is installed. So a tile pointing at a PWA installed in the user's normal browser
  profile cannot work as written.
- Nothing in the product sets `installedAppId`: the scan, the catalog and the UI all leave it out.
  The installed-PWA path is unreachable and untested. Needs a decision (open the user's own profile
  for PWAs, or install into Tenfoot's profile) before it can be tested.

**The utility sites, as tiles instead.** All no-sign-in, all in **Chrome** with a fresh separate profile.
Chrome, not the default Edge, because the first run showed Edge signing new test profiles in to the
Windows account and syncing extensions; Chrome's new profiles do not sign in. The owner's own running
Chrome was never touched: cleanup matched only processes whose command line names Tenfoot's profile
folder. The five test profiles were deleted afterwards.

| Tile | Mode | Launch (×3) | In front (z-order) | Window vs monitor | Home → Tenfoot in front | Second launch | Closed |
|---|---|---|---|---|---|---|---|
| Time.is (clock) | full screen (`--app --start-fullscreen`) | PASS 0.9 / 0.6 / 0.4 s | PASS ("Time.is …") | 540×1118 at 0,0 = monitor: fills | PASS 0.9 / 0.6 / 0.6 s | refused | PASS |
| Merry Sky (weather) | full screen | PASS 0.4 / 0.4 / 0.6 s | PASS | fills | PASS 0.6 / 0.6 / 0.4 s | refused | PASS |
| Desmos scientific calculator | full screen | PASS 0.4 / 0.6 / 0.6 s | PASS | fills | PASS 0.7 / 0.4 / 0.4 s | refused | PASS |
| Excalidraw (notes) | web app window (`windowMode: app`, full screen by `auto`) | PASS 0.7 / 0.6 / 0.6 s | PASS | fills | PASS 0.4 s ×3 | refused | PASS |
| vClock timer | web app window (`windowMode: app`) | PASS 0.4 / 0.4 / 0.6 s | PASS | fills | PASS 0.7 / 0.4 / 0.4 s | refused | PASS |

"Refused" means the second `launcherctl launch` while the app was open said "Another app is still open
or starting." Every Home closed the browser tree (0 processes left).

**About the size: this does not show a real TV.** The disconnected remote session gives Windows a
540×1118 portrait desktop (the same reason Epic Games Launcher refused to start: "ResolutionTooLow").
The windows filled that monitor exactly, but a 1920×1080 or 1280×720 TV may behave differently
(`--window-size` follows the monitor the daemon reads). The daemon also logged "something else took the
screen; bringing the app back" once per launch: with no foreground window in a disconnected session, the
focus rule always fires once. **Needs a connected screen or the Wyse:** the real size and fullscreen state
at 1080p and 720p, and that the focus rule stays quiet.
