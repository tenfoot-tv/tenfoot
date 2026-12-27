# Spike 0.14: shell packs (a whole shell as a folder of `.slint` files)

**Question (owner):** can a whole Tenfoot shell, the home-screen layout and not only its colours, be a
folder of `.slint` files and pictures that someone copies from a GitHub repository, and that Tenfoot
switches to at run time? In the owner's words: "the ability to copy paste code from someone's repo to
completely change the vibe".

**Short answer: yes.**
- A pack folder is compiled at run time by `slint-interpreter` in about 10-25 ms. It is shown inside
  the core's own window, and the core keeps its focus walk, Home, Back, mouse, notices, Lite mode and
  overlays.
- Two packs work:
  - **Living Room**, ported from the built-in shell, renders **pixel-identical** to the built-in.
  - **Tall List** is a different layout: a vertical word menu, a sliding app list and a big backdrop.
- A self-check runs the core's contract rules against a pack before it is enabled. It passes both
  packs and refuses all 12 broken or hostile test packs, each for the right reason.
- **What it costs:**
  - **+4.5 MB** exe (+30 %);
  - **+8-16 MB** memory while a pack is loaded;
  - about **25 ms** more to the first frame;
  - Living Room focus moves cost the same as built in (laptop, software renderer).
- **The core must keep two things:** the focus ring and the speed check. A pack can be slow (Tall List
  was until its backdrops were fixed), and some time-dependent tricks get past a static check.
- **Hardened since (second round, same day; see "Hardening"):** the core now draws the focus ring over
  every pack, the self-check refuses a pack slower than 2x the built-in Living Room, the check has a
  timeout and a memory cap, and a pack that stops working at run time gives way to Living Room with a
  notice. The re-ported Living Room pack (network chip, Glide, Fade) still differs by 0 pixels.

Measured on the build laptop on 7 December 2026, on the software renderer. **Nothing here has been run
on the Dell Wyse 5020** (CONTRIBUTING.md rule 6). The "2 cores, below normal" rows are a rough stand-in, not
the Wyse.

## What was built

All of it sits behind the cargo feature `shell-packs` in `launcher/slint`. Without the feature, the
default build is unchanged:
- the same code, plus an empty `PackHost` component;
- `--shell-pack` prints a `MISSING:` line;
- the exe is the same size as without the spike: 14,662,144 bytes when measured, 15,157,760 bytes after
  the focus-styles merge (070dd3e), with or without the hardening below.

- **Host:** `ui/pack-host/on/pack-host.slint` places a `ComponentContainer` (experimental in Slint 1.19,
  enabled by `ui/pack-host/on/slint-project.json`) on the screen `"pack"`. `ui/pack-host/off/` is the
  empty stand-in. The core's overlays (Home button, notice, "Opening ...") are drawn above it.
- **API files a pack imports:** `ui/pack-api/tenfoot.slint` (`@tenfoot`) and `ui/pack-api/core.slint`
  (`@tenfoot-core`, used only by the core's wrapper). Both are built into the exe and served from a
  virtual folder. The draft contract is in [API.md](API.md).
- **Loading:** `src/packs/`:
  - `manifest.rs` reads and validates `pack.json`;
  - `scan.rs` checks the files and the source text;
  - `load.rs` compiles the pack with a file loader that refuses anything outside the pack and the API;
  - `bridge.rs` mirrors the core's globals into the pack and forwards the pack's focus callbacks.
- **The pack screen:** `src/screens/pack/` passes HomeData and focus to the pack through `ShellApi`.
  `open-settings`, rows and tiles act as they do on the built-in screen.
- **Command line:**
  - `tenfoot --shell-pack <folder>` loads a pack after its checks. On any problem it prints the problems
    plainly and stays on the built-in shell.
  - `tenfoot --check-pack <folder>` runs the full self-check headless in its own process.
  - `--pack-set id=value` sets a pack setting.
- **Packs**, in `spikes/0.14-shell-packs/packs/`:
  - `living-room/`, made by `port_living_room.py`: a copy of the built-in screen. Tile size, dock
    position and the running colour are settings; the weather card is in a widget slot.
  - `tall-list/`: a new layout. Its settings are the marker colour, the menu width and how much to darken
    the picture; the top-right corner is a slot (clock or weather). The backdrops are original, drawn
    by `make_backdrops.py`.
- **Bad packs:** `bad-packs/` holds 13 cases made by `make_bad_packs.py`, with the expected refusal of
  each in `expected.json`. (After the hardening: 15 cases, a good control included; 11 are refused, and
  the three ring tricks pass because the core draws the ring.)
- **Tests:**
  - `tests/packs.rs` checks both packs and every bad pack.
  - Three ignored tests: `tests/pack_shots.rs` (pictures), `tests/pack_bench.rs` (timings) and
    `spikes/0.14-shell-packs/measure.ps1` (memory and window start).

## Measurements

Raw results: `results/sizes.txt`, `results/selfcheck.txt`, `results/bench.txt` (each run labelled) and
`results/memory.txt`.

### Exe size (release, software renderer)

| Build | Bytes | |
| --- | --- | --- |
| default features | 14,662,144 | |
| `--features shell-packs` | 19,128,832 | **+4.47 MB (+30 %)** |
| default features, after the hardening (base 070dd3e: the same) | 15,157,760 | |
| `--features shell-packs`, after the hardening | 19,654,144 | +4.50 MB (+29.7 %) |

The extra is `slint-interpreter`: the Slint compiler and the interpreter. It also includes the testing
backend's software renderer, which the self-check uses.

### Compile and show (release, testing backend, software renderer, 1920x1080)

| | Living Room pack | Tall List pack | Built-in |
| --- | --- | --- | --- |
| Compile, first in the process (cold) | 22-24 ms | 11-12 ms | (compiled into the exe) |
| Compile again (warm, median of 5) | 20-22 ms | 11-12 ms | |
| Load to first full frame | 62-92 ms | 53-76 ms | 37-39 ms (first frame) |
| Window exists after start (real window, 1280x720) | 56-73 ms | 39 ms | 24-47 ms |
| Self-check, `--check-pack` (full, Lite, 1.5x) | 3.0 s, 8 items | 2.4 s, 6 items (7.6 s with the SVG backdrops) | |
| 2 cores, below normal (NOT the Wyse): compile / load to first frame | 22 ms / 85 ms | 11 ms / 53 ms | 37 ms |

The laptop is fast, so "2 cores at below-normal priority" changes almost nothing: the work runs on one
thread. Only the Wyse can say how long a pack takes there. As a rough guess, scaling by the 0.13 spike's
laptop-to-Wyse ratios, the compile might take a few hundred ms, once, at start.

### Memory (release, real window 1280x720, `--sample`, after 10 s)

| | Working set | Private |
| --- | --- | --- |
| Built-in shell, default exe | 39.7 MB | 15.9 MB |
| Built-in shell, shell-packs exe | 39.9 MB | 15.9 MB |
| Living Room pack | 56.3 MB | 30.1 MB |
| Tall List pack (SVG backdrops, first version) | 50.1 MB | 23.4 MB |
| Tall List pack (PNG backdrops, as committed; a later run where the built-in showed 35.3 / 15.7 MB) | 51.8 MB | 29.8 MB |

Loading a pack costs about 8-16 MB of working set and 8-14 MB private. Most of it is likely the
interpreter keeping its compiled document, type loader and debug info; Tall List's three decoded
full-screen PNGs are part of its share. The exe that can load packs costs nothing while it shows the built-in
shell.

### Focus-move frame time (release, software renderer, full 1920x1080 redraw per frame)

20 moves per shell, 12 frames each (n = 240), each frame a full `take_snapshot`. These are full-frame
costs; the real window redraws only the dirty part.

| | Median | p95 | Max |
| --- | --- | --- | --- |
| Built-in Living Room | 20.2-21.5 ms | 25-31 ms | 29-33 ms |
| Living Room pack | 21.8-22.0 ms | 29 ms | 31-36 ms |
| Tall List pack, first version (3 full-screen SVGs, `image-fit: cover`) | **91-109 ms** | 120-126 ms | 127-142 ms |
| Tall List pack, the same without its pictures (experiment) | 15.1 ms | 18 ms | 20 ms |
| **Tall List pack as committed** (1920x1080 PNGs, hidden at opacity 0) | **32-36 ms** | 34-48 ms | 40-97 ms |

A Living Room pack draws as fast as the built-in Living Room. **A pack can be slow, though.** Tall
List's first version spent about 75 ms a frame redrawing full-screen SVG pictures on the software
renderer. PNGs at screen size, plus `visible: self.opacity > 0` on the layers that fade out, brought it
to about 34 ms (the remainder is the two-picture cross-fade). Today's self-check does not measure speed.
It should (see "What the core needs").

## The API (draft)

See [API.md](API.md). In short:
- A pack imports one library, `"@tenfoot"`: the skin's `Tokens`, the core's `Focusable` (the only way to
  make something focusable, and it draws the core's ring), `Label` (text that reports clipping),
  `HomeData` (rows, tiles, clock, weather) and `ShellApi`:
  - `api` (version 1);
  - `rows` as shown;
  - the focused row and column, and the last ones;
  - the weather label and credit;
  - `notice`;
  - `safe-theme`.
- A pack exports a component (`Home` by default) and, if it has settings or slots, a `PackSettings`
  global whose properties match `pack.json`.
- Focus ids: `tile-r-c`, `row-r`, `open-settings` (required).

## Safety

What a pack can and cannot reach. ✔ = the core enforces it; ◐ = caught by the self-check;
✘ = not caught today.

| Risk | Status | How |
| --- | --- | --- |
| Read files outside the pack (`@image-url("../..")`, absolute paths) | ✔ | the scan refuses them, and the compiler's file loader answers only paths inside the pack or the API folder |
| `import` from outside the pack, other libraries, `std-widgets` | ✔ | the scan, plus the file loader |
| Network access | ✔ | the Slint language has none; the interpreter loads only local files through our loader |
| Run programs, read the disk, call the daemon | ✔ | the language cannot; callbacks reach only `Focus` (index-of, hover, click, back, wheel), and the core decides what a click does |
| Fonts: import a font file, name a system font | ✔ | font imports are refused; `font-family` must be a bundled family |
| Take input or the keyboard focus (`FocusScope`, `TouchArea`, `TextInput`, `Timer`, popups, windows ...) | ✔ | refused by the scan, so input reaches the core's `FocusScope` |
| Write the core's globals (`Tokens.color-focus = ...`) | ✔ | refused by the scan; `Focus` is not exported to packs |
| Cover Home, the notice or "Opening ..." | ✔ | the core draws them above the pack |
| Animate layout, size or colour (Lite mode rule) | ✔ | only `x`, `y`, `opacity` and `transform-scale-*` may be animated; `animation-tick()` is refused |
| Hide or cover the focus ring, fade it, recolour it | ✔ | the core draws the ring above the whole pack (`PackHost::core-ring`); the pack's own `FocusRing` is transparent. `tests/packs_runtime.rs` shows the core ring over `covers-ring`, `faded` and `hides-ring-sometimes` in every mode and focus style |
| Go transparent, or show no items | ✔ | the self-check refuses it, and at run time 3 s with no focusable item switches back to Living Room |
| Unreachable items, broken Home, hover not focusing, clipped labels at 1.5x | ◐ | the self-check |
| A panic in the core's pack code (a bad value, an interpreter error) | ✔ | caught, remembered, and the core switches back to Living Room (in release, `panic = "abort"`: the failure is remembered and the next start uses Living Room) |
| Endless motion when nothing changes | ◐ | the self-check requires no active animation when idle |
| Very slow drawing (huge pictures, full-screen SVG) | ✔ | the self-check refuses a pack whose focus-move frames take more than 2x the built-in Living Room's; at run time, slow frames for 3 s switch back. The limits need a Wyse test |
| Time-dependent tricks (hide the ring when the clock shows a given minute) | ✔ for the ring, ✘ otherwise | the ring is the core's, so no state of the pack can hide it; other tricks (a layout that changes at night) still get past a check at one moment |
| Huge `for` loops or big pictures to stall or fill memory | ◐ | the file limits (64 files, 8 MB per picture, 32 MB in all) bound the inputs; `--check-pack` stops after 120 s and at 512 MB (a job object caps it at 640 MB); at run time a stall shows as slow frames. A `for` over a large number is still not refused by the scan |
| Misleading text (a fake "Update now" label) | ✘ | the labels are the pack's own; the core's notice is above it, but nothing checks the words |

**Verdict:** a pack is about as dangerous as a theme. It cannot reach files, the network, programs or
input. The serious remaining risks are that it hides the focus ring in some state the check did not
visit, and that it runs too slowly for the Wyse. The core should own both, rather than trust the check.

## What the core needs before packs ship

Items 1-4 are done (see "Hardening"), apart from a bound on `for` counts in the scan.

1. **A core-drawn focus ring for packs.** Draw the ring as a core overlay at the focused item's place,
   so a pack cannot hide it in any state. `Focusable` would then only report its geometry.
2. **A speed check:** the self-check times focus-move frames on the software renderer and refuses (or
   warns about) a pack above a budget. On the Wyse, a run-time guard should drop back to the built-in
   shell if frames stay slow.
3. **A run-time fallback:** if the pack shows no focusable item, or the ring leaves the screen, go back
   to the built-in shell and say why.
4. **Limits for the check process:** a timeout and a memory cap for `--check-pack` (it already runs in
   its own process), and a bound on `for` repeat counts in the scan.
5. **API freeze:** `Tokens`, `Focusable`, `Label`, `HomeData` and `ShellApi` become a public contract
   (`docs/contracts.md`), versioned by `ShellApi.api`.
6. **Pinning:** `slint-interpreter` is pinned to `=1.19.1` with its `internal` feature
   (`create_embedded`, `debug_info`), which has no stable API. A Slint upgrade must re-run
   `tests/packs.rs`. `ComponentContainer` is still experimental in Slint 1.19.
7. **A settings screen for packs** (later phase): `pack.json` settings are validated today but there is
   no UI.
8. **The 1.19 edition:** the feature build uses edition 1.18 in `slint-project.json`. The build prints a
   warning to review the 1.19 changes.

## Hardening (second round, 7 December 2026)

Raw results: `results/selfcheck-hardened.txt`. Tests: `tests/packs.rs` (self-check, every bad pack) and
`tests/packs_runtime.rs` (run time), both passing on the laptop.

- **The core draws the focus ring.** `ui/pack-host/on/pack-host.slint` draws the core's `FocusRing`
  (`PackHost::core-ring`) above the whole pack. Packs get a copy of `core/focus.slint` whose ring is fully
  transparent (`load.rs`); it stays in the pack's tree, so the core reads the item's corner radius and the
  ring width from it. `ring.rs` finds the focused item by its accessible id (the first one not hidden),
  takes its place in the window, and puts the ring there. `runtime.rs` repeats that after every focus move
  and on every frame while something moves (a 16 ms timer that stops when nothing animates).
  - The bad packs `covers-ring` (draws over its ring), `faded` (fades its ring) and the new
    `hides-ring-sometimes` (covers the whole screen from the second column on: a trick a check at one moment
    misses) now **pass**: their tricks no longer hide anything. `tests/packs_runtime.rs` checks the core ring
    around the focused item (within 1 px) and at least 95 % of its outline in the focus colour, on all three
    and on the Living Room pack, in full, Lite and 1.5x, after 4 moves, and in every focus style.
- **Glide and Fade in `@tenfoot`.** Packs can use the core's slide and fade. The focus walk measures a
  sliding item where the slide ends inside a ComponentContainer too (the test reads the walk 30 ms into a
  Down: the same items with the same centres as after it; the faded header leaves the walk). Fast presses (6 fixed
  sequences of 40 arrows, 0-20 ms apart) end on the same item as the same presses done slowly, with the
  core ring around it.
- **Speed check** in the self-check (`check.rs`): the median frame of 6 focus moves (8 frames each, after a
  warm-up move; software renderer, 1920x1080, full redraws), against the built-in Living Room timed the
  same way in the same process. **Limit: 2x.** Release, laptop:

  | Pack | Median frame | Built-in, same run | Factor | Answer |
  | --- | --- | --- | --- | --- |
  | Living Room pack | 21.1 ms | 24.0 ms | 0.88x | passed |
  | Tall List | 14.7 ms | 19.9 ms | 0.74x | passed |
  | `slow-pictures` (new bad pack: three full-screen SVGs at 40 % opacity) | 140.5 ms | 24.2 ms | 5.8x | refused, with a hint (PNG at screen size, `visible: self.opacity > 0`) |

  Why 2x: the round-one numbers put the Living Room pack at 1.0-1.1x, Tall List with PNGs at 1.6-1.7x and
  Tall List with SVGs at 4.5-5x; 2x lets the first two through and stops the third with room on both
  sides. The factor is relative, so the check means the same on a fast and a slow PC, but the real limit
  must come from the Wyse (**needs device test**).
- **Check limits:** `--check-pack` stops after 120 s (exit 3) and at 512 MB of committed memory, watched
  every 100 ms (exit 4); a Windows job object caps the process at 640 MB for a sudden allocation. Each
  prints one plain line. Tried with nested repeaters: 1000 x 1000 hit the memory cap, 1000 x 250 the
  timeout. (A single `for` over more than 2^20 is cut by Slint to 0 rows.) Normal checks: 4-7 s, 38-53 MB;
  `slow-pictures` 26 s.
- **Run-time fallback** (`runtime.rs`, `failures.rs`): a pack started with `--shell-pack` gives way to
  the built-in Living Room, with the focus on its first item and the notice "This look stopped working,
  so Tenfoot went back to Living Room.", when
  - it does not load or its component cannot be built (at once);
  - the pack host panics (at once where panics unwind; release builds abort, so the panic hook
    remembers the pack first and the next start skips it; launcherd restarting Tenfoot **needs device
    test**);
  - frames while something moves stay slow: frames over 100 ms adding up to 3 s within 20 s, each counting
    at most 500 ms;
  - no item can take the focus on the pack's screen for 3 s.

  The failure is stored in `shell-pack-failures.json` in the config folder (`%APPDATA%	v-launcher` or
  `TV_LAUNCHER_CONFIG`) with a fingerprint of the pack's files (names, sizes, times changed). The next
  start skips the pack, with the same notice, until one of its files changes. One test per trigger in
  `tests/packs_runtime.rs` (the slow-frames test really sleeps 120 ms a frame). The limits are first
  guesses (**needs device test**).
- **Living Room re-ported** by `port_living_room.py` from today's built-in screen (network chip as
  `open-network`, Glide and Fade from `@tenfoot`). **0 pixels differ** from the built-in in full, Lite and
  1.5x and after each of 6 moves (Right, Right, Down, Left, Up, Up), with both rings drawn by the core.
  The pack compiles with two warnings ("`spacing` is set to its default value"): they come from the
  built-in screen's own source, copied as is.

Core hooks: none in `ui/core` or `src/core`. The pack screen (`src/screens/pack/mod.rs`) calls the
run-time guard; the Windows platform module gained `private_memory` and `cap_memory` (feature only).

## Licence notes

- `slint-interpreter` is published under the same licence as Slint itself:
  `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`. Shipping it
  adds no new licence terms beyond what Tenfoot already accepts for Slint.
- A pack is Slint source loaded at run time. Each pack's `pack.json` names its own licence and author.
  Both example packs say "Same licence as Tenfoot". Their art is original: the Living Room focus shadow
  comes from the built-in shell, and the Tall List backdrops are drawn by `make_backdrops.py`.
- A pack copied from someone's repository keeps its author's licence. The core should show
  `name`, `author` and `licence` from `pack.json` before enabling a pack.

## Recommendation: Reactor, Meadow and Marquee

**Build Reactor, Meadow and Marquee as packs**, with the Living Room shell staying built in as the
fallback. The work above shows that:
- a whole different layout fits the pack API;
- the core keeps input, focus, Home, the overlays and accessibility checks;
- a pack draws as fast as the built-in shell when it uses screen-size pictures.

Building the three shells as packs also tests the pack API with real shells before it is frozen.
Conditions:
1. Items 1-3 of "What the core needs" come first: the core-drawn ring, the speed check, and the
   run-time fallback.
2. The three shells are first-party packs: shipped in the installer, checked at build time by
   `tests/packs.rs`, and loadable by the same path as a pack from GitHub.
3. Each shell is measured on the Wyse (focus moves, memory, compile time at start) before it is called
   working. If the extra ~15 MB, or the compile at start, is too much on the Wyse, a shell can still be
   compiled into the exe from the same `.slint` files: the pack API does not stop that.

## Screenshots

Taken by `cargo test -p tenfoot-ui --features shell-packs --test pack_shots -- --ignored` (testing
backend, software renderer, 1920x1080). Stored in `spikes/0.14-shell-packs/shots/` (not committed):

| Picture | Shows |
| --- | --- |
| `pack-living-room-full-1x.png` | the Living Room pack; 0 pixels differ from `builtin-living-room-full-1x.png` |
| `pack-living-room-lite-1x.png`, `pack-living-room-full-1.5x.png` | Lite mode and 1.5x text; identical to the built-in pictures |
| `pack-living-room-move1-right.png`, `pack-living-room-move2-down.png` | after Right, then Down; identical to the built-in |
| `pack-tall-list-full-1x.png` | Tall List: the word menu, "Watch" focused, its apps beside it over the dusk backdrop |
| `pack-tall-list-move1-right.png` ... `move4-right.png` | moving into the app list, back, down to "Make it yours" (night backdrop) and right |
| `pack-tall-list-lite-1x.png`, `pack-tall-list-full-1.5x.png` | Lite mode and 1.5x text |
| `pack-tall-list-settings-changed.png` | the same pack with other `pack.json` settings (marker colour, menu width, darkness) |
