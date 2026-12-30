# Tenfoot UI (Slint)

The launcher's screen as one Rust program, `tenfoot.exe` (package `tenfoot-ui`), built with
Slint 1.19 on the software renderer. It replaces the Tauri + React UI in `launcher/ui` if the Wyse
test passes (`docs/decisions.md`). It talks to `launcherd` over `\\.\pipe\tv-launcher-ui` with the
JSON lines of `launcher_core::protocol` and never touches another program's window (rule 1).

## Layout

```
launcher/slint/
  build.rs                    compiles ui/app.slint (with debug info: the focus walk needs it)
  ui/
    app.slint                 the window; one `if` line and one export line per screen   [lead-only]
    tokens.slint              every shared colour, size and duration (tokens.css + skin) [lead-only]
    core/                     focus, ring, widgets, overlays, data globals               [lead-only]
    fonts/                    Atkinson Hyperlegible and Lexend (OFL); Inter Tight for Lavender (OFL)
    screens/<id>/             one folder per screen: screen.slint, tokens.slint, pictures
  src/
    main.rs                   flags, startup checks (MISSING: ...), window, event loop
    app.rs                    the core: input, focus, screen stack, daemon messages      [lead-only]
    core/                     focus, geometry navigation, keys, the element walk         [lead-only]
    screens/mod.rs            the registry, `Ctx` and the `Screen` trait                  [lead-only]
    screens/<id_with_underscores>/mod.rs    one folder per screen (Rust side)
    link/                     the daemon pipe (Windows), the offline link for samples and tests
    platform/                 Windows-only code (the only `unsafe`, each block with SAFETY)
    skin.rs style.rs icons.rs data.rs       skins, theme packs, drawn icons, tiles and weather
  tests/
    contract.rs               the shell contract test (runs under `cargo test`)
    shots.rs                  screenshots (ignored by default)
    common/                   the headless harness both share
```

Files marked lead-only are shared by every screen: a Wave 2 agent reports the change it needs and
the lead makes it between waves.

## How a screen plugs in

A screen with id `my-screen` owns exactly two folders:

- `ui/screens/my-screen/`
  - `tokens.slint` exports `global MyScreenTokens`: the screen's own sizes and colours (the only
    file in the folder that may contain literal px, ms or colours; `scripts/check_tokens.py` fails
    otherwise). Derive from `Tokens` where you can (`Tokens.rem`, `Tokens.text-scale`).
  - `screen.slint` exports `MyScreenScreen` and `global MyScreenState` (the values Rust sets).
    Re-export `MyScreenTokens` from it.
- `src/screens/my_screen/mod.rs` with `pub fn make() -> Box<dyn Screen>` (and `pub const VIEWS`
  when the screen has more than one view).

The lead then adds one line to each of:

- `REGISTRY` in `src/screens/mod.rs` (`id`, `home`, `views`, `make`) and `pub mod my_screen;`;
- `ui/app.slint`: `import { MyScreenScreen, MyScreenState, MyScreenTokens } from "screens/my-screen/screen.slint";`,
  `export { MyScreenState, MyScreenTokens } from ...;` and
  `if Nav.screen == "my-screen": MyScreenScreen { width: parent.width; height: parent.height; }`.

The contract test and the screenshots then cover every view in `views` automatically.

### Rules for screen.slint

- Everything the viewer can choose is a `Focusable` (or `Button` / `ListButton`, which inherit it)
  from `ui/core/focus.slint`, with a `fid` unique on the screen and a `label` for screen readers
  (plus `description`, `checkable`, `checked` where they apply). The core finds them by walking the
  window; there is nothing to register.
- Never draw a focus ring, never set `Focus.focused`, never add a FocusScope or key handler: the
  core owns the keys, the focus and the ring. Use `has-focus` only to restyle the item itself.
- Put no `accessible-role` on containers around a Focusable (screen readers find the items as the
  first accessible elements under the window).
- Text that can grow goes in `Label` (core/widgets.slint) so the 1.5× clipped-text check sees it.
- Every non-home screen uses `ScreenFrame` as its root: the core scrolls it so the focused item is
  always on screen. Home screens keep their own focus in view. A screen that needs a pinned footer
  (the setup wizard) may use its own root with its own scrolling instead; it must then keep the
  focused item on screen itself (the contract test checks it).
- Home goes to the home screen's first item. Only the setup wizard answers `Screen::home` (its step
  list); the contract test allows that one exception.
- Only `x`, `y`, `opacity` and `transform-scale-x/-y` may be animated, with `Tokens.motion-focus`
  or `Tokens.motion-screen` (zero with reduced motion). The contract test fails on anything else.
- A container of Focusables that slides (a row that scrolls with the focus) is a `Glide`
  (`to-x`, `to-y`, `duration`), and one that fades is a `Fade` (`to-opacity`), both from
  `core/focus.slint`, never a Rectangle with `animate x/y/opacity`. The focus walk then measures the
  items where the motion ends, so fast and held presses go where slow presses go. A Focusable's own
  growth may still use `animate`.
- Colours, sizes and durations come from `Tokens` or your own `tokens.slint`.

### Rules for mod.rs

- Implement what you need of `Screen`: `enter(view)`, `leave`, `select(id)` (OK or a click),
  `focus_changed(id)`, `back(key)`, `action` (digits, media keys, rowPrev/rowNext when not used for
  movement), `message` (daemon messages), `skin_changed`, `data_changed`. Rarely `arrow(from,
  action)`: where an arrow goes (the setup wizard keeps Down inside its scrolling body); `None`
  lets the core's walk decide.
- Act only through `Ctx`: `send` (to the daemon), `setup` (a setup request; returns its id),
  `open`/`close`/`home`, `focus_item(id)`, `push_back(key)`/`pop_back(key)` for a sub-view that
  takes Back (the most deeply nested runs first; only the screen on top's handlers count),
  `notice(text)`, `open_tile`, and for the settings code `needs_code(what)` / `open_guarded`.
- Home always goes to the home screen's first item; a screen cannot stop it.

### Asking for text (the on-screen keyboard)

A screen never shows a keyboard itself. It asks the core:

```rust
ctx.request_text(TextRequest {
    key: "password".into(),            // given back, so one screen can ask for several fields
    mode: TextMode::Password,          // Text | Password (dots, with Show/Hide) | Address
    title: format!("Password for {ssid}"),
    initial: self.typed_before.clone(), // the field starts with this
});
```

and gets the answer in `Screen::text_entered(ctx, key, text, done)`: `done` is true after Done,
false after Back or Home, which keep what was typed so far (store it and pass it as `initial` next
time). After `text_entered` the focus returns to the item that was focused before, unless the screen
calls `focus_item`.

- `core::keyboard::choice()` is the one place that decides which keyboard opens, from config.json
  `onScreenKeyboard` (chosen in the setup wizard's Look step and in Settings, a few presses from the
  top; stored by the daemon through `uiSettings`):
  - `tenfoot` (default): Tenfoot's keyboard (`src/core/keyboard.rs`, drawn by `ui/core/keyboard.slint`).
  - `system`: the field types in place and the UI sends `systemKeyboard {show: true}`, so the daemon
    shows the Windows touch keyboard; `show: false` when typing ends.
  - `off`: the field types in place from a real keyboard; a bar at the top shows the text and how to
    turn a keyboard back on (Settings, On-screen keyboard).

  Typing in place: every change reaches the screen as `text_entered(.., done: false)`; Enter or OK
  gives `done: true`, Back stops and keeps the text, and moving the focus away stops too. With any
  choice, a key typed on a focused `TextField` starts typing in place at once (no OK first). A screen
  that focuses its field and asks for text in the same call gets both: the focus moves first.
- The keyboard: QWERTY with digits, Shift (one letter) and Caps (sticks), a symbols page with every
  ASCII punctuation mark, Space, Delete, Clear, Done, Show/Hide for passwords, and a hidden slot for a
  microphone key (`VOICE_KEY`). The arrows wrap. The focus comes back to the last key used. A
  real keyboard types into it too. Back closes it and keeps the text; Home closes it and goes home.
  The keys use the core's focus ring (`Focusable`); while it is open only its keys take the focus.
- `tests/keyboard.rs` drives it like the remote (every key reachable, every printable character,
  bursts of presses, Back and Home); the contract test visits it as the network screen's
  "password" view.

### Shared controls (`ui/core/controls.slint`)

The rows the settings-like screens (Settings, Themes, the setup wizard) share. Every one is a core
`Focusable`: no FocusScope, no key handler, no ring of its own; growable text is a `Label`; sizes
come from `Tokens` through `ControlTokens`.

The state contract (visual redesign §3.3): the accent colour is the core's focus ring and nothing
else. What is chosen uses `Tokens.color-selected` / `color-on-selected` with a drawn `CheckMark`
(`core/widgets.slint`); unfocused labels use `color-text-muted`; unfocused app art sits at
`Tokens.unfocused-opacity`; elevated surfaces end with a `TopEdge`. The system screens read the
Neutral palette (`Tokens.system`, set by the core for every non-home screen); the home shells their skin.

- `SectionHeader`: a group's title.
- `ToggleRow { text, hint, on }`: "On" or "Off" in words, checkable for screen readers.
- `ChoiceRow { text, hint, fid-prefix, choices: [ChoiceData], value, stack, columns }`: one of a few options
  (in a row, stacked, or in a grid of `columns`);
  ids `<fid-prefix>-<value>`. The arrows move between options and OK picks, so exploring never
  changes a setting. `KeyboardChoiceRow` is the on-screen keyboard choice.
- `StepperRow { text, value, less-fid, more-fid, less-text, more-text }`.
- `TextRow { fid, text, value, shown, placeholder }` and `TextBox`: a field that shows what the screen
  got from `request_text`; OK on it asks for the text.

### Add an app (`add-app`)

Opened by the home screens' "Add an app" tile (`TileAction::Screen("addApp")`) and after the setup
wizard. Views: the library (`""`), `installed`, `website`, `program`. The library comes from the daemon
(`catalog {categories / search / add}`, list in `resources/catalog.json`), the PC's own apps from
`installedApps` (read only), and typed websites, web apps, programs and shortcuts go out as
`addApp {app, rowId}`; the daemon picks a free ID. Text comes from the core (`request_text`). The
pure helpers (search, IDs, names from addresses and paths, splitting program options) are in
`launcher_core::catalog`. `tests/add_app.rs` drives the flow; `--ignored` writes pictures at 1× and 2×
text to `shots/slint/add-app/`.

### Buttons (`buttons`)

Settings, "Buttons" (and the setup wizard's input test, "Press your voice button"). Views: the list
(`""`), and for the tests and pictures `capture`, `confirm`, `voice`. What each remote, keyboard and
controller button does (`input.json`, kept by the daemon: `buttons {action}` answered by `buttons {file}`),
per device (`keyboard`, `xinput-<n>`, or every controller). Choosing an action starts a capture: the daemon's
input test mode sends each press with its raw code (`rawPress`), the core captures the input so OK and Back
are recorded, and Home ends it. A button that does something else asks first; one the rules refuse says
why and the capture keeps listening; nothing pressed for 10 s changes nothing. The voice step records any
code (browser-search, a media or F-key, a vendor HID usage) and picks hold-to-talk when the button sends a
release, else tap. The rules (always a way out) are `launcher_core::buttons`, shared with the daemon,
which applies the map to every key, remote button and controller; remapped keys reach the core as `input`
messages, so every screen and shell gets them. `voice` / `voiceEnd` reach the screen on top as
`Screen::action`; the daemon itself starts and stops listening on them (Voice, below). `tests/buttons.rs` drives it; `--ignored` writes pictures
at 1x and 2x text to `shots/slint/buttons/`.

### The settings code and what it protects

The 4-digit code is set in the setup wizard (step 1) and in Settings, "Settings code". What asks for it
is five switches in config.json `codeAsks` (`launcher_core::admin::CodeAsks`, stored by the daemon
through `uiSettings`): Settings (on), Adding apps (on), Wi-Fi changes (on: joining a new network and
forgetting one; opening the network screen never asks), Look (on: Themes and the wallpaper), On startup
(off: Tenfoot starts on the code screen `lock`; once the code is right nothing else asks until Tenfoot
restarts). No code set: nothing asks.

- **One gate.** A screen never decides: it asks `ctx.needs_code(Guarded::…)` (`Shared::gate()`, which is
  `launcher_core::admin::Gate`), checks digits with `ctx.code_is_right(typed)`, and says
  `ctx.code_entered()` once they are right. A right code counts until Tenfoot is back on its home screen
  (Settings, then Themes from it, asks once), and answers the startup code screen. `ctx.open_guarded(what,
  screen)` opens a screen through Settings' code view ("code-then-<screen>") when the gate asks.
- **The code's own settings always ask** (`Guarded::CodeSettings`): the "Settings code" section (so
  turning a switch off), changing the code and removing it (`setup {clearAdminCode}`), and the wizard's
  "What asks for the code" step and "Choose a different code" when the code was set in an earlier run.
- The setup wizard itself asks when any of the four switches would (it can do what each protects).
- Offline (`--sample`, tests) the code is 1234, as if set in setup.
- `ui/core/controls.slint` `CodeEntry` (boxes, warning, number pad) and `CodeAsksRows` (the five
  switches, the same words in Settings and the wizard).

### Text size

`config::TEXT_SCALES`: 0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2 (old configs keep 1.25 or 1.5). Settings,
General, "Text size" and the wizard's "Can you read this from your seat?" step move it one step with
Smaller and Bigger (`config::step_text_scale`); each step goes to the daemon at once, so the page is the
preview. Below 1 the type tokens never go under `Tokens.font-size-floor` (the 1× small size, rule 8):
titles shrink, the smallest text does not. The contract test runs every view and home shell at 0.75× and
2× too (reachable, one focus, Home, nothing clipped), and the stress test's fast navigation covers every
shell and screen at both.
### Voice (voice to text)

The daemon owns the microphone (rule 1) and the recognizer; the window only shows what happens and
uses the words. The voice button (on Home) or the keyboard's Speak key asks the daemon to listen
(`voice {action: start}`); while the microphone is open every screen shows the core overlay
`ui/core/voice/overlay.slint` ("Listening…", never focused, nothing moves). OK stops and recognizes,
Back cancels, Home cancels and goes home; arrows still move underneath. The daemon answers
`voice {state: heard{text}}` and the window decides what the words do (`App::use_words`):

- the on-screen keyboard is open, or a field takes text in place: the words are typed in;
- otherwise `launcher_core::voice::interpret`: "open <app>" (fuzzy against the tiles' names),
  "go home", "settings", "search <words>" (the app library's search, behind the settings code);
  anything else shows what was heard and "Try 'open' and an app name."

Settings, "Voice" (`ui/screens/settings/voice.slint`, `src/screens/settings/voice.rs`): on or off, the
speech model (an optional download of about 60 MB, from a pinned address with a pinned SHA-256,
`launcher_core::voice::MODEL`), the microphone (automatic or one by name) and a link to Buttons for
hold or tap. `tests/voice.rs` drives it with the offline link; `tests/voice_shots.rs --ignored` writes
pictures to `shots/slint/voice/`.

The recognizer is whisper.cpp (`launcherd` feature `voice`, off by default). Building it needs CMake
and libclang (`pip install cmake libclang` in a venv is enough), named by `CMAKE` and `LIBCLANG_PATH`
(`<venv>/Lib/site-packages/clang/native`). `.cargo/config.toml` builds it for AVX-only CPUs and
optimised. The recognition test reads samples made by `scripts/make_voice_samples.py`:

```
cargo test -p launcherd --features voice --release --test voice_samples -- --nocapture
```

### Home-screen widgets (`src/core/widgets.rs`)

Each home shell declares fixed slots (`pub static SLOTS: ShellSlots` in its `mod.rs`: id, name, size
`Large` or `Small`) and its defaults. Widgets are the ones with data today: clock, date, weather and
the network chip. Each is on or off and sits in one slot, drawn at the slot's size; `Layout::resolve`
merges config.json `homeWidgets` with the defaults (unknown ids are skipped, one widget a slot).
The defaults draw the home screens exactly as before. Settings, "Home screen widgets", lists them
for the current home shell: a toggle per widget and its place (a taken place says so). It is in
Settings rather than Themes because a change applies and is stored at once, like the other Settings
rows, while Themes edits a draft that is saved as a whole.

### The home shells

The built-in home shells are listed in `launcher-core` (`theme::shells`), each with its `shell.json` and `skin.json`
beside its screen in `ui/screens/<id>/`; new installs start on the Dock. `ui/screens/living-room/` is no home screen
any more, only the parts One row is made of. A config, saved skin or theme code that names a removed shell shows the
one that took its place (`REMOVED_SHELLS`).

Placeholders are shared (`ui/core/placeholder/placeholder.slint`, visual redesign §3.8): a monogram
is the app's colour, faint, over the strong surface with the letters in the text colour and a small
corner fold; the first row ends in one quiet "Add an app" tile (`living_room::shown_rows`); with no
apps at all each shell shows its composed empty state. `src/screens/living_room/contrast.rs` checks the
monogram letters and the focus ring on every tile colour in every built-in skin.

## Running

```
cargo run -p tenfoot-ui -- --sample                 # sample tiles, no daemon, full screen
TV_LAUNCHER_WINDOWED=1 cargo run -p tenfoot-ui -- --sample --shell lavender --text 1.5 --lite
cargo run -p tenfoot-ui -- --setup                  # open the setup wizard first
cargo run -p tenfoot-ui -- --safe-theme             # the plain built-in look
cargo build -p tenfoot-ui --release --no-default-features --features femtovg   # GPU renderer
```

Flags: `--sample`, `--setup`, `--safe-theme`, `--shell <id>`, `--skin <folder|skin.json|TVL1-code>`,
`--text <scale>`, `--lite`, `--reduce-motion`, `--size <w>x<h>`. Without `--sample` it connects to
`launcherd` and reconnects every second; the daemon on this laptop only runs with
`TV_LAUNCHER_LAPTOP_TEST=1`, `TV_LAUNCHER_WINDOWED=1` and a temporary `TV_LAUNCHER_CONFIG`.

## Testing

```
cargo test -p tenfoot-ui                                    # unit tests and the contract test
cargo test -p tenfoot-ui --test contract                    # the contract test alone
cargo test -p tenfoot-ui --test behaviour                   # launching, returning, adding an app (with the real daemon's handlers)
cargo test -p tenfoot-ui --test keyboard                    # the on-screen keyboard, driven like the remote
cargo test -p tenfoot-ui --test network                     # the network chip and screen on sample networks
cargo test -p tenfoot-ui --test ui_settings                 # the keyboard choice and the home-screen widgets
cargo test -p tenfoot-ui --test add_app                     # the app library and "Add an app"
cargo test -p tenfoot-ui --test buttons                     # the Buttons screen, captures and the voice button
cargo test -p tenfoot-ui --test settings_code               # what the settings code protects, the start-up code screen, text size
cargo test -p tenfoot-ui --test voice                       # voice to text: where words go, the overlay, Settings Voice
cargo test -p tenfoot-ui --test voice_shots -- --ignored    # pictures of the overlay and Settings Voice
cargo test -p tenfoot-ui --test shots -- --ignored          # screenshots into shots/slint/
TENFOOT_SHOTS_ONLY=settings cargo test -p tenfoot-ui --test shots -- --ignored
python scripts/check_tokens.py launcher/slint
```

The contract test and the screenshots run headless on Slint's testing backend with the software
renderer and the real fonts, with a mocked clock. Input is driven from inside the program (the
core's entry points and window events dispatched to the app's own window); nothing is sent to the
desktop. Screenshots are 1920×1080: every view × {full, Lite} × {1×, 1.5× text}. Compare them with
the React pictures in `shots-react-ref/`. Results on this laptop are a baseline only: nothing works
until it has run on the Wyse.
