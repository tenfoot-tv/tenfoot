# Contributing to Tenfoot

A 10-foot launcher for any Windows PC under a TV (Linux later) that is easy to use and good to look at,
for anyone. The test target is a low-spec Dell Wyse 5020 (AMD GX-415GA, Radeon HD 8330E, 6 GB, small flash
drive): every feature must run well there, but nothing may assume it is the only device (no
Wyse-only paths, sizes or names in the product). `docs/decisions.md` records the maintainer's decisions and
`docs/plan-amendments.md` the requests for later; read both before changing anything. `docs/MAP.md` shows
what is wired to what.

**Before researching, proposing or calling anything new, run `python scripts/recall.py <words>`** and read what it
finds: the documents, commits and past discussions of this project. Add to the existing section; don't start another.
`docs/FEATURES.md` lists what already exists: never build a second one, and give every new feature its line.

## Where things stand

- The product is the Slint UI (`launcher/slint`, `tenfoot.exe`) and the daemon (`crates/launcherd`).
  `launcher/ui` (React/Tauri) and `spikes/` are kept as reference only.
- What is left to build is in `docs/BACKLOG.md`; what is built is in `docs/FEATURES.md`; behaviour not yet
  run on a TV PC is marked "needs device test" in `docs/STATUS.md`.
- The shared interfaces in `docs/contracts.md` change only through the maintainer.
- Anything a device test may overturn (browser, YouTube H.264 method, window/focus strategy, Windows
  edition) stays behind an interface until the results settle it.
- **Target platform: Windows** (Tiny10 now, maybe Windows 10 IoT Enterprise LTSC later). Keep each
  `platform` module so Linux can slot in later, but do not write Linux versions now.
- Every program checks what it needs at startup and prints `MISSING: <what>  How to fix: <how>`. Tiny10 may
  lack WebView2, Edge, the Store, Media Foundation, XInput and services. A missing Edge is never a
  failure: Brave or Chrome stand in.
- Builds happen on a build PC (`npm run dist`), never on the test machine. Keep it small: the test
  machine has a small flash drive.

## Rules

1. Two programs, one rule: only the daemon (`launcherd`) touches other programs' windows and processes.
2. Streaming sites run in real browsers with one profile folder per app, never in the launcher's own view.
3. The UI is Slint with no component library; the reference UI is React and plain CSS.
4. Every colour, size, duration and easing comes from a `tokens.slint` file (or `tokens.css` in the
   reference UI). `scripts/check_tokens.py` fails the check otherwise.
5. Movement: only position, opacity and scale move; focus moves take 150 ms; at most 6 % growth; no blur;
   shadows are images; one background; nothing runs when nothing changes; movement can be switched off.
   Lite mode is tested on every screen. Per-screen exceptions are in `docs/decisions.md`.
6. Nothing is claimed to work until it has run on the test machine with a real TV remote and controller.
   Results from a build PC are a baseline only.
7. Build only what `docs/BACKLOG.md` lists or the maintainer asks for. Record new requests in
   `docs/plan-amendments.md` and the backlog.
8. Accessibility is blocking, not polish: focus visibility, text size and contrast must pass on every
   screen (text at least 7:1 on the background, labels at least 4.5:1, a focus ring visible on every tile
   colour, large text readable from across the room).
9. Unsafe Rust only in Windows platform modules, each block with a `SAFETY` comment.
10. Input works the same on every screen and home screen (remote, gamepad, mouse, touch; one item always
    focused): it lives in `launcher/slint/src/core/` and `launcher/slint/ui/core/`, and the contract tests
    (`launcher/slint/tests/contract_*.rs`) check it on every screen.

## Safety on a shared work PC

On a PC that is also used for other work, nothing may freeze it, crash it or disturb its windows.
Per-PC exceptions live in local notes (`*.local.md`, not published).

- **No GPU stress tests or renderer comparisons.** Slint runs on the software renderer on build PCs;
  GPU measurements belong on the test machine. (A hard freeze once followed an OpenGL benchmark during a build.)
- **One heavy job at a time** (builds, `npm run check`, benchmarks, several app instances) unless
  the local notes say the PC allows more.
- **No synthetic input to the desktop:** no SendInput, keybd_event, SendKeys or similar. The key goes to
  whatever window is in front. Drive programs from inside themselves or in headless browsers.
- **The daemon runs on a build PC only with `TV_LAUNCHER_LAPTOP_TEST=1` and `TV_LAUNCHER_WINDOWED=1`**, and
  with a temporary `TV_LAUNCHER_CONFIG`.
- **Never install, change, roll back or switch drivers, display settings, power plans, the shell,
  autolaunch or registry settings.** Read-only queries are fine.
- **Save results to a file after every measurement,** and commit often, so a crash loses little.

## Checks

- `npm run check` must pass before any commit. It runs `cargo fmt --check`, the UI builds,
  `cargo clippy --workspace --all-targets -D warnings`, `cargo deny check` (licences, advisories, sources),
  the Rust tests (`scripts/rust-tests.mjs`), Oxlint, the TypeScript type checks, `scripts/check_tokens.py`,
  `scripts/check_map.py`, the phone remote's page (`scripts/phone-page.mjs`), and a syntax check of every PowerShell script with Windows PowerShell 5.1.
- **After every UI change** look at the pictures the Slint tests write to `shots/slint/`, and run
  `npm run shots:compare` to see every screen that changed since the last accepted set
  (`npm run shots:accept` after checking them).
- After a dependency change, run `npm run notices` (third-party notices shipped in `licenses\`).
- There is no CI for now.

## Repository

- Repository: `https://github.com/tenfoot-tv/tenfoot` (public: Tenfoot is open source and for anyone; no
  personal details in the repository). Commit only when the maintainer asks; push after each finished batch.
- Never commit local notes or tool folders, `dist/`, `shots/`, `target/` or `node_modules/`.
