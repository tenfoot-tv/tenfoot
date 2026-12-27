# Spike 0.13: the Living Room home screen in Slint

**Question (owner):** can the home screen in a native Rust UI (Slint) look as good as the current
React/WebView2 Living Room shell, while using clearly less memory and starting faster?

**Short answer:** yes on this laptop, with one test left for the Wyse.
- **Looks:** the Slint home screen is very hard to tell apart from the React one (no visible downgrade;
  every difference is listed below).
- **Memory:** with Slint's software renderer it runs as **one process using about 42 MB (18 MB
  private)**. The Tauri/WebView2 version runs as **7 processes using about 430–450 MB (210–235 MB
  private)**: about 10× less working set and more than 10× less private memory. With the GPU renderers
  (femtovg, Skia) Slint uses 170–210 MB, mostly graphics-driver memory.
- **Idle CPU:** Slint is at or near 0 %; WebView2 is about 1.3 % of one core with nothing changing.
- **Not answered here:** whether focus moves stay smooth on the Wyse's GPU or CPU. The Slint focus-move
  timing was lost in a laptop freeze, and GPU tests no longer run on this laptop (see "Measurements").

Everything below was measured on this laptop on 6 December 2026. **Nothing here has been run on the
Dell Wyse 5020** (CONTRIBUTING.md rule 6): the "weak device" row is an approximation only.

## What was built

`spikes/0.13-slint-home/` (crate `slint-home-spike`, binary `tenfoot-slint`), Slint 1.19.1:

- `ui/app.slint`: the Living Room home (wallpaper, both scrims, clock and date in Lexend, the network
  chip and the Settings button, the weather card with a 5-day forecast and the shell's own line icons,
  floating docks with titles, 4 tiles per dock width with the next row peeking in) and a minimal
  **Big & Clear** one-line layout from the same rows and skin (F7 switches).
- Focus: the core's thick ring (0.3 rem at 0.25 rem offset plus the dark inner ring), growth by the
  skin's `focusScale` (≤ 1.06) in `focusMs` (150 ms), the same prepared `focus-shadow.png` faded in (no
  blur), Down slides the rows so the focused row takes the first row's place and fades the header, Up
  from the first row reaches Settings, wide rows slide sideways only as far as needed. Lite mode drops
  the shadow; the only things that move are scale, opacity and position.
- `src/skin.rs`: loads a SkinV1 at run time (a `skin.json` or a `TVL1-` theme code, decoded and
  validated with `launcher_core::theme`), F5 cycles the skins given on the command line.
- `src/style.rs`: the "Tenfoot style sheet" (pack.css) proof, parsed with `cssparser`, F6 reloads it.
- `src/data.rs`, `src/icons.rs`: the sample rows and weather of `core/data/sample.ts`; the icons are the
  shell's own SVG paths, rasterised by Slint at the size drawn.
- Input: arrows, Enter, Esc, Home; `--text 1.5`; `--lite` (F8 toggles). `--keys down,right` and
  `--bench-focus 20` drive focus from inside the program (no synthetic keys reach the desktop).
- Accessibility: tiles and the Settings button carry `accessible-role: button` and a label; a polite
  live region names the focused item (see "Accessibility").

Run (from the worktree root):

```
cargo build --release -p slint-home-spike                      # femtovg (default)
cargo build --release -p slint-home-spike --no-default-features --features skia
cargo build --release -p slint-home-spike --no-default-features --features software
target\release\tenfoot-slint.exe --skin launcher\ui\src\shells\living-room\skin.json ^
    --skin spikes\0.13-slint-home\skins\daylight\skin.json ^
    --skin spikes\0.13-slint-home\skins\plum-night.code.txt --skin spikes\0.13-slint-home\packs\ocean\skin.json
```

Keys: F5 next skin, F6 reload pack.css, F7 Living Room / Big & Clear, F8 Lite on/off.

## Measurements

**Conditions:** this laptop, Windows 11 Pro, 6 December 2026. Each run started the program, waited
10 s at home, measured every process in its tree (working set and private bytes), then measured idle CPU
over 30 s and closed the tree.
- **React (Tauri):** `tenfoot.exe` built from main, with `TV_LAUNCHER_WINDOWED=1` and a temporary config.
  No daemon was running.
- **Slint:** three builds of the spike, one per renderer.
- **Two runs:** the second run is a repeat, and stopped partway when the laptop froze (below). Where
  both exist, both are shown as "run 1 / run 2".

| Version | Processes | Working set (MB) | Private (MB) | First frame (ms) | Idle CPU (30 s, % of one core) |
| --- | --- | --- | --- | --- | --- |
| **React + WebView2** (Tauri) | 7 (`tenfoot` + 6 `msedgewebview2`) | 427 / 454 | 217 / 235 | 300 / 1033 | 1.30 / 1.35 |
| Slint femtovg (OpenGL), 1600×900 | 1 | 208 / 168 | 176 / 152 | 3273 (cold) / 771 | 0 / 0.05 |
| Slint femtovg (OpenGL), 1920×1080 | 1 | 178 / 186 | 156 / 169 | 694 / 651 | 0.05 / 0.73 |
| Slint femtovg, Lite, 1600×900 | 1 | 168 | 146 | 859 | 0 |
| Slint Skia, 1600×900 | 1 | 206 | 163 | 1970 | 0 |
| **Slint software renderer**, 1600×900 | 1 | **42** | **18** | **299** | **0** |

**"Weak device" approximation:** 2 cores by affinity, below-normal priority, on this laptop. **Not the
Wyse.**

| Version | Working set (MB) | Private (MB) | First frame (ms) | Idle CPU |
| --- | --- | --- | --- | --- |
| React + WebView2 | 432 | 208 | not caught | 1.46 % |
| Slint femtovg | 167 | 137 | 949 (the program's own marker) | 0.26 % |
| Slint software | 54 | 20 | 343 (the program's own marker) | 0.16 % |

**Program size:**
- React: `tenfoot.exe` is 4.8 MB, plus the **WebView2 runtime**. It is built into Windows 11 but has to
  be installed on Tiny10 (several hundred MB on disk; size not measured here).
- Slint: one `.exe` with no runtime to install: 10.2 MB with femtovg or the software renderer, 17.8 MB
  with Skia. Fonts and pictures are loaded from files, as in the React build.

**Focus-move cost:**
- React, in headless Edge, 20 moves: median frame 16.7 ms, 95th percentile 17 ms, worst 17.3 ms (full),
  18.4 ms (Lite). That is a steady 60 frames per second.
- Slint: **not available.** The spike has a `--bench-focus 20` flag for this, but its results were not
  saved before the freeze.

**Reading the numbers:**
- First-frame times swing a lot between runs. The cold femtovg start (3.3 s) includes the driver
  compiling its shaders. Treat start-up as "both well under a second when warm, software fastest".
- The GPU renderers' memory is mostly the graphics driver's, so the software renderer's 42 MB is the
  number to compare with WebView2's 430 MB.
- The software renderer was measured at 1600×900. At 1920×1080 it needs a bigger frame buffer, about
  +2.5 MB (a guess, not measured).

**Why the numbers stop here:** during the repeat run the laptop froze hard and restarted (Windows logged
an unexpected shutdown with no crash code). It happened during the OpenGL runs, while a full build check
was also running. The cause is not proven; the laptop's AMD driver had a hang before, on 30 November.
Since then, the project rules forbid GPU renderer benchmarks and parallel heavy jobs on this laptop
(CONTRIBUTING.md, "Safety on the build laptop"). The rest of the measurements belong on the Wyse.

## Screenshots

All under `spikes\0.13-slint-home\shots\` in the worktree the spike ran in
(gitignored). Slint pictures come from the app's own `take_snapshot()` at 1920×1080; React pictures
from headless Edge (Playwright, 1920×1080) serving the main checkout's built `launcher/ui/dist`
(read-only), with the sample data.

| What | React (WebView2 engine) | Slint (femtovg) |
| --- | --- | --- |
| Full, 1× text | `react-full-1x.png` | `slint-full-1x.png` |
| Full, 1.5× text | `react-full-1.5x.png` | `slint-full-1.5x.png` |
| Lite, 1× | `react-lite-1x.png` | `slint-lite-1x.png` |
| Lite, 1.5× | `react-lite-1.5x.png` | `slint-lite-1.5x.png` |
| Down pressed (rows slide, header fades) | `react-skin-default-down.png` | `slint-full-1x-down.png` |
| Settings focused (Up from row 1) | (not taken) | `slint-full-1x-settings.png` |
| Skin: Living Room default | `react-skin-default.png` | `slint-skin-default.png` |
| Skin: Daylight (light, other fonts and radii) | `react-skin-daylight.png` | `slint-skin-daylight.png` (+ `-down`) |
| Skin: Plum night (from a `TVL1-` code) | `react-skin-plum-night.png` | `slint-skin-plum-night.png` (+ `-down`) |
| Pack: Ocean (pack wallpaper, pack icon, pack.css) | (React has no pack.css) | `slint-pack-ocean.png`, `slint-pack-ocean-right.png` |
| Pack: refused sheet (look unchanged) | | `slint-pack-bad-refused.png` |
| Big & Clear (second layout) | | `slint-bigclear-default.png`, `-daylight`, `-ocean`, `-1.5x` |
| Focused tile close-up (React / Slint full / Slint Lite) | `crop-shadow-compare.png` | |
| Software renderer | | `slint-software-full-1x.png` |

## Visual comparison (honest)

At 1× text the two are hard to tell apart side by side: same wallpaper, scrims, fonts, sizes, positions
(within 2–4 px), ring, tile colours, icons and forecast. Every difference found:

| Difference | Seen | Fixable? |
| --- | --- | --- |
| **Font rendering.** Slint rasterises glyphs itself; Edge (Skia + its own hinting) gives slightly crisper, thinner stems on the small text. Shapes, weights, spacing and kerning are the same (same TTF files, static 450 and 650 instances): at 2× zoom the weather card lines up letter for letter. | `crop-text-compare.png` (top React, bottom Slint, 2×) | Not exactly, and not needed: it reads equally crisp from the sofa. |
| **Anti-aliasing of shapes.** Rounded rectangles, the ring and the line icons: no difference visible at 2×. | crops | Same. |
| **The ring.** Same width (0.3 rem), offset and inner dark ring; corner radii follow the tile. | `crop-shadow-compare.png` | Same. |
| **The shadow.** The same `focus-shadow.png`, same insets, faded in over 150 ms. Identical. | crop | Same. |
| **The scrims.** The top-to-bottom gradient is identical; the corner scrim is a CSS radial gradient in React and a 256×256 prepared picture in Slint (Slint has a `@radial-gradient`, but only circles at the centre). The banding is invisible at 1×. | full shots | Same to the eye. |
| **Line height.** Tile names on two lines (1.5×, "The Roku Channel") sit slightly tighter in React (CSS 1.25) than in Slint (font default); the 1.5× dock starts ~8 px lower in Slint. | `*-1.5x.png` | Yes, with explicit line boxes like the clock. |
| **Weather days at 1.5×.** React's grid (`minmax(max-content, 1fr)`) makes the card ~60 px wider with more room between a day name and its icon. | `*-1.5x.png` | Yes (a width rule in the Slint layout). |
| **Day names.** React's sample data builds dates with `toISOString()` (UTC), so in the evening (US time) React shows "Today, Tue, Wed…" on a Sunday; Slint shows "Today, Mon, Tue…". A React sample-data quirk, not Slint. | weather card | React side. |
| **Lite mode in React keeps the shadow.** The skin's inline `--shadow-opacity-focused: 1` on `<html>` beats the `:root[data-mode="lite"]` rule in `theme/tokens.css`; checked in headless Edge: `data-mode=lite`, computed `--shadow-opacity-focused: 1`, the focused slot's `::before` opacity 1. React's full and Lite pictures are pixel-identical. Slint's Lite drops the shadow. | `react-lite-1x.png` | **A React bug to fix in Phase 1** (not touched here). |
| **A light skin with `wallpaper: none` in React** still draws the shell's dark fallback gradient under the light colours, so Daylight's dark clock is nearly unreadable (`react-skin-daylight.png`). Slint draws the skin's `background` colour. | daylight shots | **A React bug** (the Living Room's `--shell-living-room-wallpaper-gradient` layer is always drawn). |
| Settings tile: both shells leave it out of the rows (the header has a Settings button). | | Same. |

Verdict on looks: **no visible downgrade** in the Slint version at normal viewing; the differences are
sub-pixel text rendering and two layout details at 1.5× that are fixable.

## Custom styles: does every skin field carry over?

Skins are loaded **at run time** from `skin.json` files or `TVL1-` codes, not compiled in. F5 switches
skins without a restart. Three skins are shown in both versions:
- the Living Room default;
- Daylight, a light skin with other fonts and radii;
- Plum night, decoded from a theme code.

| SkinV1 field | Slint prototype | Verdict |
| --- | --- | --- |
| `colors`: background, surface, surfaceStrong, text, textMuted, accent, onAccent, focus, focusInner, scrim, warning (11 roles) | All 11 applied live; `contrast_warnings()` runs at load | **As-is** |
| `fonts.body`, `fonts.display` | Any bundled family, switched live (Daylight uses Atkinson for the clock) | **As-is** (bundled fonts only, the same rule as today) |
| `textScale` | Multiplies with the user's text size (`--text 1.5`) | **As-is**; two layout details at 1.5× need work (see "Visual comparison") |
| `radii.tile`, `radii.card`, `radii.dock` | Applied live | **As-is** |
| `wallpaper.ref`: `bundled:`, `pack:`, `none` | All three work; `none` shows the background colour | **As-is**. Slint handles `none` *better* than React today (React bug, above) |
| `wallpaper.ref`: `user:` | Not wired in the prototype (same code path as `pack:`) | **Small work** |
| `wallpaper.accent` (accent colour picked from the picture) | Not in the prototype | **Needs work** (read the picture's colours in Rust; no harder than in TypeScript) |
| `motion.focusMs`, `focusScale` (≤ 1.06), `shadows` | Applied live; the focus growth uses the skin's time and size | **As-is** |
| `motion.screenMs` | Passed to the UI; no screen-to-screen animation in this one-screen prototype | **As-is** for the value; screens not built |
| `sounds` | Not in the prototype (off by default in the plan) | **Needs work** (Slint has no audio; a small Rust audio crate or the daemon would play them) |
| `shellTokens` | Read by name (dock position, gaps, tile size, hairline, weather colours) | **As-is** |

| Theme-pack part | Verdict |
| --- | --- |
| Pack wallpaper | **As-is** (`slint-pack-ocean.png`) |
| Pack icon replacing a tile's icon | **As-is** (`slint-pack-ocean-right.png`) |
| Theme code (`TVL1-…`) | **As-is**: the same `launcher_core::theme` decoder |
| Free-form `theme.css` | **Can't.** Replaced by the Tenfoot style sheet (`pack.css`, below): named parts, an allow-list of properties, refused with a plain message otherwise, and the focus ring can never be changed |
| A different layout | **Can't be done by a pack** in either version; a layout is a **shell** (F7 shows Big & Clear built from the same data and skin) |

## What was hard

- **Line height.** Slint's `Text` has no `line-height`. The clock and temperature use CSS `line-height: 1`;
  the first version sat 20–40 px lower than React until each got a box one font-size tall with the
  glyphs centred, and "PM" placed on the clock's baseline by hand from `font-metrics`. Multi-line tile
  names still use the font's own line spacing, not 1.25.
- **Components have no size by default.** The focus ring, written as a component placed inside a tile,
  drew as a 10 px yellow dot in the middle of the tile until it was given `x, y, width, height`
  explicitly. The same applied to a theme pack's icon (it drew at its natural size, over the dock title).
  Easy to fix, easy to miss: a screen test like the shell contract test would be needed in Slint too.
- **Measuring layout.** React measures the docks (`offsetTop`) to slide the rows; Slint needs a
  `changed height` callback writing the first dock's height back to a property. It works, but it is the
  kind of two-way binding Slint warns about.
- **No CSS cascade.** Every themable property is an explicit `set-x ? x : default` expression per part,
  which is why the style sheet is limited to named parts and an allow-list.
- **Build time.** A clean release build of the crate (LTO, one codegen unit) takes about 5 minutes on
  this laptop; an incremental one about 2. The Skia build takes longer (it downloads a prebuilt Skia).
- **Accessibility property rules.** `accessible-role` must be a constant expression, so one Chip
  component cannot be "text" or "button" by a property; the role is set where it is used.

## Slint's licences, for an open-source project

Checked on slint.dev/pricing and the repository's `LICENSE.md` (6 December 2026):

Tenfoot is open source under a permissive licence: anyone may do anything with it, and it will never
be closed. Read from that position:

| Licence | What it allows | Fit for a permissive Tenfoot |
| --- | --- | --- |
| **GPLv3** | Any application, embedded systems included, if the application is GPLv3 too. | **Poor fit.** Linking Slint under GPLv3 would force copyleft on every Tenfoot binary that contains it, which a permissive project does not want. |
| **Royalty-free 2.0** | Desktop, mobile and web applications of any licence, at no cost, *if the application discloses that it uses Slint* (for example the `AboutSlint` widget or the Slint badge). **Embedded systems are excluded**; the licence targets "one application among many" on a general-purpose computer. | **Works for the Windows build** if Tenfoot's "About" screen names Slint. **Open question (a guess, to check with Slint):** does a dedicated appliance (the Debian/Raspberry Pi build, which boots straight into Tenfoot) count as an "embedded system"? If it does, this licence would not cover it. |
| **Commercial** | Any application, embedded included; paid subscriptions and, for embedded, per-device royalties. | Not wanted for a free project; only relevant if the appliance question goes the wrong way. |

**What a permissive Tenfoot means for choosing Slint:** Tenfoot's own source can stay MIT/Apache
(permissive) whatever Slint's licence, because Slint is a dependency, not part of Tenfoot's code. Each
**distributed binary** that includes Slint is bound by Slint's terms as well: under Royalty-free 2.0 that
means keeping the "uses Slint" notice on the About screen, and anyone who redistributes or forks a
binary must keep it too. A fork that removes the notice, or ships Slint inside an embedded product,
needs GPLv3 or a commercial licence from Slint; the Tenfoot source itself is unaffected. (The workspace
`Cargo.toml` still says `license = "UNLICENSED"`; the chosen permissive licence belongs there.)

## Accessibility (AccessKit and UI Automation)

- Slint 1.19 with the `accessibility` feature uses **AccessKit** through `accesskit_winit`
  (`accesskit_windows` 0.35 is in `Cargo.lock`), which exposes the element tree to **UI Automation** on
  Windows (Narrator, NVDA). Elements take `accessible-role`, `accessible-label`,
  `accessible-description`, `accessible-item-selected`, `accessible-live-region` and others (read from
  the Slint 1.19 compiler's property list).
- In the spike: every tile is a `button` with the app's name and `item-selected` when focused; the
  Settings button is a `button`, the network chip `text`; a polite live region names the focused item.
- **Not done, and needs work:** Tenfoot's focus is one `FocusScope` that moves a highlight, so UI
  Automation's focus stays on that scope; a screen reader hears the live region but cannot walk the
  tiles as focusable items. Slint has `accessible-delegate-focus` for this; wiring it to the
  row/column focus model is a real piece of work. **Not tested with Narrator or NVDA** (needs a test).
- The WebView2 version gets the browser's whole accessibility tree (ARIA, headings, `aria-label`) for
  free; today's React shell uses it.
- The visual accessibility rules (ring ≥ 4 px, 7:1 text, large text) carry over: the ring is drawn by
  the shell outside every themable part, and the skin's `contrast_warnings()` runs at load.

## Theme packs

Pieces a pack carries (plan-amendments "Themes and shells" §4, plus the owner's additions):

| Pack part | In the Slint prototype |
| --- | --- |
| `skin.json` | Loaded at run time, every field (see "Custom styles"). |
| Wallpapers (`pack:<file>`) | Works: `packs/ocean/wallpapers/ocean.jpg` (shot `slint-pack-ocean.png`). React's preview shows a built-in picture for `pack:` refs until the pack is installed. |
| Pack icons (`icons/<tile id>.svg|png`) | Works: `packs/ocean/icons/stremio.svg` replaces Stremio's monogram (`slint-pack-ocean-right.png`); `currentColor` takes the tile's text colour. |
| Small CSS file | Replaced by the **Tenfoot style sheet** (pack.css), below. |
| Theme code (`TVL1-…`) | Decoded with `launcher_core::theme::code` (`skins/plum-night.code.txt`); `--make-code` writes one. |
| Sounds | Not in the prototype (off by default in the plan; Slint has no audio, the daemon or a small crate would play them). |

### The Tenfoot style sheet (pack.css)

`src/style.rs`, about 300 lines with tests. `cssparser`'s tokenizer, then a hand-written reader:

- **Selectors:** `.tile`, `.tile:focus`, `.dock`, `.dock-title`, `.header`, `.clock`, `.weather-card`,
  `.chip`. Nothing else (no `body`, no combinators, no other pseudo-classes).
- **Properties:** `color`; `background` (colour, `linear-gradient(<deg>|to <side>, 2–3 stops)`, or
  `url(<file in the pack>)`); `border-color`, `border-width` (rem, at most 0.6), `border-radius` (rem);
  `font-family` (a bundled family only), `font-size` (rem, at least 1.2), `font-weight`; `padding`, `gap`
  (rem); `opacity` (0.6 to 1, so text keeps its contrast); `box-shadow: url(<picture in the pack>)` only.
- **Refusals,** one plain line each, and the whole sheet is refused (the skin's look stays):
  `outline`/ring properties ("the focus ring is drawn by the launcher and cannot be changed"), unknown
  properties ("layout stays with the shell"), blurred shadows, text under 1.2 rem, `!important`,
  `@import`/`@media`, web addresses or `..` in `url()`, unknown fonts, unknown parts. Real output for
  `packs/bad/pack.css`:

  ```
  The style sheet spikes\0.13-slint-home\packs\bad\pack.css is not allowed:
    - .tile:focus: tile:focus { outline }: the focus ring is drawn by the launcher and cannot be changed
    - .tile: display is not one of the properties a pack may set (layout stays with the shell)
    - .tile: box-shadow may only name a prepared picture: url(shadow.png); blurred shadows are not allowed
    - .dock-title: font-size 0.6rem is too small to read from the sofa (at least 1.2rem)
    - "body" is not a part name; use one of .tile, .tile:focus, .dock, .dock-title, .header, .clock, .weather-card, .chip
  ```
- **The ring cannot be touched:** it is not a part, ring properties are refused, and it is drawn after
  and outside the tile's own opacity, so even `opacity` on `.tile` cannot fade it.
- Text-on-background contrast under 4.5:1 on one part is a warning (printed), not a refusal.
- Two sheets, two looks: `packs/ocean/pack.css` (gradient docks, small radii, a light focused tile, an
  Atkinson clock) and `skins/daylight/pack.css` (flat white cards, a larger blue row title, a darker
  tile edge). F6 reloads the sheet without a restart.

**How much of a typical theme pack this covers (estimate, not measured on real packs):** the things a
pack usually changes on this screen (colours of each surface, gradients, a texture or picture behind a
dock, corner radii, borders, the font of a part, its size and weight, spacing inside a part, a prepared
shadow) are covered: roughly 80–90 % of what a "re-skin" wants. **It cannot:** move or resize anything
(the dock's position, tile width, the number of tiles across, header layout); hide or add elements;
animate anything (keyframes, a pulsing orb such as the "Reactor" idea); use blur, filters or
`backdrop-filter`; style states beyond `:focus`; target one tile. Those need a **shell** (built into the
app), or shell tokens in the skin (which already move the dock, the gaps and the tile size).

## Raspberry Pi note

- Slint's **LinuxKMS** backend draws straight to the display through DRM/KMS, with no X11 or Wayland:
  femtovg on **OpenGL ES 2.0**, Skia on GLES 2.0 or Vulkan, or the software renderer with no GPU at all;
  input through libinput (Slint docs, 6 December 2026; the docs call the backend "still experimental").
  `i-slint-backend-linuxkms` 1.19.1 is already in this workspace's registry.
- A Pi 4/5 (VideoCore VI/VII, GLES 3.1) should run the femtovg build; the software renderer is the
  fallback with no GPU driver. **Guess:** the 1080p wallpaper plus scrims is the heaviest part; the
  software renderer redraws only damaged regions, so focus moves should stay cheap. **Not tested on a
  Pi or the Wyse.**
- WebKitGTK on a Pi is the alternative the plan names; it was not measured here.

## Recommendation

**What the evidence shows:** Slint passes the owner's two conditions on this laptop. It shows **no visible
downgrade**, and it uses **about a tenth of the memory** with the software renderer (one process, 42 MB,
against seven processes and 430 MB), with no idle CPU. Skins, packs, theme codes and a second shell carry
over, and a safe CSS subset replaces free-form `theme.css`. This also suits the Raspberry Pi (LinuxKMS,
no browser engine).

**Before deciding to rebuild, three things to settle (in this order):**
1. **A Wyse test of focus movement.** Run the software and femtovg builds on the Dell Wyse 5020 with
   `--bench-focus 20`, at 1920×1080, full and Lite. This decides whether the software renderer stays
   smooth on that CPU, or whether femtovg works reliably on the Radeon HD 8330E. It is the one number
   that can still overturn the result. It also must not run on this laptop (see "Measurements").
2. **The licence question.** Ask Slint whether a Tenfoot appliance that boots straight into the launcher
   (the Debian/Pi build) counts as "embedded" under Royalty-free 2.0.
   - If not, Tenfoot can stay permissive (MIT/Apache) with a "Uses Slint" line on the About screen.
   - If it does, the appliance build needs another answer.
3. **Accessibility for screen readers.** Wire Slint's `accessible-delegate-focus` to the row and column
   focus model, so Narrator and NVDA can walk the tiles. The WebView2 build gets this for free today.

**If all three come back well:** move both builds to Slint together, as the plan's "one interface for
both builds" rule requires. Tauri + React stays as the Windows trial until then. Do not rebuild before the
Wyse numbers are in.

**Not tested:** everything on the Wyse and the Pi, screen readers, and the GPU renderers' stability on the
Wyse's driver.
