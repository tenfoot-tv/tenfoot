# Decisions and deviations from the plan

The plan is `TV-launcher-build-plan.md`; the kickoff prompt wins where they disagree, and the owner's later
answers (6 December 2026) win over both. Each entry says what changed and why.

## Owner's answers, 6 December 2026

1. **Stack:** the plan's stack (Tauri 2 + React + TypeScript for screens, plain Rust for the daemon),
   eleven separate spikes, built with a plain coding agent. A Playwright picture check (`npm run shots`)
   replaces any screenshot mode inside the programs.
2. **Builds:** made natively on the Windows laptop, never on the Wyse. Every spike is a portable `.exe`
   and/or a run script, collected in `dist\` by `npm run dist`, copied to the Wyse by USB or network.
   Each spike has a cleanup step because the flash drive is small.
3. **No CI for now:** all checks run locally with `npm run check`.
4. **Platform:** the Wyse runs **Tiny10** (an unofficial, stripped-down Windows 10 build) and may move to
   Windows 10 IoT Enterprise LTSC. **Windows is the Phase 0 target.** The Windows versions of spikes 0.2,
   0.5, 0.6, 0.7 and 0.10 are written; Linux versions are not. Each Rust spike keeps a `platform` module
   with a trait or function set, so a Linux implementation can be added without touching the test logic.
5. **Stripped Windows:** every spike checks at startup for what it needs (WebView2, Edge, Chrome, Brave,
   Firefox, Media Foundation, the graphics driver, XInput, mpv, Stremio Service, PowerShell, Store apps,
   osk.exe) and prints `MISSING: ... How to fix: ...`. A missing Edge is never a failure: Brave or
   Chrome stand in.
6. **Shell replacement:** spike 0.10 uses the per-user registry `Shell` value (HKCU Winlogon) with a
   30-second "Keep these changes?" confirmation. Shell Launcher is used only if the edition has it
   (`run.cmd shell-launcher -Enable`).
7. **Repository:** commit to a private GitHub repository. The URL in the message was a placeholder
   (`[repo URL]`), so commits are local until the real URL is given.

## Kickoff fixes, as applied

1. **YouTube H.264** (spike 0.4) tests what can work in late 2026: Firefox with
   `media.mediasource.vp9.enabled=false`, `media.av1.enabled=false` and `media.mediasource.webm.enabled=false`
   in `user.js`; Brave with an MV3 port of h264ify if a trustworthy one exists (the spike asks the tester
   to check, it does not assume one); YouTube's TV interface with a TV user agent; and a baseline.
2. **Token check** lives in `scripts/check_tokens.py`. It was **extended**, not reworded: it now catches
   hex and functional colours (including `color-mix(`), named CSS colours such as `white` (in CSS only,
   to avoid false hits on words in TypeScript), sizes (`px`, `rem`, `em`, `vw`, `vh`, `vmin`, `vmax`,
   `pt`, `ch`) and durations (`ms`, `s`), ignores comments, and accepts several folders.
3. **Oxlint:** `.oxlintrc.json` is the delivered config plus the `jsx-a11y` plugin with explicit
   accessibility rules, and `react/rules-of-hooks` and `react/exhaustive-deps`, all confirmed in
   `oxlint --rules` of Oxlint 1.96.0. One addition: `import/no-unassigned-import` allows `*.css`, because
   importing a style sheet for its effect is intended.
4. **Linux session:** the choice for later is **Debian stable (13) with Xorg and Openbox, LightDM
   autologin**. It is recorded here but not built in Phase 0 (owner's answer 4).
5. **Windows licence:** superseded by the owner's answer: the device runs Tiny10 now. Tiny10 is
   unofficial, so its security updates and legal status differ from Microsoft's own editions; Windows 10
   IoT Enterprise LTSC remains the clean option.
6. **Remote help:** an optional screen-sharing tool (for example RustDesk) is added to the Phase 2
   maintenance list, next to SSH and `launcherctl` (see `plan-amendments.md`).

## Technical decisions

- **`launcher-core`, not `core`:** a package named `core` clashes with Rust's built-in `core` crate. The
  folder stays `crates/core` as in plan §9.1; the package is `launcher-core` (library `launcher_core`).
- **`spikes/` folder:** not in plan §9.1, added so Phase 0 code stays out of the Phase 1 crates.
  `crates/core`, `crates/launcherd` and `launcher/` hold documented placeholders only.
- **Spike 0.1 `--screenshot <file.png>`:** the Craft Anything workspace this repository was started in checks
  a build by running its program with this option. The spike opens behind other windows without focus,
  the page signals after about 120 drawn frames, and the window is captured with `PrintWindow`
  (`PW_RENDERFULLCONTENT`). It is a check aid on the laptop; the owner's picture check stays `npm run shots`.
- **Spike 0.1 builds with its page embedded** (`custom-protocol` feature on by default), so plain
  `cargo build` gives a working program; there is no development server.
- **Apostrophe in the folder path:** the Windows resource compiler cannot read a path containing `'`
  (tauri-winres escapes it as `\'`). The spike 0.1 build script copies the icon to
  `%TEMP%\tv-launcher-build\` when the repository path contains an apostrophe.
- **Gamepads in spike 0.6** are read with XInput directly (the same API the plan names through `gilrs`'
  `xinput` backend), to keep the spike small. `gilrs` is evaluated in Phase 1.
- **Spike 0.5 home window** runs in its own process, as the launcher UI will, so the cross-process
  foreground rules of Windows (S28) are tested for real. The return ladder is: the home window raises
  itself after `AllowSetForegroundWindow`; the daemon raises it; the window in front is minimized; the
  window in front is closed. Console, terminal, taskbar and Task Manager windows are never touched.
- **Spike 0.5 "background" ending** was added after the owner asked for apps kept open in the background:
  it minimizes the app, returns home, resumes the app and measures both.
- **Spike 0.5 Store apps and shortcuts:** their windows belong to processes the launcher did not start;
  the spike accepts such windows when everything it started has exited, and records `window_in_tree=no`.
- **Unsafe code** is denied in the workspace; only the Windows platform modules allow it, each block with
  a `SAFETY` comment.
- **The spikes' accessibility** (kickoff: blocking for elderly users) is built in rather than reviewed
  separately, because plan §6.6 runs Phase 0 without design reviews: text contrast at least 7:1 on the
  background, tile labels at least 4.5:1, a two-tone focus ring, the focused name repeated in large text.
  The accessibility review covers every screen from Phase 1.

## Phase 1 Wave 1 (lead, 6 December 2026)

- **Inspiration images** were not in `docs/handoff/` as the handoff said; they were found in the original
  Craft Anything attachments and copied to `docs/handoff/inspiration-1-weather-launcher.png` and
  `inspiration-2-floating-dock.png`. They show third-party logos and are direction only.
- **The plan** is not in the repository; a copy reassembled from the original session is in `.plan/`
  (gitignored) so agents can read it.
- **Contracts** are frozen in `docs/contracts.md`. The daemon is the only writer of config files (the UI
  sends `saveApp`/`saveRows`), so there is one writer and no races.
- **Watchdog snapshots include minimized windows**, so rule 3 can recognise a window it minimized when it
  comes back (found by the first test run).
- **Safe-theme counting** lives in the state machine only: boot timeouts and watchdog failures (missing UI,
  missing heartbeat) both arrive as `UiFailed`; the count resets after 60 s of a ready UI, so a theme that
  becomes ready and then freezes still reaches safe mode.
- **Focus ring and Lite limits are enforced by the core** (`!important` in `core/core.css`), not trusted to
  shells; the shell contract test was checked against a deliberately broken shell (hidden ring, clipped
  text) and fails it.
- **Oxlint `no-await-in-loop` is off for `scripts/`**: the picture check presses keys one after another on
  purpose; running them in parallel would test nothing.
- **Extra Wave 2 agents** beyond the handoff's six: app shell and IPC (Tauri app, pipes, settings frame,
  weather), setup wizard and installer, spike 0.12. Input goes to the autolaunch-and-shell agent.
- **GitHub visibility:** the repository is public; the handoff asks for private. Changing visibility was
  refused by this session's permission check, so the owner switches it (Settings > General > Danger Zone, or
  `gh repo edit derpasticous/tenfoot-launcher --visibility private --accept-visibility-change-consequences`).

## Later decisions

- 9 Dec 2026: owner removed Big & Clear, Reactor, Meadow and Marquee; they remain in git history.
- 9 Dec 2026: **licence changed to GPL-3.0-or-later** (was MIT or Apache-2.0). Owner: "I just want it to be
  open source but no one can claim it's theirs and then sell the code as their own project or just take it
  and run." GPL keeps every shared or sold copy open source with its notices and a note of changes; Slint
  is used under GPLv3, which also covers the Tenfoot OS image (Royalty-free 2.0 excludes embedded). Up to
  0.1.3 stay MIT/Apache for those copies. All dependencies were checked as GPL-3.0 compatible (MIT, Apache,
  BSD, ISC, Zlib, Unicode, NCSA, CDLA-Permissive-2.0; fonts are OFL, shipped alongside). New code reused
  from MIT projects (e.g. Sofa) keeps its MIT notice.
- **Blue Bar keeps its own motion (owner, 18 December 2026).** The Kodi-style Blue Bar menu moves in
  300 ms, slower than rule 5's 150 ms focus move; the owner is fine with it ("the Kodi ones are fine").
  It stays as designed; any later Kodi-style home screen (Estuary) may do the same. Crossbar's 280 ms
  moves and 61 % growth stay too (owner, 18 December: "all yes"), with its column turn put on one
  timing (`docs/reviews/2026-12-18-review-motion-groups.md` #3).
- **Review fixes approved (owner, 18 December 2026).** The reviews in `docs/reviews/2026-12-18-*.md`
  (overall, writing, type, colours, surfaces, layout, motion, motion removals, motion additions,
  motion feel, polish and motion groups) are approved to fix in full, including the contrast fixes inside the owner's Blue Bar and
  Estuary designs (rule 8 wins over the original look there). Estuary moves on Kodi's own curve. From now
  on, a review's fixes are shown to the owner before any is applied. Body text goes up from 23 px at 1080p
  toward Apple TV's 29 px (owner: "whatever is going to fix it"), as its own batch with pictures.
- **No "you are here" check marks (owner, 19 December 2026).** The page or section you are on is shown by its
  highlight alone; a check mark beside it (Settings → General) is removed wherever it marks the current page. A
  check mark stays where it marks the chosen option among several (°C/°F, the chosen look or theme), because it
  shows the choice while the focus is elsewhere. The same day the owner approved the polish from the sketches
  of the settings code screen (centred, white digits, no empty band) and of Settings (rows grouped in one panel
  with dividers, the Weather group laid out like the rest, sidebar icons sized to their labels).
- **Unslop's polish findings are part of the review (owner, 19 December 2026).** The polish sketches of every
  Tenfoot home screen, its Settings and the visualizer (scratchpad sketches, not committed) are approved to
  apply, a few at a time with the usual tests and pictures. Blue Bar, Estuary and Crossbar are never polished:
  they stay 1:1 with Kodi and the PS3 ("iconic, not the most gorgeous"); they change only where something the
  original has is missing.

## The system screens' polish (owner, 19 December 2026)

The owner approved every polish sketch of the system screens: Setup, Add an app and the tile menus, Settings' other
pages, the lock, Wi-Fi, buttons and dialogs, Music and radio, the player, the visualizer controls, the file picker,
Games and Themes. Built as drawn, within the rules: no text gets smaller than it is now, every Settings page uses the
General page's one panel per section, and Blue Bar, Estuary and Crossbar keep their own drawing. Items marked "Idea"
in the sketches (the radio's Drift button and "Broadcasting from", the code boxes filling with dots, plain words for
"From winget") go to the backlog, not into this batch.

## Pop Sticker's focused tile (owner, 20 December 2026)

Pop Sticker's focused app is the design's large "hero" sticker (16 rem against 11.2 rem for the others), well past
rule 5's 6 % growth. It stays as designed (the owner left the call to the review, which kept it): a per-screen
exception to rule 5's growth limit only. The focus move still takes 150 ms.

## The phone remote's look (owner, 27 December 2026)

The owner approved the redesign of the phone page, 13 of its 14 changes. OK is a flat disc in the logo's yellow and
the only bright thing on the Remote screen; a small disc follows the finger in the dial. OK never moves: the row for
what is playing is always there, or on short phones never. The tabs sit at the bottom without a box around them.
Settings and Add a website are pages, not dialog boxes. The volume keys have words, the smallest text is 16 px, and
Playing has 10 seconds back and forward. The album's name stays out: the cover shows it and small phones have no room.
The same day, after a second review: a picture shows only when what plays has one, never a made-up cover; Use pointer
and Use arrows are words only; the tabs and Edit stay in one spot on every screen. The page always shows that it is
connected, without a coloured dot: the cat of the logo is whole, and an empty outline once the connection is lost.

The phone remote matches the TV (owner, 27 December 2026): it wears the colours and corners of the home screen in
use, with the person's own colours, and changes when the TV does. Living Room and One row keep the page's own navy and
yellow. The cat stays yellow everywhere, the letters stay the page's own, and pictures stay on the TV. Every text is
raised to 7:1 whatever colours were chosen (`crates/launcherd/src/supervisor/phone_look.rs`).

## Phones that connect by themselves (owner, 27 December 2026)

The Android app scans the code once and the TV asks whether that phone may connect by itself. After Allow it connects
without a code, encrypted, on the home network only. Settings on the TV lists the phones and forgets any of them.
While one is paired Tenfoot always listens on the home network (the first free port of 47811 to 47815); it stops when
the last one is forgotten. A switch stops it too, without forgetting any. Passwords are still typed on the TV.

How it is kept safe: both screens show the same six digits, and both people say yes, so nobody in between goes unseen;
the app keeps the certificate's fingerprint and speaks to no other; the TV keeps only a hash of each phone's key
(`phones.json`, left out of backups); the question shows on the Phone remote screen only, once each time it is turned
on, and Not now has the focus. After a security review (27 December): while the TV asks, no phone can press, point or
type there, so Allow needs a remote, a controller, a mouse or a keyboard; the app asks in windows of its own, because
the page with the four digits is not encrypted and could be changed on its way; that page can neither pair, replace
nor forget a TV by itself; and paired phones may connect only where Windows marks the network private. On a network
Windows marks public, Phone remote says so and does not start. The browser page stays plain HTTP with four digits and never pairs. The certificate is made by `rcgen` (MIT
or Apache-2.0); the encryption is `rustls` with `ring`, which Tenfoot already used.

## The Dock (owner, 29 December 2026)

New installs start on the Dock. The selected app is wide, far past rule 5's 6 % growth: a per-screen exception to that
limit only, and the setting "Same size" takes it away. Its focus move still takes 150 ms. See-through panels are drawn
without blur; they get as dark as the picture behind them needs for 7:1. Icons keep their own colors in the dock.

## The home screens that stay (owner, 30 December 2026)

Kept as they were: Rainy Window, Nebula, One row, and the copies of other players' looks. Changed, each picked from
a before and after: Split Horizon and Discover Rail (an app's logo fills its card, no drawn pictures), Lavender (even
spacing), Pop Sticker and Split (real logos). Removed: Living Room, Guide and Split Horizon Minimal. Added: No Dock
(the selected logo is larger with its name under it, no line or pill) and App Grid.

On No Dock the selected logo grows far past rule 5's 6 %: the same per-screen exception as the Dock's.
