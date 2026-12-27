# Motion audit: Tenfoot Slint build (read-only)

- Branch `slint-rebuild`, HEAD `3317e2a` plus the uncommitted working tree as of 18 Dec 2026.
- Scope: `launcher/slint/ui` (core focus, shells, player, screensaver, moving layer), the Rust that drives
  Timers (`src/app/moving.rs`, `src/screens/crossbar/paint.rs`), and the mpv video controls
  (`crates/launcherd/assets/video-controls.lua`).
- Method: source reading only, plus the existing screenshots in `shots/`. Nothing was built or run.
- Bar: CONTRIBUTING.md rule 5 (plan §6.4), `DESIGN.md` "Motion", `docs/contracts.md` (skin focusMs ≤ 150,
  screenMs ≤ 200, focusScale ≤ 1.06), and common motion-audit rules where they fit a software-rendered
  10-foot UI. Web-only advice (CSS, compositor, GPU) is left out.

## Verdict

The motion system is solid. There is one curve (`MotionTokens.ease`, `tokens.slint:347-349`). Every
duration comes from tokens. Reduced motion sets `motion-focus` and `motion-screen` to 0 ms
(`tokens.slint:262-264`). Glide and Fade report where they are heading, so fast presses end where slow
ones do. Every continuous animation sleeps after a set time and stops in Lite mode and with movement off.
The problems are in how the layers are put together, not in the curves:

- The default focus fill (`lift`) appears instantly while the shells' own fills fade in.
- That fill ignores `own-mark`.
- Some shells resize text and glows at once while the picture beside them is still gliding.

## Recon

- **Stack:** Slint 1.x on the software renderer. Motion is made of `animate` blocks, Timers driven by
  `animation-tick()`, and Rust painting pixel buffers (the Crossbar waves, the visualizers, the cat's nod).
- **Tokens:**
  - `Tokens.motion-focus` is 150 ms and `Tokens.motion-screen` is 200 ms. Both go to 0 under
    `reduce-motion` (`tokens.slint:255-267`).
  - `Tokens.focus-scale` is capped at 1.06 and `shadow-opacity-focused` is 0 in Lite.
  - `MotionTokens.ease` is `cubic-bezier(0.2, 0.8, 0.2, 1)`.
  - Per-screen durations are derived from these tokens (`crossbar/tokens.slint:70-71`,
    `player/tokens.slint:57`) or hard-set from an original design (`blue-bar/tokens.slint:114-119`).
- **Personality:** calm, crisp TV UI. There is one bouncy exception by design (the cat).
- **Frequency map:**
  - 100+ per session: focus moves (fill, ring, tile growth, row Glide), the Crossbar list and column
    moves, the Blue Bar word slide.
  - Tens: the Crossbar column turn, the header Fade, the notices, the player waking from calm.
  - Occasional: the player going calm, the video controls showing and hiding, the moving background
    starting and stopping.
  - Rare: the screensaver, the shelf entrance.

## The earlier finding, checked

"In `lift`, a focused Living Room tile gets two light layers, one instant and one faded." **Confirmed,
and it is wider than reported.**

- `ui/core/focus.slint:167-171` creates the wash with `if has-focus && Tokens.focus-brighten > 0:`. A
  conditional element is created and destroyed and cannot animate, so the 19 % `color-text` wash appears
  at once. It is drawn after `content` (`focus.slint:137-139`), so it lies over the icon and the label.
- `ui/screens/living-room/screen.slint:489-497` fades `LivingRoomTokens.focus-lift` (`#ffffff1a`,
  `living-room/tokens.slint:32`) in over `Tokens.motion-focus`, under the icon and the label.
- In `lift` (the default, `tokens.slint:228`) both layers apply. The fill jumps to about 19 % and then
  eases on to about 27 %. That is brighter than the 19 % the owner chose on 17 Dec.

**New:** the wash does not check `own-mark` (`focus.slint:94-95` computes `ringed`, but line 168 never
reads it). So it also draws:

- over Crossbar's focused entry (`crossbar/screen.slint:166` `own-mark: true`). It shows as a grey box
  around "Stremio" in `shots/sizes/1920x1080-crossbar.png` (17 Dec 23:19), although commit b553636 says
  "no frame on Crossbar's main menu";
- over every Blue Bar item (`blue-bar/screen.slint:175, 294, 371, 387, 410, 621, 986`), the shell
  "rebuilt 1:1 from one that had no ring";
- over the player's calm page, whose only item fills the screen (`player/screen.slint:324-333`). Read
  from the code, the whole screen gets a 19 % wash while the page goes calm. The calm pictures in
  `shots/slint/player/*-calm.png` don't show this, but that test sets `calm` directly
  (`tests/player.rs:122`) and may not move the focus to `player-wake`. **Needs a picture with
  `player-wake` focused in `lift`.**
- over the glass-look rows and controls (`core/rows.slint:33, 123`, `core/basics.slint:362`, …).

It also doubles up with the faded fills that other shells draw for themselves: Lavender
(`lavender/screen.slint:95-102`), Rainy Window (`rainy-window/screen.slint:127-139`), Pop Sticker
(`pop-sticker/screen.slint:282-294`) and Split (`split/screen.slint:62-69`).

## Findings (ordered by leverage)

| # | Severity | Category | Location | Finding | Fix summary |
| --- | --- | --- | --- | --- | --- |
| 1 | HIGH | Cohesion / purpose | `ui/core/focus.slint:167-171`; `living-room/screen.slint:489-497` | The default-style wash appears instantly on every focus move while the shells' fills fade over 150 ms, so the focus pops and then keeps brightening. It ignores `own-mark` (Crossbar, Blue Bar, the calm player page) and doubles the Living Room fill. This is the most frequent motion in the product. | Fade the wash over `motion-focus` (plan 001). Drop Living Room's own `focus-lift` layer while the core draws the wash (plan 001). Respect `own-mark` once the owner confirms (plan 002). |
| 2 | MEDIUM | Cohesion / physicality | `crossbar/screen.slint:158-161, 183-192, 206-209, 229-245`; `pop-sticker/screen.slint:267-337, 667-674` | Within one item, some parts glide and some jump. In Crossbar, the art grows over `CrossbarTokens.move` (280 ms), but the name's size and place (`words.x = box-w + gap`), the glow's size and visibility, and the item's height all change at once. Pop Sticker's hero grows its box over 150 ms while its padding, icon and name size snap. On every move, the label lands before its picture. | Move the words with the art and fade the glow in over the same time (plan 003). Feel-check Pop Sticker. |
| 3 | MEDIUM (owner call) | Easing and duration | `crossbar/tokens.slint:69-71` (move 280 ms, turn 240 ms); `blue-bar/tokens.slint:114` (menu 300 ms); growth: `crossbar/tokens.slint:26, 38` (icon ×1.2, art ×1/0.62 = +61 %), `pop-sticker/tokens.slint:83-85` (hero 16 vs 11.2 rem = +43 %) | Owner designs that go past rule 5 (150 ms focus moves, at most 6 % growth) and the skin contract on the most frequent action in those shells. Blue Bar's times don't follow the skin's `motion-focus`, so a skin cannot speed them up. | Not a defect to fix unasked. Either record an exception for the faithful rebuilds in `docs/decisions.md`, or derive Blue Bar's 300 ms from `Tokens.motion-focus`, as Crossbar does. |
| 4 | MEDIUM | Interruptibility (asymmetric timing) | `player/tokens.slint:57`; `player/screen.slint:87, 109-113, 143-148, 245` | Going calm and waking both take `calm-move` = 500 ms. Waking answers a key press and should snap; only the system-initiated calm should take its time. The mpv video controls, meant to feel the same, show and hide instantly (`video-controls.lua:291-307`). | Wake at `Tokens.motion-screen`; keep 500 ms for going calm (plan 004). |
| 5 | MEDIUM | Performance (Wyse) | `crossbar/screen.slint:493, 519-525`; `rainy-window/screen.slint:277, 317-323` | Crossbar's waves (a Rust pixel buffer repainted 20 times a second, `paint.rs:200, 286-288`) and Rainy Window's own rain keep running under the screensaver. `MovingLayer` already stops (`core/moving/layer.slint:127`). With "logo-2", that is 3 minutes of hidden repainting. | Add `&& !ScreensaverState.active` to both conditions (plan 005). |
| 6 | MEDIUM | Accessibility | `core/screensaver/tokens.slint:14-19`; `screensaver.slint:92-98` | With movement off, the card jumps `speed × 1 s` (one sixth of the screen width, about 320 px at 1080p) every second, forever. A steady once-a-second jump is the kind of repeated motion that reduced-motion users are trying to avoid. | Under `reduce-motion`, move far less often (for example every 15 s, to the next place on its path) and keep the colour change. Owner call on the interval. |
| 7 | LOW | Missed / cohesion | `core/moving/layer.slint:154-172`; `src/app/moving.rs:196-203`; `rainy-window/screen.slint:349-369` | The moving background (visualizer, rain, cat) is cut, not faded, when it falls asleep after 5 minutes (often while music plays), and it pops back on the next key. This follows the documented choice ("the picture shows again", `moving/tokens.slint:6-8`), and a full-screen fade costs a lot on the software renderer. | Keep as designed. If it ever bothers the owner: freeze the last frame, as Crossbar's waves already do, instead of removing the layer. |
| 8 | LOW | Exit | `living-room/screen.slint:1033-1047, 1066-1071`; `one-row/screen.slint:371-385` | When a notice clears, `Nav.notice` becomes "" at once. The box shrinks to an icon-only pill and then fades over 200 ms. | Keep the last text in a property while the box fades out; clear it after. |
| 9 | LOW | Easing | `blue-bar/screen.slint:650-652` | `animate opacity { duration: BlueBarTokens.fade-ms; }` has no easing, so Slint uses linear. It is the only `animate` without `MotionTokens.ease`, on the word crossfade that runs with every menu move. | Add `easing: MotionTokens.ease;`, unless the original used linear (owner check). |
| 10 | LOW | Accessibility / copy | `tokens.slint:265`; `settings/screen.slint:549` | With "No movement" on, `focus-scale` still applies, so the focused tile still grows (instantly). The hint says "Nothing slides or grows." | Either `focus-scale: reduce-motion ? 1 : min(1.06, skin-focus-scale)` or drop "or grows" from the hint (the wording is already in the overall review). |
| 11 | LOW | Tokens (rule 4) | `screensaver.slint:72-73, 123-136`; `moving/layer.slint:85-94` | The screensaver card and the cat scene hard-code proportions (0.14, 0.08, 0.38, 380/370, font-weight 800, 0.3/0.2, 0.5/0.14/0.44/0.6/0.72). Not motion, but they belong in the existing `ScreensaverTokens` and `MovingTokens`. | Move them to the tokens files. |

Counts: **HIGH 1, MEDIUM 5 (one of them an owner call), LOW 5.**

### Cleared (checked; correct or settled)

- **Curves and tokens:** one shared curve; no stray `cubic-bezier` (`check_tokens.py` enforces this). All
  `animate` blocks use token durations. No ease-in anywhere.
- **Reduced motion and Lite:**
  - `motion-focus` and `motion-screen` go to 0 ms.
  - Crossbar's `move` and `turn` are multiples of `motion-focus`, so they go to 0 too.
  - Blue Bar gates each of its times on `reduce-motion` (`blue-bar/tokens.slint:114-118`; `sub-wait` is
    unused under reduced motion, `screen.slint:509`).
  - The player's move is 0 in Lite and under reduced motion.
  - The waves, the rain, the visualizers and the cat stop in Lite and under reduced motion.
- **Interruptibility:** Slint `animate` retargets from the current value. Glide and Fade expose where
  they are heading to the focus walk (`focus.slint:195-238`). Crossbar's column turn re-creates the
  list, so each turn enters from its side instead of queueing (`crossbar/screen.slint:565-584`,
  `248-283`).
- **Tile growth by moving the corners** (`living-room/screen.slint:610-643`, Pop Sticker and Split
  Horizon the same way) animates x and y only, and the size follows. This is documented on purpose: the
  software renderer ignores transform-scale. Settled.
- **Shadows and glows are images faded with opacity.** No blur. The focus shadow is off in Lite.
- **"Nothing runs when nothing changes":**
  - The waves, the moving layer and the rain sleep after 5 minutes without a key.
  - The progress Timers run only while something plays.
  - The video controls' 1 s periodic timer redraws only while they show (`video-controls.lua:378-382`).
- **Crossbar's glow breathing** (`paint.rs:28, 300`) runs only while the waves are awake. It is part of
  the owner's "moving" waves option.
- **Video controls appear instantly on a key.** That is correct for a key-triggered response. A fade-out
  on auto-hide is not worth an ASS-overlay redraw loop.

### Missed opportunities

None worth adding. The rare moments (the screensaver starting, the first run) are fine as cuts on a TV.
The one seam worth noting is #7, and it is a documented choice.

---

# Plans (non-interactive default: top 5 by leverage)

Plan 002 changes the look and needs the owner's word first. The others change timing only.
Recommended order: 001, 004, 005, 003, then 002 after the owner answers.

| Plan | Title | Severity | Status | Depends on |
| --- | --- | --- | --- | --- |
| 001 | Fade the default focus wash; one Living Room fill | HIGH | TODO | none |
| 002 | The default wash respects `own-mark` | HIGH | TODO (owner call) | 001 |
| 003 | Crossbar: the name and glow move with the picture | MEDIUM | TODO | none (best after 001) |
| 004 | Player: wake fast, go calm slowly | MEDIUM | TODO | none |
| 005 | Crossbar waves and Rainy Window rain sleep under the screensaver | MEDIUM | TODO | none |

All plans apply to every executor:

- Edit only the files named.
- Obey CONTRIBUTING.md:
  - durations and easings only from tokens files;
  - only position and opacity move;
  - follow the Slint language guide for `.slint` edits;
  - `npm run check` before any commit;
  - after a UI change, the Slint picture and contract tests (`launcher/slint/tests/contract_*.rs`).
- Look at the screenshots.
- Rule 6: nothing is "working" until it has been seen on the test device. Mark it "needs device test" in
  `docs/STATUS.md`.
- If the code doesn't match the excerpts below (drift since `3317e2a` and the 18 Dec working tree),
  STOP and report.

## 001: Fade the default focus wash; one Living Room fill

- **Status**: TODO
- **Commit**: 3317e2a (plus the 18 Dec working tree)
- **Severity**: HIGH
- **Category**: Cohesion / purpose
- **Estimated scope**: 2 files, about 15 lines

### Problem

`launcher/slint/ui/core/focus.slint:167-171`, current:

```slint
    // The default style lays a soft gray over the focused item (no movement).
    if has-focus && Tokens.focus-brighten > 0: Rectangle {
        border-radius: root.radius;
        background: Tokens.color-text.with-alpha(Tokens.focus-brighten);
    }
```

The `if` makes the wash appear and vanish instantly on every focus move. Everything else about focus
fades over `Tokens.motion-focus` (150 ms), so the focus pops and then keeps easing.

`launcher/slint/ui/screens/living-room/screen.slint:489-497`, current:

```slint
            Rectangle {
                border-radius: face-radius;
                background: LivingRoomTokens.focus-lift;
                opacity: active ? 1 : 0;
                animate opacity {
                    duration: Tokens.motion-focus;
                    easing: MotionTokens.ease;
                }
            }
```

In the default `lift` style this second layer (`#ffffff1a`) stacks on the core's 19 % wash. The tile
ends up brighter than the owner's chosen fill (19 %, 17 Dec).

### Target

- The wash is always present when the style has one, and its opacity follows the focus over
  `Tokens.motion-focus` with `MotionTokens.ease` (0 ms under reduced motion, through the token).
- The Living Room's own lift layer shows only when the core draws no wash (the other styles).

### Repo conventions to follow

Opacity fades on plain rectangles, as in `living-room/screen.slint:489-497`: `opacity: cond ? 1 : 0;`
plus `animate opacity { duration: Tokens.motion-focus; easing: MotionTokens.ease; }`. `MotionTokens` is
already imported in `focus.slint:9`.

### Steps

1. In `launcher/slint/ui/core/focus.slint`, replace lines 167-171 with:

   ```slint
       // The default style lays a soft gray over the focused item; it fades
       // with the focus move, as the rest of the focus does.
       if Tokens.focus-brighten > 0: Rectangle {
           border-radius: root.radius;
           background: Tokens.color-text.with-alpha(Tokens.focus-brighten);
           opacity: root.has-focus ? 1 : 0;
           animate opacity {
               duration: Tokens.motion-focus;
               easing: MotionTokens.ease;
           }
       }
   ```

2. In `launcher/slint/ui/screens/living-room/screen.slint`, in the Rectangle at lines 489-497, change
   `opacity: active ? 1 : 0;` to `opacity: active && Tokens.focus-brighten == 0 ? 1 : 0;`. Leave the rest
   unchanged.

### Boundaries

- Do NOT gate the wash on `own-mark` here (that is plan 002 and needs the owner).
- Do NOT change `Tokens.focus-lift-brighten`, the ring, or any other shell.
- Do NOT add tokens.

### Verification

- **Mechanical:** `npm run check` passes, and the Slint contract tests pass (focus_lift especially: one
  focus and one ring after every key).
- **Cost on the software renderer:** every Focusable now has one more Rectangle at opacity 0. Compare
  the idle CPU and the focus-move frame time on the Living Room against the previous build, on the test
  device. If it regresses, report it. Do not improvise a different technique.
- **Feel check** (Living Room, default style, then Bold):
  - Hold Right across a row. The grey fill fades with the tile's growth and shadow, with no pop at the
    start of the move.
  - The focused fill is no brighter than the owner's 19 % (compare with `shots/slint/focus/*-b-lift-*`).
  - In Bold, the Living Room's own `#ffffff1a` lift still fades in.
  - With "No movement" on, everything changes in one frame.
- **Done when** the wash fades in all shells and the Living Room shows one fill in `lift`.

## 002: The default wash respects `own-mark` (owner decision first)

- **Status**: TODO, blocked on the owner
- **Commit**: 3317e2a
- **Severity**: HIGH
- **Category**: Cohesion
- **Estimated scope**: 1 file, 1 line

### Problem

`Focusable` computes `property <bool> ringed: !root.own-mark || !Tokens.focus-default;`
(`launcher/slint/ui/core/focus.slint:95`). The token comment (`launcher/slint/ui/tokens.slint:229-232`)
says a screen that marks the focus itself keeps its own mark in the default style. The wash (lines
167-171, or the plan-001 version) does not read `ringed`, so it draws on:

- Crossbar's focused entry: a grey box, visible in `shots/sizes/1920x1080-crossbar.png`, despite "no
  frame on Crossbar's main menu";
- every Blue Bar item;
- the player's full-screen calm item (`launcher/slint/ui/screens/player/screen.slint:324-333`, a
  19 % wash over the whole screen when focused);
- the glass-look items.

### Target

Ask the owner one yes/no question: "Should the soft grey fill disappear on screens that mark the focus
themselves (Crossbar's menu, Blue Bar, the calm player page)?"

- If yes, change the wash's condition to `if Tokens.focus-brighten > 0 && root.ringed:` (plan-001 form).
- If no, close the plan and record the answer in `docs/decisions.md`.

### Steps

1. After the owner says yes: in `launcher/slint/ui/core/focus.slint`, change the wash's `if` condition
   as above. Nothing else.

### Boundaries

- Don't touch the screens. Don't change the `own-mark` values.

### Verification

- Contract tests pass (`contract_focus_lift` relies on the `own` marker at `focus.slint:175`, which is
  unchanged).
- Retake the Crossbar, Blue Bar and player-calm pictures with `player-wake` focused in `lift`: no grey
  box or full-screen wash.
- **Done when** the owner's answer is recorded and the pictures match it.

## 003: Crossbar: the name and glow move with the picture

- **Status**: TODO
- **Commit**: 3317e2a
- **Severity**: MEDIUM
- **Category**: Cohesion / physicality
- **Estimated scope**: 1 file, about 15 lines

### Problem

In `launcher/slint/ui/screens/crossbar/screen.slint`, an entry's size depends on
`property <float> scale: root.on ? 1 : CrossbarTokens.small;` (line 158), with
`box-w = art-w * scale` and `gap = words-gap * scale` (159-161).

The art grows over `CrossbarTokens.move` (280 ms) because its `x` is animated (206-209):

```slint
                x: (parent.width - root.box-w) / 2;
                animate x {
                    duration: Tokens.lite ? Tokens.motion-none : CrossbarTokens.move;
                    easing: MotionTokens.ease;
                }
```

The words block jumps to its new place at once (line 229: `x: root.box-w + root.gap;`). So does the
glow (183-192: `visible: root.marked && CrossbarTokens.glows;`, size from `root.scale`). On every
Up/Down the name lands 280 ms before its picture has finished growing.

### Target

- The words block's `x` glides with the same duration and curve as the art. Lite and reduced motion
  still snap, through the same expression.
- The glow fades in over the same time instead of switching on. Opacity only; its size still follows
  `scale`.
- The font-size change stays a snap (sizes don't animate under rule 5). Feel-check it.

### Repo conventions to follow

The Art block above (206-209) is the exemplar: same duration expression, `MotionTokens.ease`.

### Steps

1. In the `words := VerticalLayout { ... }` at line 228, after `x: root.box-w + root.gap;`, add:

   ```slint
               animate x {
                   duration: Tokens.lite ? Tokens.motion-none : CrossbarTokens.move;
                   easing: MotionTokens.ease;
               }
   ```

2. In the glow `Image` (183-192):
   - change `visible: root.marked && CrossbarTokens.glows;` to `visible: CrossbarTokens.glows;`;
   - change `opacity: 1 - CrossbarTokens.breath * (1 - CrossbarState.breath);` to
     `opacity: root.marked ? 1 - CrossbarTokens.breath * (1 - CrossbarState.breath) : 0;`;
   - add:

   ```slint
            animate opacity {
                duration: Tokens.lite ? Tokens.motion-none : CrossbarTokens.move;
                easing: MotionTokens.ease;
            }
   ```

### Boundaries

- Do NOT change `CrossbarTokens.move` or `turn`, or any size token. Do NOT animate width, height or
  font-size.
- Do NOT touch `paint.rs`.

### Verification

- **Mechanical:** `npm run check`; the Slint contract tests (keys, sizes, text) on Crossbar, full and Lite.
- **Feel check** (Crossbar, Watch column with 3 or more items):
  - Press Down slowly, then hold it. The name slides into place with the growing picture, and the glow
    brightens with it.
  - While the waves are awake, the glow's breathing still shows. It now eases toward each new breath
    value, a slight lag that should be invisible. If the breath looks steppy, report it.
  - Lite: everything snaps. "No movement": everything snaps.
- **Done when** no part of the chosen item arrives before the others, except the text size.

## 004: Player: wake fast, go calm slowly

- **Status**: TODO
- **Commit**: 3317e2a
- **Severity**: MEDIUM
- **Category**: Interruptibility (asymmetric timing)
- **Estimated scope**: 2 files, about 6 lines

### Problem

`launcher/slint/ui/screens/player/tokens.slint:57`:
`out property <duration> calm-move: 2.5 * Tokens.motion-screen;` (500 ms).

`launcher/slint/ui/screens/player/screen.slint:87`:
`property <duration> move: Tokens.lite ? Tokens.motion-none : PlayerTokens.calm-move;`

This one duration drives both directions: "Playing from" (110-113), the song's `y` (145-148) and the
buttons' Fade (245). Going calm is system-initiated after 8 s, so 500 ms is right. Waking answers the
viewer's OK or arrow: the buttons take half a second to come back, and the focus lands on a half-faded
button. The mpv video controls, meant to feel the same, appear instantly
(`crates/launcherd/assets/video-controls.lua:291-307`).

### Target

- Going calm: 500 ms (unchanged).
- Waking: `Tokens.motion-screen` (200 ms; 0 under reduced motion).
- Lite: 0 both ways.

### Steps

1. In `player/tokens.slint`, after line 57, add:

   ```slint
       // Waking answers a key, so it is quick; going calm takes its time.
       out property <duration> wake-move: Tokens.motion-screen;
   ```

2. In `player/screen.slint:87`, change it to:

   ```slint
       property <duration> move: Tokens.lite ? Tokens.motion-none : root.calm ? PlayerTokens.calm-move : PlayerTokens.wake-move;
   ```

### Boundaries

- Do NOT change `calm-after`, the calm layout, or the snap of sizes (track, times, title).
- Do NOT touch `video-controls.lua`.

### Verification

- **Mechanical:** `npm run check`; `launcher/slint/tests/player.rs` passes.
- **Feel check:**
  - Wait 8 s: the page settles slowly (about half a second).
  - Press OK: the buttons are back almost at once (200 ms), and the focus ring is on a fully visible
    Play button.
  - If it behaves the other way round (slow wake, fast calm), Slint read the duration after `calm`
    flipped. Report it; do not swap the branches blindly.
  - Lite: both directions instant.
- **Done when** waking is at least 2.5× faster than going calm.

## 005: Crossbar waves and Rainy Window rain sleep under the screensaver

- **Status**: TODO
- **Commit**: 3317e2a
- **Severity**: MEDIUM
- **Category**: Performance (rule 5, "nothing runs when nothing changes")
- **Estimated scope**: 2 files, about 4 lines

### Problem

`launcher/slint/ui/core/moving/layer.slint:127` stops the moving background under the screensaver:

```slint
    property <bool> moves: MovingState.shown && root.awake && !ScreensaverState.active && !Tokens.lite && !Tokens.reduce-motion;
```

Two screens' own motion does not:

- `launcher/slint/ui/screens/crossbar/screen.slint:493`:

  ```slint
  property <bool> waving: CrossbarState.waves == "moving" && root.awake && !Tokens.lite && !Tokens.reduce-motion;
  ```

  This drives a 50 ms Timer (519-525) that makes Rust repaint the wave picture
  (`src/screens/crossbar/paint.rs:286-288`).
- `launcher/slint/ui/screens/rainy-window/screen.slint:277`:

  ```slint
  property <bool> raining: RainyWindowState.rain && root.awake && !Tokens.lite && !Tokens.reduce-motion;
  ```

With the screensaver at 2 minutes ("logo-2" in the shells' `shell.json`), both keep animating unseen
behind it until their own 5-minute sleep.

### Target

Both conditions also require `!ScreensaverState.active`, as `layer.slint:127` does.

### Steps

1. `crossbar/screen.slint`:
   - Add `import { ScreensaverState } from "../../core/screensaver/screensaver.slint";` next to the
     MovingLayer import (line 25).
   - Line 493: append `&& !ScreensaverState.active` to `waving`.
2. `rainy-window/screen.slint`:
   - Add the same import next to line 29.
   - Line 277: append `&& !ScreensaverState.active` to `raining`.

### Boundaries

- Do NOT change the idle timers, `paint.rs`, or the screensaver.
- When the screensaver ends, the waves resume from the same picture. No reset is needed.

### Verification

- **Mechanical:** `npm run check`; the Crossbar and Rainy Window contract tests.
- **Check on the test device:** set the screensaver to 2 minutes on Crossbar with moving waves. While the
  card glides, the launcher's CPU should drop to the screensaver's own (compare with before). The first
  key brings the waves back, moving.
- **Done when** no home-screen animation runs while `ScreensaverState.active` is true.
