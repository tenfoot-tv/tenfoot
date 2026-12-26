# Remove animations: Tenfoot Slint build (report only, nothing edited)

- Branch `slint-rebuild`, HEAD `3317e2a` plus the 18 Dec working tree. Read only: nothing was built, run or edited.
- Scope: `launcher/slint/ui` (every `animate`, `Glide`, `Fade` and `Timer`) and the Rust that drives motion
  (`src/app/moving.rs`, `src/screens/crossbar/paint.rs`).
- This adds to `docs/reviews/2026-12-18-review-motion.md` and does not repeat it. That audit already
  covers the instant focus wash, Crossbar's words and glow, Crossbar and Blue Bar times above 150 ms, the
  player's slow wake, waves and rain under the screensaver, the screensaver's jump with movement off, the
  notice exit, Blue Bar's linear word fade, growth with movement off, and hard-coded screensaver proportions.

## How the gate was read for a TV

The usual first rule ("keyboard-triggered, so delete") can't be applied literally. On a TV every input
is a key: remote, gamepad or keyboard. Applied literally it would remove all focus feedback. Plan §6.4 and
CONTRIBUTING.md rule 5 record a deliberate decision: focus moves take 150 ms, and only position and opacity move.
That decision stands (a hard rule of this review). So the keyboard and high-frequency branches were used against:

- motion that holds content back after a key;
- motion that runs twice per key;
- motion that draws two copies of something.

The plain 150 ms slide or fade of the focus itself was not put on trial.

## Part 1: Removals and reductions proposed (none applied)

Ordered by how often a viewer hits them.

| # | Location | Today | Proposed verdict | Deciding branch | Hazards |
| --- | --- | --- | --- | --- | --- |
| 1 | `ui/screens/lavender/screen.slint:105-110, 126-131` | On every focus move, two copies of the name crossfade over 150 ms: plain (left, regular weight) out, bold (centred, bold weight) in. Mid-fade, two names in two places and two weights overlap. Held arrow keys mostly show this ghost. The software renderer draws both texts. | **Reduce:** delete the two `animate opacity` blocks on the text layers, so the name swaps at once. Keep the fill fade (`:95-102`). | High-frequency (100+ per session), key-triggered. The fill already carries the state change. | None in the focus walk (no Focusable inside). Feel check: the bold label sits on a fill that is still fading in for up to 150 ms. Check contrast mid-fade on the device; if it dips, snap the fill too. |
| 2 | `ui/screens/split/screen.slint:89-104, 106-120` (the `Fade` component `:62-69`) | The same two-label crossfade (plain, then bold) on every Split cell. | **Reduce:** use plain conditional visibility, or a zero-duration Fade, for the two label layers. Keep the fill `Fade` at `:84-87` and `:214-217`. | Same as #1. | Same as #1. The `Fade` component itself stays: the fills use it. |
| 3 | `ui/screens/blue-bar/screen.slint:505-525, 681-684`; `blue-bar/tokens.slint:118-119` | On every word change, which is every Left/Right on the bar, the buttons under the bar slide up (150 ms). A 150 ms Timer then slides them back down (150 ms). That is about 300 ms of motion on top of the words' 300 ms Glide, and the buttons can't be read or used meanwhile. | **Delete (owner's call):** keep `out` true. Remove the `changed shelf-row` branch that sets it false, the `wait` Timer and `sub-wait`. | Keyboard-triggered, 100+ per session, and it hides the controls the key just made relevant. | Glide reports `to-y` to the walk, so a fast Down during the retract aims at the retracted place. Removing the retract also removes that edge case. It is the original's behaviour, so it is the owner's call. |
| 4 | `ui/screens/blue-bar/screen.slint:500-517, 856-863`; `blue-bar/tokens.slint:117` | The shelf (the app cards, the screen's main content) waits 750 ms and then fades in over 225 ms. `init` sets `open`, and the screen is re-created each time `Nav.screen` becomes `"blue-bar"` (`ui/app.slint:210`). So the cards are hidden for about 1 s on every return Home from Settings, Music and the like. | **Delete (owner's call):** remove `delay: shelf-wait` and the `open` toggle, so the shelf is there at once. A reduction would at least drop the 750 ms wait. | Seen on every Home return. Holds the primary content back. Over budget (975 ms). | **Focus on an invisible card:** the `Fade` reports `to-opacity` 1 to the walk (`src/core/walk.rs:139-153`), so the focus can sit on a card that is still invisible. Deleting the delay fixes this. Remove `open`, `init`, `shelf-wait` and the `delay` together. |
| 5 | `ui/screens/visualiser/screen.slint:276-282`; `ui/core/visualiser/tokens.slint:91` | The song line fades over 450 ms, both when it leaves after 6 s and when it comes back on a key or click (`:263-267`). The focus ring appears instantly (`own-mark: !root.line`, `:293`), so the ring arrives on a half-visible line. | **Reduce:** `fade` becomes `Tokens.motion-screen` (200 ms; 0 under reduced motion), with the same curve. | Over 300 ms on a surface that a key brings back. This is the visualizer counterpart of audit #4 (player wake), which did not cover it. | No timers wait on it. `walk.rs` reads opacity, not the marker: the line is a plain `animate`, not a `Fade`, and its button is outside it. |
| 6 | `ui/core/picker/picker.slint:179-183` | The glass-look file picker: the sheet slides in over 200 ms, then its contents fade in after a further 200 ms delay, over 150 ms. That is 350 ms before the list can be read, after a key opened it. | **Reduce:** drop `delay: Tokens.motion-screen`, so the contents fade with the slide. Keep the sheet slide (a sheet is a listed exception). | Key-triggered, and the delay is pure wait. It is occasional, so this is low. | The `Fade` marker tells the walk the items are visible from the start, so the focus can sit on the list during the delay. Dropping the delay removes the mismatch. |
| 7 | `src/app/moving.rs:50-52, 93-97` (the cat), `ui/core/moving/layer.slint:75-120` | The "vibing cat" moving background nods slowly (every 1.1 s) when no music plays, for up to 5 minutes after the last key. With no beat, the nod has no meaning. It is a loop on a persistent element. | **Reduce (owner's call):** with no beat for `QUIET` seconds, hold the head still. The layer Timer (`layer.slint:146-152`) could then stop until levels arrive. | Infinite loop with no purpose when nothing plays. | It is the owner's chosen background, so it is the owner's call. The Timer feeds `MovingState.nod`, so stopping it needs the nod reset to 0 (`moving.rs:203` already does this on sleep). |
| 8 | `ui/screens/blue-bar/screen.slint:636-653`; `blue-bar/tokens.slint:116` | The blue word fades in over the grey one (225 ms) on every bar move, while the word strip also glides for 300 ms. | **Owner's call, no change proposed.** If the owner wants Blue Bar quicker: snap the colour swap and let the Glide carry the move. | Keyboard-triggered and high-frequency, but it is the original's signature. | Audit #9 already lists its missing easing. |

**Count: 8 proposed (5 plain, 3 owner's call: #3, #4, #7). #8 is flagged only and not counted.**

## Part 2: Kept (considered and deliberately kept)

- Focus slides and fades at 150 ms: every `Glide` and row scroll, tile growth by moving the corners
  (`living-room/screen.slint:631-641`, `pop-sticker/screen.slint:664-674`, `split-horizon/screen.slint:332-342`)
  and the glow and shadow fades (`discover-rail/screen.slint:193-198`, `nebula/screen.slint:226-231`,
  `rainy-window/screen.slint:113-139`, `living-room/screen.slint:473-477`). **Kept:** spatial consistency and
  state, within the documented plan §6.4 decision, and all 0 ms under reduced motion.
- Living Room and One Row header `Fade` when browsing rows (`living-room/screen.slint:959-964`,
  `one-row/screen.slint:297-302`). **Kept:** it stops the clock and header from vanishing while the rows
  move up. Tens per session, 200 ms.
- The notices' fade (`living-room/screen.slint:1047-1051`, `one-row/screen.slint:382-386`). **Kept:** a
  toast that would otherwise pop in.
- The screensaver card's glide (`core/screensaver/screensaver.slint:92-98`). **Kept:** its purpose is
  burn-in protection. Audit #6 covers its movement-off behaviour.
- Owner's signature motion (**owner's call; kept**): Crossbar waves and glow breathing (`paint.rs`),
  Rainy Window rain and its lights' slow flicker (`rainy-window/screen.slint:350-357`,
  `tokens.slint:111`), Nebula and Pop Sticker growth, Crossbar's column turn. Each sleeps after 5 minutes
  and stops in Lite and with movement off.
- Not animations: the progress Timers (`discover-rail:139`, `guide:324`, `lavender:508`, `split:360`,
  `music:296`, `player:336`, `blue-bar:989`, `crossbar:535`) only advance a time while something plays.
  That is a real change in value. Cleared.

Kept but badly built (for the motion audit; new here):

- If #4 is kept, Blue Bar's shelf `Fade` should not report `to-opacity` 1 to the walk while it is still
  delayed. Otherwise the focus can sit on an invisible card. The same applies to the picker's delayed `Fade`
  (#6).
- Visualiser: if the 450 ms fade stays, the ring (instant) and the line (slow) are out of step
  (`visualiser/screen.slint:278, 293`).

## Part 3: Cleanup if applied, and verdict

Orphans each removal would leave:

- #3: `BlueBarTokens.sub-wait`, the `wait` Timer and the `out` property, if nothing else reads them
  (grep before deleting).
- #4: `BlueBarTokens.shelf-wait`, the `open` property and its `init`.
- #5: nothing; the `fade` token stays, with a smaller value.
- #1 and #2: nothing. `MotionTokens` is still imported for the fills.

No library or dependency would be removed. `scripts/check_tokens.py` and the contract tests would need to
pass after any of these.

**Verdict:** lightly over-animated. The motion system is disciplined, and most motion survives the gate.
The excess sits in three places:

- **Blue Bar:** content held back on open, and buttons that retract and return on every move. Both are
  faithful to the original, so both are the owner's call.
- **Two-label crossfades:** Lavender and Split draw two copies of the name on every focus move.
- **Fades that are too slow or wait after a key:** the visualizer line and the picker.

Needs a human on the test device with the remote:

- whether the instant label swap in Lavender and Split feels abrupt against the fading fill;
- whether Blue Bar still feels like the original without the shelf wait and the button retract.

Perceived speed can't be judged from code.
