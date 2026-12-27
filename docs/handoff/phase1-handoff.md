# Handoff: start Phase 1 with parallel agents

You're picking up the TV launcher in this repo. Read `CONTRIBUTING.md` and everything in `docs/` (status, decisions, plan-amendments, phase0-runbook, phase0-results) before doing anything. Attached in this folder:
- `themes-and-shells-brief.md`: the theme system ("skins + shells").
- `design-reference-living-room.dc.html`: an interactive HTML prototype of the Living Room shell that I approved as the design reference. Match its layout and behaviour. It's a reference to port to React and the theme tokens, not code to copy.
- My two inspiration images (attached separately).

Where this file and the plan disagree, this file wins. Update `docs/plan-amendments.md` with every change below.

## 0. First
1. Push the existing commits to `https://github.com/derpasticous/tenfoot-launcher.git` (private) on `main`. Push after every wave from now on.
2. Answers to your open questions: **yes**, Big & Clear is the second Phase 1 shell. **Yes**, add the now-playing trial (Windows media session on Tiny10), low priority, as spike 0.12.

## 1. Scope change: Phase 1 starts now, alongside Phase 0
I'm running the Phase 0 trials on the Wyse in parallel. You may start Phase 1, with two conditions:
- Anything a trial might overturn (browser choice, the YouTube H.264 method, window/focus strategy, Windows edition) sits behind an interface, with one implementation per option where cheap, and gets settled when I report results.
- Nothing is called working until it has run on the Wyse. Mark such items "needs device test" in the status doc.

## 2. New features for Phase 1
Add each to the plan, the settings screen and `launcherctl`.

**A. Custom tile icons.** Each tile's icon comes from, in this order:
1. an icon I chose myself
2. the web app manifest icon (largest square, preferring `maskable`/`any`)
3. `apple-touch-icon`
4. the favicon
5. a bundled icon set
6. a generated monogram tile

In settings, "Change icon" offers: pick from the bundled icon set, pick an image from a folder or USB stick (PNG/JPG/SVG/ICO, with a crop-and-fit preview on the TV), extract from a program's .exe (Windows), or "reset to automatic". Icons are cached in the config folder, and theme packs may include an icon pack that overrides the defaults. Tiles may also choose their background colour (default: the icon's dominant colour, with a contrast check).

**B. Autolaunch.** The launcher starts on its own at sign-in, through a Task Scheduler "at log on" task for the TV account (restart on failure, no window flash), with the HKCU Run key as fallback. `launcherd` starts first and starts the UI. Settings shows a toggle plus a "set up automatic sign-in" helper that explains and opens the right Windows screen (it doesn't store passwords itself). Starting the launcher must not need Explorer, so it also works in shell mode.

**C. Automatic fullscreen takeover.** Every launched app ends up fullscreen and in front, without user action. Per app, a "Fullscreen" setting:
- **Auto** (default): browsers use `--app` plus `--start-fullscreen`. For native programs, the daemon finds the app's main window in its process tree (retrying for up to 15 s for splash screens and launchers), brings it to the front under the Windows foreground rules, and makes it borderless fullscreen on the TV's monitor.
- **Send F11**
- **Maximise only**
- **Off** (games that manage exclusive fullscreen themselves)

The taskbar is hidden while an app is open. If the window leaves fullscreen or loses focus to something unexpected, the daemon restores it (rate-limited, never fighting the user in a loop). The Home button always wins.

**D. Shell mode.** Per plan §4.13b and the Phase 0 spike 0.10 results: the launcher replaces Explorer for a dedicated TV account through the per-user Winlogon `Shell` value (Shell Launcher only where the edition has it). It includes:
- a 30-second "keep these changes?" revert
- crash restart by `launcherd`
- Ctrl+Alt+Del → Task Manager as the escape hatch
- a hidden admin combo, which opens an admin menu protected by the 4-digit code
- a one-click "turn off shell mode" in settings and `launcherctl shell off`

Shell mode is **off by default** and turned on from settings only after a self-check passes (autolaunch works, WebView2 present, the admin account exists).

## 3. How to run the work: waves of parallel agents
Use subagents with **git worktrees**, one branch per agent. Each agent gets `CONTRIBUTING.md`, this file, the themes brief and the design reference, plus an explicit list of the folders it may change. An agent that needs a change outside its folders writes it into its report instead of making it. You (the lead) merge one branch at a time, running `check` and the screenshot script after each merge.

**Wave 1: foundation (one agent, you; nothing in parallel):**
- shared contracts: tile/app registry schema with the icon fields, skin token schema, shell interface, theme-code format, and the IPC messages for fullscreen/autolaunch/shell mode
- real tests for the state machine and watchdog rules (§3.4, §3.5) with fake window lists. The current test count is zero, and that's not acceptable from Phase 1 on.
- freeze the contracts in `docs/contracts.md` before Wave 2 starts

**Wave 2: in parallel, no shared files:**
| Agent | Owns (may change only) | Delivers |
|---|---|---|
| Living Room shell | `launcher/ui/src/shells/living-room/`, `themes/default/` | The default shell matching the design reference and the brief: one row by default plus added rows, a peeking next row, the weather card with forecast, the floating dock, real icons |
| Big & Clear shell | `launcher/ui/src/shells/big-clear/` | The accessibility shell from the brief |
| Icons | `crates/core/src/icons*`, `launcher/ui/src/settings/icons/` | Feature A |
| Daemon: launch and fullscreen | `crates/launcherd/src/supervisor.rs`, `.../platform/windows*` (fullscreen parts) | Feature C, with tests against fake windows |
| Daemon: autolaunch and shell mode | `crates/launcherd/src/cli.rs`, `.../platform/windows*` (session parts), `scripts/` installers | Features B and D |
| Theme system | `crates/core/src/theme.rs`, `launcher/ui/src/theme/`, `launcher/ui/src/settings/themes/` | Shell switching, colour editor, theme codes (`TVL1-…`), theme packs, safe theme mode |

The two daemon agents both touch `platform/windows*`. Split it into separate files (`windows/fullscreen.rs`, `windows/session.rs`) in Wave 1 so they never edit the same file.

**Wave 3: audit (in parallel, report only; nobody edits):**
- An accessibility review of every screen. The screen is read from across a room, so focus visibility, text size and contrast are blocking issues.
- A design critique and audit against the design direction
- An interface consistency and wording review
- An animation review against the §6.4 performance rules (Lite mode on the Wyse's GPU)
- A code clean-up pass on each branch's code
- a code-quality review across the codebase

Then **one** agent applies the fixes in priority order, and the audits run again until no blocking issues remain.

**Wave 4: verification and delivery (one agent):**
- make the project's verification tool drive the acceptance tests (§8.6) through `launcherctl`
- `npm run dist` for the Wyse, an updated runbook for the new features, an updated status doc, and a push

## 4. Quality rules
- Review ownership per plan §6.3, plus the accessibility review as a required reviewer. The design direction is written once at the start of Wave 2 and becomes the design direction, using the design reference and the inspiration images as input.
- "No slop": no generic gradient-wash tiles, no default-looking cards, real icons, and copy anyone understands (short, plain, no jargon).
- Every shell passes Lite mode, works with the remote alone, and is measured with the frame-time meter from spike 0.1.
- Original designs only: no copied logos, wallpapers, sounds or fonts from Microsoft or anyone else (see the brief).
- Before each wave, tell me in two lines what's starting. After each wave, tell me in five lines or fewer what merged, what failed and what needs a device test. Don't stop for my approval between waves unless something in sections 1–2 is blocked or contradicts a trial result.
