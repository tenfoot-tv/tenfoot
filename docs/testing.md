# Testing

Every suite, what it proves, how to run it, and what only the Dell Wyse 5020 can prove. Results on
the build laptop are a baseline only (CONTRIBUTING.md rule 6). Nothing here sends input to the desktop:
the window is driven from inside the program (the core's entry points and Slint window events on
the headless testing backend), the daemon through its own handlers or its control pipe.

## The suites

Times are this laptop's, debug build, one suite at a time.

| Suite | File | What it proves | Run | Time |
|---|---|---|---|---|
| Daemon unit tests | `crates/launcherd/src/**` | the session table row by row, the watchdog's six rules, feature C, setup, input map, IPC framing | `cargo test -p launcherd --lib` | < 1 s |
| Daemon run loop | `crates/launcherd/tests/run_loop.rs` | the state machine, watchdog, feature C and IPC seam together on the fake desktop with a fake clock | `cargo test -p launcherd --test run_loop` | < 1 s |
| Daemon properties | `crates/launcherd/tests/props.rs` | 1 500 random event sequences on `Session::handle`: one app at a time, the UI shown exactly at Home, every change told to the UI, backoff 1, 2, 4 … 60 s and safe theme after 3, timeouts, a restart never overtaken by its own boot timeout, the way home always works; 800 random window lists on the watchdog: never an exception (Task Manager, sign-in, UAC, on-screen keyboard, the daemon), never the UI's own window, never the app in front | `cargo test -p launcherd --test props` | 3 s |
| Daemon stress | `crates/launcherd/tests/stress.rs` | the run loop with a UI that crashes on every start (backoff to a minute, safe theme), a hung UI (restarted at home, left alone behind an app), an app that never shows a window, a launcher stub that exits as its window appears, rapid launch/Home/launch, and 400 random sessions (launches, windows, exits, stubs, UI crashes, hangs, reconnections, time) that must keep one app and one UI and always find their way home | `cargo test -p launcherd --test stress` | 2 s |
| Real fullscreen | `crates/launcherd/tests/real_fullscreen.rs` | feature C on real windows (takes the screen for a minute) | `cargo test -p launcherd --test real_fullscreen -- --ignored --nocapture --test-threads=1` | ignored |
| UI unit tests | `launcher/slint/src/**` | focus core, geometry, keys, skins, packs, the pipe link (heartbeat on its own thread, a hung UI stops it, a new connection sends `ready` first and drops what was queued) | `cargo test -p tenfoot-ui --lib` | < 1 s |
| Shell contract | `launcher/slint/tests/contract_*.rs` (keys, sizes, text, focus_bold, focus_lift, mouse; shared checks in `contract_parts/`) | every screen and view, full and Lite: every item reachable, one focus and one ring after every key, ring ≥ 4 px, Home, no clipped text at 1.5×, Lite animates only position/scale/opacity, the mouse rules, the heartbeat follows the session | `cargo test -p tenfoot-ui --test contract_keys` (and the other four) | 1–8 min each, side by side in `npm run check` |
| Behaviour | `launcher/slint/tests/behaviour.rs` | launch and return, a failed launch, Opening covers the screen from the click, Home from anywhere, still open, input capture, below the fold, and the real daemon's handlers joined to the window (add an app, launch, return) | `cargo test -p tenfoot-ui --test behaviour` | ~10 s |
| UI settings | `launcher/slint/tests/ui_settings.rs` | the on-screen keyboard choice in setup and Settings (all three values sent and shown, turned back on with remote keys only), what each does on a text field (Tenfoot keyboard; `off` types in place with the hint; `system` sends `systemKeyboard` show/hide), a real keyboard on a field with `off`, the Jellyfin address; home-screen widgets on, off and moved on both home shells, the defaults unchanged | `cargo test -p tenfoot-ui --test ui_settings` | ~6 s |
| UI stress | `launcher/slint/tests/stress.rs` | random viewers and a random daemon (see below), fast navigation and held keys; prints the software renderer's frame time during a burst | `cargo test -p tenfoot-ui --test stress -- --nocapture` | ~50 s |
| Races | `launcher/slint/tests/races.rs` | named glitches: Home while an app starts, OK twice, OK on a second tile, `appExited` before `app`, `launchFailed` after `app`, the pipe dropping mid-launch and while an app is in front, the daemon restarting mid-launch, rows removed under the focus, a skin change mid-animation, text size changed deep in Settings, `--setup` with a daemon that never answers, a notice under "Opening …" | `cargo test -p tenfoot-ui --test races` | ~8 s |
| Memory comes back | `launcher/slint/tests/memory.rs` | each kind of step (moves, screens, shells and skins, text sizes and Lite, rows, apps, the daemon, the mouse, notices) repeated in a loop that ends where it began leaves the process heap's bytes in use where they were (a leak of 100 bytes per rows rewrite fails it); the heap's spare room can be given back (`platform::release_heap`) | `cargo test -p tenfoot-ui --test memory -- --nocapture` | ~70 s |
| Soak with a memory log | `launcher/slint/tests/soak.rs` | random steps on one window (moves, screens, shell and skin switches, the daemon coming and going) with the rules checked after each, a frame drawn every 250 steps; working set, private bytes and the heap's bytes in use and committed to a CSV every 15 s; the heap in use read in one state every 2 000 steps; reports a leak, a plateau in use with the heap keeping room, or a plateau (`docs/testing/soak.md`) | `TENFOOT_SOAK_MINUTES=45 cargo test -p tenfoot-ui --test soak -- --ignored --nocapture` (or `TENFOOT_SOAK_STEPS`) | as long as asked, ignored |
| Shell packs: self-check | `launcher/slint/tests/packs.rs` | the two sample packs pass the pack self-check (the contract rules on a pack, plus the speed check against the built-in Living Room) and every pack in `spikes/0.14-shell-packs/bad-packs/` gets its expected answer (`expected.json`: refused for its own reason, or passed because the core's ring makes its trick harmless) | `cargo test -p tenfoot-ui --features shell-packs --test packs -- --nocapture` | ~9 min (debug) |
| Shell packs: at run time | `launcher/slint/tests/packs_runtime.rs` | the core's ring shows around the focused item whatever a pack does to its own (covers, fades, hides in some states), in every focus style, full/Lite, 1×/1.5×; a Glide in a pack is measured where it ends and fast presses end where slow ones do; the fallback to Living Room for each trigger (no item, slow frames, a panic, a load error) with the notice, the focus on Living Room's first item and the failure remembered until the pack changes; the Living Room pack against the built-in, pixel by pixel | `cargo test -p tenfoot-ui --features shell-packs --test packs_runtime -- --nocapture` | ~45 s |
| Shell packs: pictures, timings | `launcher/slint/tests/pack_shots.rs`, `pack_bench.rs` | pictures of the packs next to the built-in shell; compile, first-frame and focus-move timings into `spikes/0.14-shell-packs/results/bench.txt` | `cargo test -p tenfoot-ui --features shell-packs --test pack_shots -- --ignored` (and `--release --test pack_bench -- --ignored --nocapture`) | ignored |
| Screenshots | `launcher/slint/tests/shots.rs` | every view × full/Lite × 1×/1.5× into `shots/slint/` | `cargo test -p tenfoot-ui --test shots -- --ignored` | ignored |
| End to end | `scripts/e2e-local.ps1` | the real release `launcherd`, `launcherctl` and `tenfoot.exe` on this PC in laptop-test mode: home, launch → app, Home → home with the app closed, tenfoot.exe killed → restarted, the app killed → home | `powershell -File scripts\e2e-local.ps1` | 5 min with the build, 10 s without (`-NoBuild`) |
| Worst-case data | `launcher/slint/tests/worst_case.rs` | every view and home shell with every awkward name at once (40 characters, Arabic, Japanese, Chinese, Thai, Hindi, Vietnamese with combining marks, joined emoji), no apps and 200 apps: the contract's focus, reach, Home and clipped-text checks at 1× and 2×, full and Lite; no network; no daemon (every view keeps its focus, OK is not left on "Opening …"); the daemon crashing mid-launch. Results to a file. Its fast part, `awkward_names_fit` (the clipped-text check with every awkward name on every view, 1× and 2×, full and Lite), runs in the normal run | `cargo test -p tenfoot-ui --test worst_case -- --ignored --nocapture` | ignored (`awkward_names_fit`: ~40 s) |
| Every script draws | `launcher/slint/tests/scripts.rs` | every letter of a name in 14 scripts (Chinese simplified and traditional, Japanese, Korean, Thai, Arabic, Hebrew, Devanagari, Bengali, Tamil, Cyrillic, Greek, Vietnamese, Armenian) drawn alone with the software renderer in both skin fonts at 18 and 64 px differs from the missing glyph; a missing font is named for the `MISSING:` line. `fallback_cost` (ignored) writes the setup time and memory to a file | `cargo test -p tenfoot-ui --test scripts` | ~25 s |
| Real window | `scripts/real-window.ps1` | the real release `launcherd` (laptop-test mode) and `tenfoot.exe` start a test app (`launcher/slint/examples/test_app.rs`) from a tile with `launcherctl inject`; Home through the daemon; read-only Win32 and UI Automation queries check that Tenfoot is in front with the focus on home's first item (an app that ends by itself: on its own tile). The window reports its state through `TENFOOT_TEST_STATE`. Results to a file | `powershell -File scripts
eal-window.ps1 [-NoBuild]` | ~1 min without the build |
| Accessibility tree | `scripts/a11y-tree.ps1` | read-only UI Automation over every view (`tenfoot --sample --tour`): every focusable item has a name, the focused item is reported (when Tenfoot is in front). A first pass before Narrator and NVDA. Results to a file | `powershell -File scripts11y-tree.ps1 [-NoBuild]` | ~4 min without the build |
| Mutation testing | `scripts/mutants.ps1` | cargo-mutants on the focus walk, the settings-code gate, the config, app, rows and catalog parsers, the TVL1/TVL2 codes and the button map: every surviving mutant has a test or a written reason (`docs/testing/mutants.md`) | `powershell -File scripts\mutants.ps1 [-Runs core,focus,gate] [-Jobs 2]` | core 34 min here; focus and gate about 2 h with one job |

### The random tests

`launcher/slint/tests/random/mod.rs` holds a small model of launcherd behind the window's link: it
answers like the daemon (`launch` → `launching`, `home` → `returning`, `home`), loses what the UI
sends while the pipe is down, says its state again on every reconnection and hears `ready` again
(as the pipe link resends it), and writes down every message the protocol forbids in its state.
A step is a key (arrows, OK, Back, Home, PageUp/Down, digits, letters, Space, Backspace), a mouse
move, click, right-click, wheel or the on-screen Home button, a daemon `input`, a screen opened, an
app appearing or ending, a launch timing out, `launcherctl launch`, the daemon restarting, the pipe
dropping (for one step or several), `running`, rows rewritten in the config folder, a skin or shell
change (also safe theme), a display change (text size 1–2×, Lite, reduced motion), a notice, the
admin menu, a silent setup helper, a theme reset, or mock time passing mid-animation.

The rows come from the break-ui catalogue, within the app file's limits: no apps at all, forty apps
in one row, many rows with titles from two letters to a sentence, names from one letter to the
40-character maximum, emoji, Arabic, Japanese, Cyrillic, punctuation.

After every step: exactly one item focused (the same in Slint and the core), one focus ring, the
focused item on screen; Home lands on home's first item (the setup wizard may show its step list);
no "Opening …" while the daemon is home and none after Home; the window hidden exactly while an app
is in front; the heartbeat off exactly then; nothing sent that the protocol forbids (a `launch`
while an app starts or runs).

Fast navigation: bursts of 50–120 random arrows and PageUp/Down with 0–20 ms between presses must
end where the same presses end when each one is allowed to finish, on screen, with no tile left
half-grown. A held key (Slint's key repeat every 33 ms) must move as far as single presses.

All random tests are seeded and reproducible. Failures shrink to a minimal sequence and print it
with the screen, focus, text size, Lite and the daemon's state. Other cases:
`TENFOOT_SEED=<n>`; more UI cases: `TENFOOT_CASES=<n>`; a longer soak: `TENFOOT_SOAK_STEPS=<n>`.

## Bugs these tests found (fixed)

| Where | Bug | Fix | Regression test |
|---|---|---|---|
| `launcherd/src/state.rs` | A UI that failed five times in a row was never started again: once the backoff (16 s) was longer than the boot timeout (15 s), the boot timer, counted from the failure, ran out before the restart, counted another failure and pushed the restart further out, for ever. A black screen after a few crashed starts. | Booting counts from the planned restart. | `state.rs` `the_boot_timeout_never_runs_out_before_the_restart_it_waits_for`; `tests/stress.rs` `a_ui_that_crashes_over_and_over_backs_off_to_a_minute_in_safe_theme` |
| `launcherd/src/supervisor.rs` | A launcher stub that started the real program and ended within one 500 ms tick was reported as "The app closed before it opened" and the program was closed: the exit check ran before feature C adopted the new window. | No exit while any window of the app's tree is left, or while it starts and its tree still runs. | `tests/stress.rs` `a_stub_that_exits_while_its_window_lives_is_still_the_app` |
| `launcher/slint/src/app.rs` | A text-size (or skin, or rows) change deep in Settings left the focused item below the fold, off screen, with no ring visible. | The core scrolls the focused item back into view after every daemon message. | `tests/races.rs` `text_size_changes_deep_in_settings`; the random viewers |
| `launcher/slint/src/app.rs` | OK just as the pipe dropped, before the window heard of it (the daemon restarting): the launch was lost and "Opening …" stayed for ever, as only an answered launch is cleared by `home`. | When the pipe drops or comes back, an unanswered launch is dropped and the focus goes back to its tile; a daemon that did start it says `launching` again. | `tests/races.rs` `the_pipe_drops_mid_launch_and_comes_back`; the random viewers (`PipeDown`/`PipeUp`) |
| `launcher/slint/ui/app.slint` | A notice that arrived while "Opening …" covered the screen was drawn under it and never seen. | The notice is drawn over the overlay. | `tests/races.rs` `a_notice_while_opening_is_up` |
| `launcher/slint/ui/screens/meadow/screen.slint` | (the 50-minute soak, 8 December 2026, step 6 454) Meadow, the focus deep in a long fly-out, and the rows rewritten (here as the daemon reconnected): the focused app sat below the fly-out's edge, clipped, with no ring in view. The fly-out scrolls to the app that reports its place, and an app reported only when its focus or place *changed*; made again already focused, it never did. | The app also reports when it is made (`init`). | `tests/races.rs` `lavender_rows_rewritten_under_an_app_deep_in_a_long_row` (Meadow was removed on 9 December 2026; the same race on Lavender); the soak |
| `launcher/slint/src/screens/menu_shell/mod.rs` | (the soak's second run, step 37 387) Reactor (and the other menu shells), the focus on Settings, and rows added (three to eight, at 2× text): Settings is the entry after the last row, but the entry on show kept its old number, which now named a row, so the column scrolled to that row and left the focused Settings far below the screen. | When the rows change, a focused Settings entry is put on show again at its new place. | (removed with Reactor and the menu shells, 9 December 2026); the soak |
| `launcher/slint/src/app.rs`, `src/link/pipe.rs` | (worst-case data, 8 December 2026) OK on an app while the daemon was gone, and known to be gone: "Opening …" covered the screen and blocked every button but Home until the daemon came back, which may be never. The same with no daemon from the start, as the pipe only reported a lost connection, never a first one that failed. | The window remembers that the pipe link said the daemon is gone; OK on an app then shows a notice ("Apps cannot open just now: Tenfoot's helper is not running …") and sends nothing; the focus stays on the tile. The pipe link reports a first connection that fails. | `tests/races.rs` `ok_with_no_daemon_says_so`; `tests/worst_case.rs` (no daemon) |

## Known findings (not fixed: screens, or a design decision)

- **Gone (found 8 December 2026):** the worst-case run found every setup view with one focused item
  even with no daemon, and `races.rs` no longer met the empty loading view: it now offers "Leave
  setup for now". The random checks' exemption is removed and `races.rs` asserts an item instead of
  printing `KNOWN:`. The original finding, for the record:
  **The setup wizard's loading view has no focusable item** (`launcher/slint/src/screens/setup/`,
  `ui/screens/setup/`). Steps: start with `--setup` while the daemon is slow to answer
  `loadProgress`. Expected: one item focused (the input rule), e.g. a "Skip" or "Back" button.
  Actual: nothing is focused and no ring shows until the answer or the 30 s timeout; only Home works.
  The same happens when the wizard's request is lost because the pipe dropped (the soak reached it
  at step 10 733: setup reopened while the pipe was down, "Loading…" with nothing focused).
  `tests/races.rs` prints `KNOWN:` while it lasts; the random checks exempt exactly this case.
- **A setup Look card is taller than the screen at 2× text** (`ui/screens/setup/`). Steps:
  `--setup`, Lite, text size 2×, go to the Look step. Expected: each card fits the 1080 px window.
  Actual: `look-living-room` is 1193 px tall, so its centre and part of its label are off screen
  even when it is focused. The random checks accept an item taller than the window if part of it
  shows.
- **Fixed (7 December 2026): fast and held presses ended elsewhere than slow presses.** The walk
  read item positions mid-slide, and a header on its way out still took the focus. Screens now move
  containers with the core's `Glide` and fade them with `Fade` (`ui/core/focus.slint`); the walk
  measures items where those are heading. The stress test has no known differences left.
- **Gone (fixed 8 December 2026): worst-case names cut off.** `worst_case` passes: 0 problems
  (debug build on this laptop, 29 minutes: every awkward name 224 s, no apps 108 s, 200 apps
  1 368 s, no network, no daemon and the crash mid-launch under 30 s each). What changed:
  - *The decision (names people type).* A Label that shows a name (an app's name on a tile, a row
    title, a ChoiceRow option) sets `full-text-elsewhere` and a `max-lines` (tiles 2, options 3):
    it wraps to its lines and ends in an ellipsis, and a word wider than a whole line (the
    34-letter one) breaks anywhere instead of being cut mid-glyph (Slint's word wrap falls back to
    breaking inside a word). The full text stays reachable: the tile or option is a focusable
    item that says the whole name to screen readers, and on Big & Clear the readout under the row
    shows the focused name in full. Which Labels do this: the tile names on all five home shells,
    Meadow's group titles (entry and fly-out caption), the Icons tile grid, and ChoiceOption.
  - *The clipped-text check (`ui/core/widgets.slint`, `tests/common/checks.rs`) changed, stricter
    in intent, no blanket exemption.* Every other Label keeps the old rule exactly. A
    `full-text-elsewhere` Label with `max-lines` is accepted as shortened on purpose only if
    (1) what it draws (its lines, ellipsis included) fits its height, else `clipped` as before;
    (2) a word breaks in the middle only in a line at least `Tokens.word-break-min-ems` (5) times
    its font size wide, about eight Latin letters, so a short name such as "Disney+" squeezed by a
    neighbour is still `clipped`; and (3) new: every text it shortened is said in full by a
    focusable item on the screen (an element with a focus id whose accessible label contains the
    whole text, read from Slint's item tree as the walk reads it; hidden rows' tiles count, since
    their Labels are measured too). The old rule failed these names outright; the new one also
    fails a name that is shortened where nothing says it (checked: a Reactor tile saying only
    "App" fails every shortened name on Reactor).
  - *ChoiceRow* (`ui/core/controls.slint`) no longer squeezes: two hidden probes measure the
    options side by side and the widest one at their natural width; when they do not fit on one
    line (or in `columns` columns), the options wrap into as many columns of the widest option
    as fit, down to one under the other, where a long option wraps (3 lines). The row asks for
    its options on one line and may be narrower, so its width never depends on its arrangement.
    Add app's "Put new apps in" now shows "Ab" and "Watch" whole beside the long titles.
  - *Icons* tile grid: equal columns (the first row is full; a short last row keeps the columns
    with empty slots), so a long name wraps to two lines instead of squeezing "Disney+" and
    "Stremio".
  - *Big & Clear* tile names: at most two lines (they had none).
  - `worst_case.rs` `awkward_names_fit` (about 40 s, not ignored) runs the clipped-text check with
    every awkward name on every view at 1× and 2×, full and Lite; the full suite stays ignored.
  **Needs device test:** two-line names with an ellipsis and a broken long word, read from the
  sofa at 1× and 2× (`shots/worst-case/`).
  Left: with no categories from the daemon, Add app's category grid holds only "All", which its
  one grid column stretches to the full width (as before this change).
- **Some Chinese characters draw as nothing** (seen 8 December 2026 in the worst-case pictures,
  `shots/worst-case/living-room-awkward-2x-long-word.png`). Steps: an app named
  "爱奇艺国际版高清电视剧电影综艺动漫纪录片少儿频道全集合", any home shell. Expected: every character drawn
  (or a fallback glyph). Actual: about half the characters (爱, 艺, 际, 电视剧 …) leave gaps and the
  monogram is empty; the layout counts them, so no check fails. **Fixed (8 December):** for Han
  without a language Windows picks a Japanese font (Yu Gothic UI), which lacks the simplified
  characters; each script now falls back further, to fonts that ship with Windows
  (`src/fonts.rs` `add_script_fallbacks`, details in `docs/STATUS.md`). Regression test
  `tests/scripts.rs` `every_script_draws_real_letters` (14 scripts, both skin fonts, 18 and 64 px).
  **Needs device test:** Tiny10 on the Wyse, which may have fewer fonts.
  The original finding, for the record:
  **Worst-case names are cut off on most screens** (`tests/worst_case.rs`, 8 December 2026; a
  design decision for the visual system, which the design review owns). The suite puts every awkward name
  on the screens at once and runs the contract's clipped-text check (full and Lite, 1× and 2×).
  No apps: every screen passes. With the awkward names, 30 checks (a screen in one mode at one
  text size) report cut-off text; with 200 apps another 30, and 8 more in the no-network run, all on
  the home shells and Add app (the contract, with the sample names, passes):
  - *A word longer than a tile* ("Supercalifragilisticexpialidocious-TV-HD", 34 letters without a
    break) on Living Room, Big & Clear, Reactor, Marquee and Icons at 1× (and Meadow at 2×): the
    Label's check flags a word that would break in the middle.
    Expected: the name fits, wraps at a sensible place, or the rule allows a mid-word break or an
    ellipsis for names this long. Needs a decision.
  - *Long names at 2× text*: Living Room (7 names, among them Latin, Arabic, Chinese, Hindi and
    emoji names of 37–40 characters), Meadow (Thai, the long word), Icons (8 names, among them
    short ones such as "Disney+" and "Stremio": a layout question, not the names' length), and
    Reactor already at 1× (four names of 37–40 characters).
  - *Long row titles*: Meadow's row heading "Games for the grandchildren when they visit on
    Sundays" at 1× and 2×.
  - *Add app, "Put new apps in"*: the row choices are one-line labels in a fixed grid, so long row
    titles (Japanese, Thai, the 55-character English one) squeeze their neighbours until even
    "Ab" and "Watch" are cut off (1×). The fix belongs in the shared `ChoiceRow`/`ChoiceOption`
    (`ui/core/controls.slint`): stack the choices, or let them wrap, when the labels are long.
  The full list, per screen, was the suite's results file.
- **Frame time on the software renderer.** The stress test prints the time to render one
  1920×1080 frame during a burst (debug build on this laptop: about 300 ms; a release build is much
  faster). It is a number for the Wyse comparison, not a pass/fail here.

## Soak result (7 December 2026, this laptop, debug build)

Superseded by the 50-minute run with a memory log, 8 December: `docs/testing/soak.md`
(every rule held for 126 282 steps; memory still creeping by about 20 MB an hour).

20 000 steps in 258 s, all rules held. Working set: 33.8 MB at the start, 46.5 MB after 1 000
steps (fonts, images and caches filled), 49.2 MB half way, 51.4 MB at the end: +2.7 MB in the
first half, +2.2 MB in the second, about 0.2 MB per 1 000 steps with ups and downs (19 000 steps:
49.5 MB). It levels off; a slow creep cannot be ruled out, so the Wyse checklist has an evening
soak by hand.

## End-to-end result (7 December 2026, this laptop, release build)

`scripts/e2e-local.ps1`, laptop-test mode, Character Map as the test app. Build 4 min 45 s, then:

| Step | Result |
|---|---|
| 1 home after start | pass: `home` at once, one tenfoot.exe, no UI restarts; the daemon logged laptop-test mode |
| 2 launch → launching → app | pass: `launching` right after `launcherctl launch`, `app` within 2 s, one charmap |
| 3 Home → home | pass: `home` within 1 s, charmap closed, `running` empty, the launcher window back |
| 4 kill tenfoot.exe | pass: a new tenfoot.exe within 2 s, `home`, one UI restart counted |
| 5 launch, kill the app | pass: `app`, then `home` within 2 s of the kill, one tenfoot.exe |
| cleanup | 0 launcher processes left, temp folder removed |

Needs device test: the daemon logged "could not bring the home screen to the front yet; trying
again" every half second while home. Windows refuses a foreground change to a process that has
not had input, and here nothing sends input; `status` showed no foreground window. Whether the
home screen comes to the front after Home on the Wyse (shell mode, real remote input) is in the
checklist below.

## Real-window result (8 December 2026, this laptop, release build)

`scripts/real-window.ps1`: build 7 min, then the run itself 20 s. Laptop-test mode, three tiles of
the test app (`launcher/slint/examples/test_app.rs`), every button through `launcherctl inject`.

| Step | Result |
|---|---|
| 0 home after start; the window reports its focus | pass: `home`, `tile-0-0` focused on the living room |
| A1 Right reaches the second tile | pass |
| A2 OK starts the test app; the launcher hides | pass: `app`, one test app, the window hidden |
| A3 Home: home, the app closed, focus on home's first item | pass: `home` within 1 s, no test app left, `tile-0-0` |
| B1–B3 the app that ends by itself: home, focus on its tile | pass: `home` 3 s later, `tile-0-2` focused |
| Tenfoot in front after A3 and B3 (and UI Automation's focus) | not checked: the run was at night with the desktop locked, and Windows reported no foreground window at all |
| cleanup | 0 of our processes left, temporary folder removed |

Run it again with the desktop in use to read who is in front (the end-to-end run of 7 December saw
the daemon refused the foreground on this laptop; on the Wyse, shell mode decides).

## Accessibility-tree result (8 December 2026, this laptop, release build)

`scripts/a11y-tree.ps1`, `tenfoot.exe --sample --tour 4000`: 49 views read through UI Automation
(every home shell, Settings, Icons, Themes, every setup step, Network, Add app, Buttons, the lock).
Every focusable item has a non-empty name; no `.slint` label was missing,
so nothing needed fixing. The focused-element check could not run (no foreground window, as above):
it needs the desktop in use, and Narrator/NVDA on the Wyse remain the real test.

## Wyse device-test checklist

What none of the suites above can prove. Run on the Dell Wyse 5020 with the family's remote and
controller, and record the results in `docs/STATUS.md`.

**Remote and gamepad**
- [ ] Every button of the family's remote: arrows, OK, Back, Home, PageUp/Down (or channel), digits,
      play/pause and volume, on the home screen, in Settings, in the setup wizard, in an app.
- [ ] Held arrows: the repeat speed feels right, focus never jumps to the header or another row
      unexpectedly (see Known findings), no lag builds up after letting go.
- [ ] Gamepad: D-pad, A/B, the Home chord and the long chord; hot-plug the controller.
- [ ] Home from inside every app type (website in Brave/Chrome/Edge, program, shortcut, Store app)
      closes it and lands on home's first item within 3 s (8 s at most for a stubborn app).
- [ ] After Home, after a UI restart and after an app ends, the home screen is in front and takes
      the remote's keys at once (on the laptop the daemon could not bring it to the front; see the
      end-to-end result).
- [ ] The admin sequence opens Settings from anywhere.
- [ ] Mouse and touch: hover, click, right-click as Back, wheel, the on-screen Home button.
- [ ] On-screen keyboard choice: with "Windows keyboard", OK on a field opens the Windows touch
      keyboard and its keys type into Tenfoot; Enter or Back closes it. With "None", a USB keyboard
      types into a field and the remote's OK shows the hint. Turn it back to Tenfoot with the remote.
- [ ] Home-screen widgets: turn each off, move one, and look at both home shells from the sofa.

**Graphics and performance**
- [ ] The Radeon HD 8330E driver: the software renderer and the femtovg build; no flicker, no white
      or empty frame on start, on return from an app, or after a UI restart.
- [ ] Frame time during a 200-press burst (compare with the laptop number printed by
      `tests/stress.rs` in a release build); 150 ms focus moves look smooth; Lite mode is calm.
- [ ] Time from power on to home; time from OK to the app in front; time from Home to home.
- [ ] Memory: run `tests/soak.rs`'s pattern by hand for an evening (launch, Home, Settings, back) and
      read tenfoot.exe's working set in Task Manager at the start and the end.
- [ ] Flash drive: free space after install and after a week of use (logs, icons, profiles).
- [ ] Shell packs (a `shell-packs` build): `tenfoot --check-pack` on each sample pack prints its focus-move
      frame time against the built-in Living Room; set the speed factor (2× on the laptop) and the
      run-time limits (frames over 100 ms adding up to 3 s within 20 s; no focusable item for 3 s) from
      what the Wyse shows; the core's ring follows a growing tile and a sliding row without lag; the
      fallback notice appears and Living Room takes the remote at once.

**Tiny10 (or LTSC) missing parts**
- [ ] Every program prints `MISSING: <what>  How to fix: <how>` for what is absent (WebView2, Edge,
      the Store, Media Foundation, XInput, services) and carries on; Brave or Chrome stand in for Edge.
- [ ] `launcherd --check` on a fresh install.
- [ ] Shell Launcher / Winlogon shell mode: sign in, the launcher comes up, the restart loop fix
      holds (no restart loop when the UI is slow to draw its first frame).

**Robustness on the device**
- [ ] Kill tenfoot.exe from Task Manager: restarted within about 2 s at home; three crashes in a
      row start the safe theme with a plain notice; the UI is never left down for good.
- [ ] Unplug the network while on home and in an app (weather, website tiles): plain messages.
- [ ] Sleep and wake the TV and the Wyse; HDMI unplugged and plugged back.
- [ ] A launcher-stub program (a `.lnk` or a game launcher that starts the real program and exits):
      not reported as "closed before it opened".

**Accessibility**
- [ ] Narrator reads every focused item (label, description, checked state) on every screen.
- [ ] Text at 2× is readable from across the room; the focus ring is visible on every tile colour.
- [ ] Reduced motion and Lite: nothing slides or fades beyond position, scale and opacity.
