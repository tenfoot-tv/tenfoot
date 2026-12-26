# Motion-groups review: Tenfoot Slint build (18 December 2026, read-only)

- Branch `slint-rebuild`, HEAD `3317e2a` plus the 18 Dec working tree. Source reading only: nothing was
  built, run or edited. Paths are relative to `launcher/slint/` unless they start with `docs/` or `shots/`.
- Lens: how several moving parts move together. It covers how several moving parts relate to each other on
  one event (order, overlap, shared clock, what stays still). It does not cover one animation's curve.
- Bar: CONTRIBUTING.md rule 5. Tokens: `Tokens.motion-focus` 150 ms and `Tokens.motion-screen` 200 ms (both
  0 ms under reduced motion, `ui/tokens.slint:262-264`), `MotionTokens.ease` (`ui/tokens.slint:348`).
  Screen tokens: `PlayerTokens.calm-move` 500 ms (`player/tokens.slint:57`), `CrossbarTokens.move`
  280 ms and `turn` 240 ms (`crossbar/tokens.slint:70-71`), and Estuary's `scroll-time` 500 ms and
  `grow-time` 200 ms (`estuary/tokens.slint:106-112`).
- Owner rules: Blue Bar keeps Kodi's motion (`docs/decisions.md:118-121`, which also allows it for Estuary).
  Crossbar's motion is still the owner's call. Blue Bar, Estuary and Crossbar are faithful copies, so for
  them this report only lists differences.
- Evidence: `shots/slint/player/living-room.png` and `-calm.png`, `shots/slint/living-room-full-1x.png`,
  `shots/slint/living-room-state-row2-1x.png`, `shots/slint/estuary/estuary-DEMO-home-1x.png` and
  `-menu-1x.png`.
- **Not repeated** (already in today's reviews):
  - the instant focus wash and `own-mark`; Crossbar's item words and glow; the player's slow wake;
    the screensaver; the notice exit (motion audit #1-#11);
  - held-key pulsing; the edge bump; Living Room's face opacity; the shadow drop; the column at 200 vs
    150 ms; the picker exit; the Opening card (motion-feel review #1-#10);
  - the Lavender and Split two-label crossfades; Blue Bar's shelf wait and button retract; the
    visualizer line; the picker delay (motion-removals review);
  - the stepping dots; the core notice; the system-list Glide; the code shake; the setup step entrance
    (motion-additions review #1-#5).

## Verdict

Most groups already move as one. Rows, tiles, shadows and fills share the 150 ms clock. Crossbar's new list
comes in as one block with no stagger. Every Glide and Fade tells the focus walk where it will end. Nothing
staggers on a key.

I also checked how rows are swapped. A new `ModelRc` makes Slint build new items rather than reuse the old
ones (`i-slint-core 1.19.1`, `model/repeater.rs:967-969`). So when Nebula or Discover Rail swaps a row,
the new row appears in place. It does not slide in from the old row's scroll position.

The problems are parts that run on a different clock from the rest of their group. A few parts don't move
at all while the rest of their group does, and one part passes through another.

## Findings

Counts: **HIGH 1, MEDIUM 3 (one owner call), LOW 3 (one owner design, report only). 7 findings.**

| # | Severity | Location | Now | Proposed change (timings from tokens) | Why |
| --- | --- | --- | --- | --- | --- |
| 1 | HIGH | `ui/screens/player/screen.slint:196-235` (the progress line and the times), against `:109-113` ("Playing from"), `:143-148` (the song) and `:240-246` (the buttons) | Going calm is one 500 ms gesture: the song glides down, and "Playing from" and the buttons fade. But in the first frame, the progress line jumps from above the buttons to a full-width edge line at the bottom (its x, width, y and corners all switch at once). The two times disappear in that same frame (`opacity` at `:219` has no `animate`). On wake it runs in reverse: the line jumps back and the times are fully visible while the buttons are still fading in. The white progress fill is the brightest thing on a dark page, so it is also the most visible jump. | Give each part one of three roles. **Lead:** the song, as now. **Support:** the controls group: "Playing from", the buttons, the times and the full-width line fade *together* on `root.move`. Fix the line at its awake geometry, and move it and the times into one wrapper with `opacity: root.calm ? 0 : 1; animate opacity { duration: root.move; easing: MotionTokens.ease; }`. **Decoration:** a second line at the bottom edge (`y: root.height - PlayerTokens.track-calm`, full width, no radius, the same progress fill) with `opacity: root.calm ? 1 : 0;`. Animate its opacity with `delay: Tokens.lite ? Tokens.motion-none : root.calm ? PlayerTokens.calm-move - Tokens.motion-screen : Tokens.motion-none` (300 ms) and `duration: Tokens.lite ? Tokens.motion-none : root.calm ? Tokens.motion-screen : Tokens.motion-focus` (200 ms going calm, 150 ms on wake). Going calm, it lands as the song lands, at 500 ms. On wake it leaves first and faster. Under reduced motion `calm-move` is 0, so delay and duration both become 0. Combine with motion-audit plan 004 (wake at `motion-screen`). | Pieces of one object share one clock. Today the controls leave on three different clocks: 0 ms, 0 ms and 500 ms. An accent should land with the lead and not jump at the trigger. Opacity only, and one extra 0.3 rem rectangle. |
| 2 | MEDIUM | `ui/screens/living-room/screen.slint:922-925` (column Glide, `motion-screen`) and `:959-964` (header Fade, `motion-screen`); the same in `one-row/screen.slint:260-263, 297-302` | Down from the first row: the column rises about 320 px (at 1080p) in 200 ms while the header (clock, date, weather card, Settings) fades out over the same 200 ms on the same curve. The header is drawn after the column, so it sits on top. Halfway through, the first dock is under a half-faded weather card and date (compare `living-room-full-1x.png` with `living-room-state-row2-1x.png`: the Watch dock ends at y ≈ 200, inside the card's old box, y 136-476). Up runs the same crossing in reverse. | This is a **sequence with a small overlap**, not *together*. Leaving: header `duration: Tokens.motion-focus` (150 ms), no delay, so it is mostly gone before the dock reaches it. Returning: `delay: Tokens.motion-screen - Tokens.motion-focus` (50 ms) and `duration: Tokens.motion-focus`, so it finishes with the column at 200 ms after the dock has left its area. Write both as `browsing ? … : …` on the `Fade`, which already has `delay` and `duration` (`ui/core/focus.slint:224-233`). If motion-feel review #7 moves the column to `motion-focus`, scale both down: leave in `Tokens.motion-focus * 2 / 3` (100 ms), return with a `Tokens.motion-focus / 3` delay (50 ms). | When one element would pass through another, the one leaving goes first. The weather card over a moving dock is the only place on the home screens where two rich layers overlap in motion. Every Down from the first row shows it. |
| 3 | MEDIUM (owner call: report only) | `ui/screens/crossbar/screen.slint:567-584` (two `if` Lists, chosen by `turns` parity), `:290-296` (entry: `turn`, 240 ms), `:586-600` (icons: x and opacity on `move`, 280 ms; size switches at `:600`), `:614-620` (title) | A column turn has five parts on three clocks. The old list is cut in frame 0. The new list comes in from the side over 240 ms. The icon row slides over 280 ms. The icon sizes switch in frame 0. The column title changes its text in frame 0, at the axis, before its icon has arrived. So the title and the list arrive 280 ms and 40 ms ahead of the icon they belong to. The XMB this copies moves the title, the items and the icon as one. | For the owner: (a) **carry** the title: move `title` into `List`. List is rebuilt every turn, so the title enters with the items: the same 5u from the turn side, the same opacity fade, the same 240 ms. (b) **One clock:** `turn: CrossbarTokens.move` (280 ms), or `move: turn`, so the list and the icons land in the same frame. (c) Keep the old list's cut. A real crossfade needs Rust to keep a snapshot of the old entries for 150 ms, and it draws two lists on the software renderer. The cut plus a fade-in is the cheap form of the same exit-then-enter. Direction is already right: Right brings the list in from the right (`src/screens/crossbar/mod.rs:399`). | Parts of one gesture share a clock. A label that lands before the thing it names reads as a separate event. Position and opacity only. Nothing grows. |
| 4 | MEDIUM | `ui/screens/setup/screen.slint:107-137` (`inner`: the intro lines `:121-127`, then the step bodies `:129-137`; `y: -SetupState.scroll` at `:112`). Relates to motion-additions review #3 (scroll Glide) and #5 (StepIn per body). | Not built yet. If #3 and #5 are built as written, Next from a scrolled step makes two moves at once. `inner` glides down from `-scroll` to 0 (#3), and the new body slides in from the side (#5): a diagonal. The intro lines are siblings of the body, outside a per-body StepIn, so they switch at once while their body slides in underneath. That makes two entrances for one step. | **One entrance per container:** wrap the whole content of `inner` (intro and body) in one StepIn. Rebuild it on each step with the parity pattern Crossbar uses (`if mod(SetupState.step-number, 2) == 0: StepIn {…}` and `== 1`). Put the scroll Glide *inside* the StepIn. A new item starts at its target, so the scroll reset at a step change is a cut, and the scroll glides only within a step. Timings stay as #5: `Tokens.motion-screen` (200 ms), shift `Tokens.space-l`, from the right on Next and from the left on Back. The header (count, step strip, title, `:75-105`) does not move. It switches at once and tells the viewer where they are. | Order within one step means nothing, so intro and body move *together*. A scroll reset that glides during an entrance is motion that carries no meaning. |
| 5 | LOW | `ui/screens/living-room/screen.slint:840, 876-883`; `one-row/screen.slint:219-221` (the `cut` clip with docks at the bottom) | With docks at the bottom, a row too tall to fit makes `low-browsing` true and `cut` 0. Moving back to a row that fits sets `cut` to `header-line` in frame 0. The clip's top edge jumps, and the parts of docks above it vanish at once, while the docks are still gliding (`motion-screen`) and the header is still fading in. It only happens with large text or small screens. | Animate the clip edge with the docks: `animate y { duration: Tokens.motion-screen; easing: MotionTokens.ease; }` on both the outer Rectangle (`y: root.cut`) and the inner one (`y: -root.cut`). They cancel, so the docks don't move from it. Only the clip edge slides, on the docks' clock. `height: root.height - self.y` follows. | A mask that jumps while the content it masks glides makes a seam. The two moves belong to one gesture. Position only. |
| 6 | LOW | `ui/screens/living-room/screen.slint:786-799` (`ScrollFadeLeft`/`Right` behind `if`) | The continuation cues read the row's *destination*. So on Right at a scrolling edge, the left cue appears in frame 0 over tiles that haven't moved yet, and the right cue vanishes before the next tile slides in. The "not over the focused ring" condition also switches in frame 0, while the ring's tile is still sliding. | Treat the cues as decoration that fades *together* with the row: keep both present, `opacity: <condition> ? 1 : 0; animate opacity { duration: Tokens.motion-focus; easing: MotionTokens.ease; }` (150 ms, the row Glide's clock). | Decoration fades and lands with the lead. It doesn't arrive at the trigger. Low because the cue is small and at the edge. Cost: two small images per dock left at opacity 0. Check the frame time on the test device. |
| 7 | LOW (owner design: report only) | `ui/screens/estuary/tokens.slint:111` (`scroll-ease: cubic-bezier(0.33, 1, 0.68, 1)`, declared and never read); `ui/core/focus.slint:208-211` (Glide's fixed `MotionTokens.ease`); used by the shelves `estuary/screen.slint:330-334, 343-346` and the menu `:470-473` | The token comment says Estuary's lists scroll in 500 ms, "cubic, out". The shelves and the menu do use 500 ms, but on Tenfoot's curve, which starts faster than Kodi's. The card's 12 % growth uses Kodi's sine (`grow-ease`, `:233-236`). So within one Left/Right, the growth is Kodi's and the slide around it is Tenfoot's. Clocks: the card lands at 200 ms and its row at 500 ms, as in the original. That is right. | Give Glide `in property <easing> easing: MotionTokens.ease;` and use it in its `animate`. The other screens keep the default. Estuary's three Glides pass `easing: EstuaryTokens.scroll-ease;`. The marker and the walk are unchanged. | A faithful copy should pair the growth and the slide the way the original does. The token for it exists but nothing reads it. |

## Part 1: Timelines for the top three

**#1 Player going calm** (system-triggered, 8 s after the last key; Lite and reduced motion: all 0 ms)

| Element | Role | Starts | Duration | Motion | Relationship |
| --- | --- | --- | --- | --- | --- |
| Song (cover, title, artist) | Lead | 0 ms | 500 ms (`calm-move`) | y glide down; size switches in frame 0 (rule 5) | — |
| "Playing from" | Support | 0 ms | 500 ms | fade out | Together with the buttons |
| Buttons (Fade) | Support | 0 ms | 500 ms | fade out | Together |
| Times and the full-width line | Support | 0 ms | 500 ms | fade out (today: cut in frame 0) | Together with the buttons |
| Edge line at the bottom | Decoration | 300 ms (`calm-move − motion-screen`) | 200 ms (`motion-screen`) | fade in, no movement | Lands with the song |
| Background light | Static | — | — | — | — |

On wake (plan 004: `motion-screen`, 200 ms), the edge line leaves first in 150 ms (`motion-focus`) with no
delay, while the controls fade in and the song rises together.

**#2 Living Room, Down from the first row**

| Element | Role | Starts | Duration | Motion | Relationship |
| --- | --- | --- | --- | --- | --- |
| Column of docks | Lead | 0 ms | 200 ms (`motion-screen`) | y glide up | — |
| Newly focused tile | Lead (focus) | 0 ms | 150 ms (`motion-focus`) | corners grow, shadow fades | Together (apple #7 covers the 150/200 mismatch) |
| Header (clock, date, weather, Settings) | Support | 0 ms | 150 ms (`motion-focus`) | fade out | Sequence: gone before the dock reaches it |
| Header on return (Up) | Support | 50 ms (`motion-screen − motion-focus`) | 150 ms | fade in | Lands with the column at 200 ms |

**#3 Crossbar column turn (owner's call)**

| Element | Role | Starts | Duration | Motion | Relationship |
| --- | --- | --- | --- | --- | --- |
| New list and title (carried) | Lead | 0 ms | 280 ms (one clock) | in from the turn side by `turn-by`, fade in | — |
| Icon row | Support | 0 ms | 280 ms (`move`) | x glide, opacity | Together with the list |
| Old list | — | 0 ms | 0 ms | cut | Exit (cheap form) |
| Icon size | Static | — | — | switches in frame 0 | No size tweens (rule 5) |

## Part 2: What doesn't move, and why

- **Nebula and Discover Rail rows when the rail or menu moves.** The new row is a cut while the menu glides.
  Moving the rail is high-frequency and key-triggered, so a stagger or slide-in would hold content back. The
  new `ModelRc` makes new items, so no old scroll offset carries over. Correct as built.
- **The player's song size.** Rule 5 forbids size tweens. The block keeps its top and grows downward, the
  way it is travelling, so the size change reads as part of the move. Anchoring it at the bottom would grow
  it upward, against the move. Keep it as built.
- **The setup header** (count, step strip, title). It tells the viewer where they are, so it switches and
  never enters. Only the step's content enters (#4).
- **Estuary's menu highlight and the card's blue frame.** Both switch at once, as Kodi's focused layouts do.
  The frame is a child of the card, so the 200 ms growth carries it.
- **Blue Bar's word change.** The buttons retract and return (150 + 150 ms) and land with the 300 ms word
  glide. As a sequence it holds together. Whether it should exist at all is motion-removals review #3 (owner).

## Part 3: Feel check (needs the test device, rule 6)

- **#1:** record the player at 60 fps through the 8 s calm. Step to frame 1: today the white line is already
  at the bottom edge while the buttons are fully visible. After the fix, check frames 18-30 (300-500 ms):
  the edge line should come up as the cover settles, not after it.
- **#2:** step through frames 2-6 (30-100 ms) of a Down from the first row. Today the weather card and the
  date lie half-faded over the Watch dock. After the fix they should be nearly gone by frame 6.
- **#3:** step through a Crossbar turn. Check that the title arrives with its items and not before its
  icon. Check that the gap left by the old list's cut doesn't read as a blink at 280 ms on the test PC.
- **#4:** only once find #3 and #5 are built: Next from a step scrolled to its bottom. There should be one
  sideways entrance and no downward slide.
- Think of the 50th use of the day: #2 runs on every Down from the first row, #1 on every song. Neither
  change adds time. Both take seams away.
