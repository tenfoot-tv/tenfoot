# Find animation opportunities: Tenfoot Slint build (read-only)

- Branch `slint-rebuild`, HEAD `3317e2a` plus the 18 Dec working tree. Source reading only: nothing was
  built, run or edited.
- Scope: `launcher/slint/ui` (core overlays, controls, frames, code entry, setup, files, music/player,
  voice, add-app, icons) and the Rust that drives focus scrolling (`src/app/mod.rs`).
- This report adds to `docs/reviews/2026-12-18-review-motion.md` (audit),
  `docs/reviews/2026-12-18-review-motion-removals.md` (removals) and
  `docs/reviews/2026-12-18-review-overall.md`. It does not repeat them. Those reports already cover:
  the focus wash, Crossbar words and glow, the player wake, waves and rain under the screensaver, the
  screensaver with movement off, the Living Room/One Row notice exit (audit #8), the Blue Bar shelf and
  retract, the Lavender/Split crossfades, the visualizer line, the picker delay, the cat, and the video
  controls (audit "Cleared": instant show is right, no fade-out on auto-hide).
- Bar: CONTRIBUTING.md rule 5 (only position and opacity move; 150 ms focus moves; at most 6 % growth; no blur;
  nothing runs when nothing changes; motion can be switched off). Every duration and curve comes from
  `Tokens.motion-focus` (150 ms), `Tokens.motion-screen` (200 ms), `Tokens.motion-none` and
  `MotionTokens.ease` (`cubic-bezier(0.2, 0.8, 0.2, 1)`, `ui/tokens.slint:348`). Both durations go to 0 ms
  under `reduce-motion` (`ui/tokens.slint:262-264`). Web-only advice (CSS, `@starting-style`, hover media
  queries, the compositor) does not apply on Slint's software renderer.

## Recon

- **Stack.** Slint `animate` blocks, plus the core's `Glide` and `Fade` (`ui/core/focus.slint:201-238`).
  These two write their destination into a marker that the focus walk reads (`src/core/walk.rs:121-132`).
  Any new motion on a container of Focusables must use them, never a bare `animate x/y/opacity`.
- **Personality.** A calm, crisp TV interface. Every action is a key press (remote, gamepad, keyboard), so
  the "keyboard-initiated: never animate" branch can't be applied literally. As in the removals report,
  it was applied to anything that would hold content back after a key, or add motion beyond the 150 ms
  focus move.
- **Frequency map** (only the surfaces not already judged):
  - **Tens per session:** scrolling the system screens' lists (Settings, Icons, Add an app, Network,
    Files), opening folders in Files, Left and Right through pictures.
  - **Occasional:** notices on shells other than Living Room and One Row; the "waiting" status chips
    (looking for apps, the Store, the network, the music, updates, the voice model); settings toggles;
    "Added" in Add an app; the Favorites heart; the voice panel.
  - **Rare:** a wrong code on the lock and code screens; the setup wizard's steps (first run).

## Sweep: seam classes

| Seam | Result |
| --- | --- |
| Feedback gaps | A wrong code gives no motion cue (`core/code.slint:47-80`). Toggles and the heart were rejected (Part 2). |
| Teleporting state | The core notice pops (`core/overlays.slint:48-87`). The system lists' scroll jumps (`core/frames.slint:198, 308, 419`). Setup step bodies swap (`screens/setup/screen.slint:129-137`). Screen changes are instant (`app.slint:180-276`), rejected. |
| Missing spatial story | None new. The picker already slides as a sheet. The on-screen keyboard is full-screen (`core/keyboard.slint:139-140`), so a slide is rejected on cost. |
| Group entrances | None worth it. The shelf entrance in Blue Bar is already a removal candidate. |
| Gesture seams | None. There is no drag. Touch and mouse go through the same focus walk. |
| Waiting / state with no life | The status chip's "dots" are a static path (`core/basics.slint:158, 248-265`), shown in 15 places while work is under way. |
| Delight budget | The first-run wizard (Proposal 5). There is no success celebration in the product, and none is proposed. |

## Part 1: Opportunities (ordered by leverage)

| # | Location | Today | Purpose | Frequency | Suggested motion |
| --- | --- | --- | --- | --- | --- |
| 1 | `ui/core/basics.slint:248-265` (StatusLine's waiting chip), `:158` (the `dots` path). Used in `add-app/screen.slint:310, 333, 338, 367`, `music/screen.slint:342, 409, 422`, `network/screen.slint:303`, `settings/screen.slint:167, 625`, `settings/updates.slint:82`, `settings/voice.slint:44`, `games/screen.slint:157`, `core/browser.slint:142`, `core/rows.slint:160` | "Something is on its way" is three static dots. During a Store search, a network scan or a model download that takes seconds or minutes, the viewer can't tell "working" from "stuck". | State indication | Occasional | **Stepped, no tween.** Draw the dots as three circles (Rectangles with `border-radius: self.width / 2`) instead of one path. The lit dot has opacity 1, the other two `ControlTokens.dots-dim`. A `Timer { interval: ControlTokens.dots-step; running: root.waiting && root.text != "" && !Tokens.lite && !Tokens.reduce-motion && !ScreensaverState.active && !root.dots-asleep; }` advances `step = mod(step + 1, 3)`. New tokens in `ControlTokens`: `dots-step: 2 * Tokens.skin-motion-screen` (400 ms; derived from the skin token, not `motion-screen`, which is 0 under reduced motion and would give a 0 ms interval; the Timer is gated off there instead), `dots-dim: 0.4`, `dots-sleep: 30s`. A single-shot timer sets `dots-asleep` after `dots-sleep` with the same text, then all dots are at 1. That keeps "nothing runs when nothing changes" for `core/rows.slint:160` ("Waiting for the launcher service…", which can wait forever). No `animate opacity`, so it costs about 2.5 repaints a second of three small regions. **Reduced motion and Lite:** all three dots at 1, as today. **Optional, owner's call:** the same chip under "This can take a few seconds." in Opening (`core/overlays.slint:116-123`). The app launch is the longest wait a viewer sees. |
| 2 | `ui/core/overlays.slint:48-87` (`Notice`, drawn by `app.slint:306-309` for every shell except Living Room, One Row and Themes, and for every system screen) | `visible: Nav.notice != "" && …` cuts the notice in and out. Living Room and One Row fade the same notice over 200 ms (`living-room/screen.slint:1046-1051`). On the other nine shells and on every system screen, "YouTube did not open." pops in. | Preventing a jarring change; spatial consistency (it enters and leaves at the bottom edge) | Occasional | Keep the Rectangle always present and replace `visible` with `property <bool> open: Nav.notice != "" && (!Nav.notice-in-screen \|\| Nav.opening != "");` and `opacity: open ? 1 : 0;`. The y rises from `+ Tokens.space-s` to its place: `y: root.area-height - self.height - Tokens.space-xl + (open ? 0 : Tokens.space-s);`. Both use `animate opacity, y { duration: Tokens.motion-screen; easing: MotionTokens.ease; }`. The exit is the same edge and duration. Use audit #8's keep-the-last-text pattern so the box doesn't shrink while fading (one `last-notice` property, set when `Nav.notice` is non-empty). Not focusable, so no `Fade` marker is needed. It also keeps the live region mounted, the pattern the overall review approved for Living Room. **Reduced motion:** 0 ms through the token. |
| 3 | `ui/core/frames.slint:196-198` (ConsoleFrame `pane`), `:307-308` (TaskFrame `column`), `:418-419` (ScreenFrame `column`); `ui/screens/setup/screen.slint:110-113` (`inner`, `SetupState.scroll`); driven by `src/app/mod.rs:969-1003` (`keep_in_view`) | When the focus reaches `scroll-margin`, the whole list jumps by a row's height in one frame (`y: -Focus.scroll-y`). The home screens' rows glide at 150 ms with the same key, so the system screens feel stiffer, and the eye loses its row on a long Settings page. | Preventing a jarring change; spatial consistency | Tens per session, but only on the presses that scroll (not every press) | Wrap each scrolling layout in the core's `Glide { to-x: 0; to-y: -Focus.scroll-y; duration: Tokens.motion-focus; }` (150 ms, `MotionTokens.ease`, 0 under reduced motion). The layout's `y` moves to the Glide. This stays inside the 150 ms focus move, and Slint retargets on a held key. **Must use `Glide`, not `animate y`:** `keep_in_view` calls `self.look()` right after `set_scroll_y` (`mod.rs:999-1001`), so the walk has to read the destination from the Glide marker or the next arrow will use mid-slide positions. Before building, check that `walk.rs` applies a Glide nested inside an `Area` (`frames.slint:193, 300, 412`). **Device gate:** this repaints the whole pane for 150 ms per scroll step. Measure the frame time on the test device and drop the proposal if it goes past one frame at 30 fps. The ScrollFade cues (`frames.slint:260-271`) already read the destination, so they need no change. |
| 4 | `ui/core/code.slint:47-80` (`CodeSlots`) inside `CodeEntry` (`:90-160`); shown by `screens/lock/screen.slint:21`, `settings/screen.slint:317`, `network/screen.slint:175`, `setup/steps/code_asks.slint:16` | After a wrong code, the slots empty and a warning line appears. Nothing says "no" in the instant the fourth digit lands, and the viewer is looking at the slots, not at the line below. | Feedback (error) | Rare | **A short horizontal shake of the slots row only** (not focusable, so the walk is unaffected). The slots are a layout child, so wrap them in a Rectangle and offset the inner `CodeSlots` with `x: root.shake;`. On `changed message` to non-empty, a Timer (`interval: ControlTokens.shake-step`, `running` only while shaking and `!Tokens.reduce-motion`) walks `shake` through `+d, -d, +d / 2, 0`, with `d = ControlTokens.shake-distance`. Add `animate x { duration: ControlTokens.shake-step; easing: MotionTokens.ease; }`. New tokens: `shake-distance: Tokens.space-s`, `shake-step: Tokens.skin-motion-focus / 3` (50 ms; 4 steps = 200 ms total, inside the 100-160 ms per-move feedback band). Position only, no growth. **Reduced motion:** no shake. The warning line and the card's warning edge (`lock/screen.slint:20`) already carry the message. |
| 5 | `ui/screens/setup/screen.slint:129-137` (step bodies under `inner`) | Next and Back swap one step's body for the next in one frame. This is the one first-run moment in the product, and it carries no sense of forward or back. | Spatial consistency (direction); delight budget (first run) | Rare (about 9 steps, once per install) | **One entrance per step, no delay.** Add a small `StepIn` wrapper around each body. It has `property <bool> entered: false; init => { entered = true; }`, a core `Glide { to-x: entered ? 0 : SetupState.forward ? SetupTokens.enter-shift : -SetupTokens.enter-shift; to-y: 0; duration: Tokens.motion-screen; }` and a core `Fade { to-opacity: entered ? 1 : 0; duration: Tokens.motion-screen; }`: 200 ms, `MotionTokens.ease`, entrance only and no exit, so Back/Next never wait. New: `SetupTokens.enter-shift: Tokens.space-l`, plus a `forward` bool that Rust sets on Next and Back. Glide and Fade report their destination at once, so the focus is valid from the first frame. This avoids the trap in the removals report #4, where a delayed `Fade` hid cards that already had focus. **Reduced motion:** 0 ms through the token. **Device gate:** the body region only, about 10 times per install. |

Count: **5 proposals.** Proposals 1, 2 and 4 each change one shared component and cover many screens.

## Part 2: Rejected candidates

- `ui/app.slint:180-276`: **instant screen changes** (Home → Settings → Music …). The tokens say "200 ms
  screens" (`tokens.slint:255`), but a crossfade needs both screens alive (the `if` destroys the old one)
  and blends the full screen for 200 ms on the software renderer. It also delays the screen the key just
  asked for. **Rejected: key-initiated, tens per session, and a full-screen blend fails the cost gate.**
  Whether "200 ms screens" was ever meant as a screen transition is a question for the owner, not a
  proposal.
- `ui/core/rows.slint:166-190` (ToggleRow "On/Off" pill) and `ui/screens/add-app/screen.slint:97-117`
  (the "Added" pill): **Rejected: purpose.** The instant swap to the selected fill, the check mark and
  the word is itself the feedback. Rule 5 forbids a colour tween. The check mark also changes the pill's
  width, which can't animate, so a fade layer would still land on a jump.
- `ui/screens/files/screen.slint:121-152`: **opening a folder, and Left/Right through pictures.**
  **Rejected: frequency and function.** Folder drilling and picture stepping are rapid repeated key
  actions. A list push or a full-screen picture crossfade would delay what the viewer is trying to read,
  and the picture crossfade is a full-screen blend.
- `ui/screens/player/screen.slint:248-255` (the Favorites heart, `filled: PlayerState.saved`): **Rejected:
  speed and rule 5.** The fill switching on is the confirmation. A "pop" needs more than the 6 % growth
  cap and transform-scale, which the software renderer ignores. A 150 ms fill fade would only make the
  answer later.
- `ui/core/voice/overlay.slint:5, 68, 88-97`: **a pulse on the microphone while listening.**
  **Rejected: function and decision.** The file documents "Nothing moves: it appears and goes". With no
  audio level from the recognizer, a pulse would claim the microphone hears the viewer when it may not.
  A level-driven meter is a feature, not a motion fix (`docs/plan-amendments.md` if wanted).

Not re-judged here, already settled: the video controls' instant show and hide (audit, "Cleared"); the
Living Room notice exit (audit #8).

Count: **5 rejections.**

## Part 3: Verdict

Tenfoot needs very little more motion. The home screens already move enough, and the other two reports
are mostly about taking motion away. The real gaps are in the shared system parts that the shells don't
own:

- a "working" chip that doesn't look alive;
- a notice that fades on two shells and pops on the rest;
- system lists that jump where home rows glide;
- no immediate "no" on a wrong code.

The highest-leverage change is **Proposal 1, the stepping dots**. It is one component used in 15 places,
it answers the most common question a viewer asks of a slow device ("is it doing anything?"), and as
designed it costs about 2.5 tiny repaints a second. Proposal 3 has the widest reach but must pass a frame-time test on the
test device first. Nothing here is claimed to feel right until it has been seen on the test device with
the remote (rule 6). To turn a row into a self-contained plan: a follow-up plan for that proposal.
