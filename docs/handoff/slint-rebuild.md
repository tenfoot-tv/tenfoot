# Handoff: rebuild Tenfoot's screens in Rust (Slint)

**For:** a session on the owner's gaming PC (not the work laptop, not the Wyse).
**Start with:** `git fetch && git checkout -b slint-rebuild origin/spike-0.13-slint && git merge origin/main`.
Then read this file, `CONTRIBUTING.md`, `PRODUCT.md`, `DESIGN.md`, `docs/contracts.md`, `docs/plan-amendments.md`
(the sections "Rust-only if Slint passes on the Wyse", "Audience and licence" and "Lightness budget"), and
`spikes/0.13-slint-home/RESULTS.md`.

## The goal

Tenfoot becomes **Rust only**: the screens are rebuilt in Slint, and the Tauri + React + WebView2 window
(`launcher/src-tauri`, `launcher/ui`) is retired. The daemon (`crates/launcherd`) and `launcher-core`
(`crates/core`) stay as they are. **The lighter the better**: the spike's software-renderer home used
one process and about 42 MB, against seven processes and about 430 MB for WebView2.

- **Work on the `slint-rebuild` branch.** Push it after every wave. (Changed 7 December 2026: the owner had
  it merged into `main` before the gate; after each wave, with every check passing, `slint-rebuild` is merged
  into `main` and pushed. The gate items below stay open checks; see plan-amendments.)
- **Nothing may look worse.** The React screens are the visual reference: compare screenshots of every
  screen, side by side, as the spike did for home.
- **Behaviour doesn't change.** Same messages to the daemon, same config files, same keys, same rules.

## Why the gate matters

The owner decided: if Slint works on the Dell Wyse 5020, it replaces the current build. Gate, in order:

1. **Wyse test:** `spikes/0.13-slint-home/wyse/` (focus movement on the software and OpenGL renderers).
   The owner runs it on the Wyse.
2. **Licence:** Slint's answer on whether a boot-straight-into-Tenfoot appliance (Debian/Pi) counts as
   "embedded" under Royalty-free 2.0. *Settled 9 December 2026:* Tenfoot is GPL-3.0-or-later
   (docs/decisions.md) and uses Slint under GPLv3, which covers the appliance too.
3. **Screen readers:** the tiles reachable by Narrator/NVDA (`accessible-delegate-focus`).

The rebuild can start before the gate; it just isn't merged until the gate passes.

## What exists

- `spikes/0.13-slint-home/`: the Living Room home and a minimal Big & Clear in Slint, plus:
  - runtime skin loading (`skin.rs`) and the `pack.css` style sheet (`style.rs`, cssparser);
  - icons (`icons.rs`), sample data (`data.rs`) and bundled fonts.

  Start from it, but move it into a proper crate (below).
- **`launcher-core`:** the app registry, skins, theme codes, config, and the protocol types
  (`protocol.rs`). The Rust UI uses these types **directly** instead of the TypeScript mirror.
- **`launcher/src-tauri/src/bridge.rs`:** how the UI talks to the daemon (the `\\.\pipe\tv-launcher-ui`
  pipe, JSON lines). The Slint UI does the same in Rust.

## Screens to rebuild (React reference in `launcher/ui/src/`)

| Screen | React source | Notes |
| --- | --- | --- |
| Core focus and input | `core/focus.tsx`, `input.ts`, `navigation.ts`, `actions.ts` | One item always focused; arrows by geometry; OK, Back, Home always works; mouse hover = focus, click = open, right-click = Back, wheel = rows; daemon `input` messages; remapped keys |
| Living Room home | `shells/living-room/` | From the spike |
| Big & Clear home | `shells/big-clear/` | From the spike's minimal version, completed |
| Settings | `settings/Settings.tsx`, `general/` | Behind the 4-digit code |
| Icons | `settings/icons/` | Choose, preview and reset tile icons |
| Themes | `settings/themes/` | Shell picker, colour editor, live preview, theme codes |
| Setup wizard (9 steps) | `setup/` and `setup/steps/*` | Welcome (code), System check, Input test, Weather, Apps, Sign-in, Look, Startup, Final check |
| Notices, "Opening…", safe theme | `shells/*/Home.tsx`, `core/` | The `--safe-theme` and `--setup` flags (`supervisor.rs`) |

New Wave 2b screens (Add an app, now playing, slideshow, visualizer, radio) are **not** in this rebuild:
they are built in Slint later, directly.

## Suggested waves (several agents are fine on this PC)

Give each agent its own folder. Only the lead edits shared files between waves.

1. **Foundation (one agent, first):**
   - a new crate `launcher/slint` with binary `tenfoot.exe`, replacing the Tauri one (`supervisor::UI_EXE`
     stays `tenfoot.exe`);
   - the pipe client using `launcher_core::protocol`;
   - the core focus/input module, the skin loading from the spike, and a screen registry;
   - a **Slint contract test** that replaces `scripts/shell-contract.mjs` (Playwright can't drive Slint).
     Use Slint's testing API (`i-slint-backend-testing`) for the same rules: every item reachable, one
     focused, ring ≥ 4 px, Home works, no clipped text at 1.5×, Lite moves only scale/opacity/position;
   - screenshots via `take_snapshot()` into `shots/`.
2. **Screens (parallel):** Living Room + Big & Clear; Settings + Icons; Themes; Setup wizard (split across
   two agents if needed).
3. **Review:**
   - the accessibility review, plus the screenshot comparison against the React screens for every screen;
   - Lite mode on every screen;
   - a code clean-up pass, Clippy, `cargo fmt`, and the code-quality review.
4. **Wire-up:** `npm run dist` / `scripts/build-dist.ps1` and `installer/` ship the Slint `tenfoot.exe`
   with no WebView2. Update the installer and the setup wizard's system check accordingly. Then
   `docs/STATUS.md`.

## Rules that still apply (from CONTRIBUTING.md and the plan)

- **Tokens only:** colours, sizes and durations come from the skin/theme tokens; no magic numbers.
- **Motion (plan §6.4):**
  - only scale/opacity/position move;
  - 150 ms focus moves, at most 6 % growth;
  - no blur, shadows are prepared images;
  - nothing runs when nothing changes;
  - Lite mode on every screen.
- **Accessibility blocks:** text 7:1, labels 4.5:1, the thick yellow focus ring visible on every tile
  colour, large text readable from across the room.
- **Rule 9:** unsafe Rust only in Windows platform modules, each block with a `SAFETY` comment.
- **No personal details** in the repository (it is public). Tenfoot is for anyone: no "elderly" or
  "carer" wording.
- **Startup checks:** every program checks what it needs at startup and prints
  `MISSING: <what>  How to fix: <how>`.
- **Static C runtime:** `.cargo/config.toml` builds it in, so no VCRUNTIME140.dll is needed on Tiny10.
  Keep it that way.

## Safety (these came from two crashes; follow them on every PC)

- **Never send synthetic keys or mouse input to the desktop** (SendInput and the like). Drive the UI from
  inside the program, through Slint's testing API, or through `launcherctl inject` (the daemon's pipe).
- **The daemon on a PC that isn't the TV:** run it only with `TV_LAUNCHER_LAPTOP_TEST=1`,
  `TV_LAUNCHER_WINDOWED=1` and a temporary `TV_LAUNCHER_CONFIG`, or it may close and minimize your
  windows.
- **Settings stay untouched:** never change drivers, display settings, power settings, the shell,
  autolaunch or the registry.
- **GPU renderer tests are allowed on this PC** (not on the work laptop). Still save results to a file
  after every measurement, and commit often.
- **Cap the load:** builds and heavy tests may run in parallel here, but keep it to what the PC handles
  comfortably.

## Report back (in `docs/STATUS.md` on the branch, and to the owner)

- What is built, screen by screen.
- Screenshot pairs (React | Slint) for every screen, and every visual difference.
- Memory and start-up numbers for the whole Slint `tenfoot.exe` against the Tauri one.
- What is still missing, and anything that needs a Wyse test.
