# Backlog: everything asked for and not finished

One list, checked against the code on 13 December 2026 (not from memory). Sources: `docs/plan-amendments.md`,
`docs/STATUS.md`, `docs/decisions.md`, the owner's design folder (`tenfoot-design/`, outside the
repository) and the brother's reports. Update this file when an item is built, dropped or added; agents
read it before saying what is left.

## Next (agreed order)

1. **The owner's home-screen designs** (built 1:1, every difference reported), owner picks the order.
   Round 2 of the picks (13 December) keeps: Rainy Window (**built 14 December**, the rain as a
   Themes setting off by default; needs device test), Discover Rail (Stitch's latest, flat drawn art, no photos; **built 14 December**, needs device test), Geometric cards (**the same design as Split Horizon**, whose source is its
   picture 17; picture 14's refinements were built into Split Horizon on 15 December), and Split Horizon as the main family in two versions,
   Standard and Minimal (**built 14 December**, needs device test; Ambient Cinema and the warm sidebar fold into it). Needs work: Cinematic
   Dusk, Ambient Cinema. Nebula (aurora, faux glass from a pre-blurred wallpaper) is under review.
   Thrown out: Room Home, Room Cinema, Side A, the night-sky family, the warm cinema sidebar.
   Shelved, maybe later: What's On The Box (the owner couldn't settle on it; the last tries, a giant
   app tile in the app's own colour with the screen glowing in that colour, and five font pairings,
   are in `tenfoot-design/round-3-13dec/whats-on-the-box/`). The game
   library page becomes the Play page every theme opens, not a theme.
   **Owner, 16 December:** Cinematic Dusk (replaced the same day by the owner's Crossbar, **built 16 December**, needs device test) and Nebula (**built 16 December**, needs device test) are good to go (Dusk first); Ambient Cinema is out. Guide
   "looks weird": it goes back to the owner's own design (`owner-images/12.webp`) or channel numbers, the
   owner picks. Discover Rail has too much blank space in and above its cards. Split Horizon and Minimal look
   like the same thing: make them one with a switch for the pictures (proposed). New: the **Media Center**
   family (words on blue glass with reflections, a light one with a green focus) and a side menu with a big
   picture as the answer to What's On The Box; pictures in `tenfoot-design/owner-media-center-16dec/`. No
   Windows logo, no "Media Center" name in the product. Never decided: Night Signal, Cinema (black and
   white), Tonight, Tenfoot Central.
   **Same day, later:** yes to the colored-tile sidebar (the row one is on is a full highlight like Roku's, no
   yellow bar at its side) and the colored-tile rows (Settings is a plain word, no boxed button). Guide gets
   the controls inside the playing row, as in the owner's design. Mockups: `tenfoot-design/mock16/`.
2. **The Kodi-style home screens** (owner, 14 December: "for sure", "1:1 with Kodi"): two, after Kodi's
   classic skins. **Confluence: 1:1 (built 15 December as Blue Bar; needs device test; left: a
   real shut-down menu behind the power button; icons in the theme's colour on the other home screens)**
   (owner, 15 December): every position, size, font size, colour, fade and key taken from the skin's
   own XML; its bars, panels and buttons redrawn to match, because the licence for its pictures is
   unclear. Only the background and the logo are our own. A first trace from a screenshot is in
   `tenfoot-design/kodi-confluence/`; the XML wins over it. **Estuary:** the dark side menu with
   rows beside it; its art ships under CC BY-SA 4.0 with credit (**built 18 December as Estuary; needs device
   test**; left: a side-by-side check with real Estuary on the TV). Both show your apps, not a film library, and both keep their own Kodi highlight instead
   of Tenfoot's focus style. No Kodi name or logo; its sounds may ship with credit (GPL, the owner, 15 December).
3. **UI sounds for every theme** (owner, 14 December): off by default, a choice of sound packs and a
   volume in Settings; move, OK, Back, Home and error. Sounds are CC0 (Kenney) or made for Tenfoot.
   **Built 15 December for Blue Bar** (Kodi's sounds, one switch). Left: a volume. The other homes have placeholder sets (Kenney, CC0)
   since 16 December: the owner still has to choose.
   **Owner, 16 December: anyone may pick the sounds, on any theme.** A list in Settings, General: "Match the theme" (the
   default), each set by name, "Off"; moving onto a set plays it. Six more sets were drawn in code (Velvet, Marimba,
   Crystal, Thock, Bubble, Arcade; nobody else's samples); the owner listens and picks.

## Not built

*Built since this list was made (13 December): sites that refuse ad blockers (needs device test); the
driver help for any PC's maker; the starting-up wording; the README pictures; LibreWolf and Waterfox
recognised as browsers (needs device test); the Pop Sticker home screen (needs device test); the support link (a Ko-fi QR code and one line on Settings, above the licence buttons; the licence note, which sat under the last button where a remote could never scroll, moved up with it); the
Rainy Window home screen with its rain setting (14 December, needs device test); the Split Horizon
home screens, Standard and Minimal (14 December, needs device test); the Discover Rail home screen (14 December, needs device test); the Crossbar and Nebula home screens (16 December, needs device test); the Ko-fi Sponsor button and README section; big icons stay sharp (Spotify's gzipped manifest and YouTube Music's browser check fixed; a small icon such as Netflix's 64 px one is cached at its own size and drawn at a size it holds on its own background, 14 December, needs device test); a glyph on nothing (Spotify) on its plate on Settings, Tiles. Checked and not needed:
the Slint libraries in the release build (the focus core uses them); STATUS's stale Open list.*

**Apps running in the background**
- *Built 16 December: keep an app open when I go Home, with a limit of two and Close in the tile menu
  (`keepOpen`, needs device test).*
- Replace chrono (unmaintained, RUSTSEC-2026-0543; 18 places in `launcher/slint/src`) with jiff, then drop its ignore in `deny.toml`.
- Start hidden at sign-in (VacuumTube) and a quiet night-time restart so it can update.
- Close the least recently used background app when memory runs low (the limit counts apps only).
- Close an app from inside it (long press of Home, or Back+Start held).
- A "Close" choice for a running app in the Home overlay (the tile menu has it).
- One sound at a time: pause other players when an app starts (the radio already stops for it).
- Focus an app that is already running instead of refusing a second app.
- Play/pause/seek from the remote reaching the app in front (needs device test).

**Home and look**
- Splash screen at startup (brother), in the look's own style.
- Hide a tile or a row and bring it back (Projectivy).
- Show a new, empty row at once with an "Add an app" card, and open a row's menu from its name, on every home screen
  (**built 15 December on Blue Bar only**; the others still hide an empty row until it has an app).
- Right-click opens the tile menu (today right-click is Back: owner to say which wins).
- Fit/fill choice for your own background picture.
- Tile pictures (owner, 20 December): "Find a picture online" in the picture menu (Iconify for general
  icons, only sets that need no credit line; Simple Icons for app logos), off until the person presses it and
  hidden without internet; a set of local icons shipped with Tenfoot that works offline (the fallback); a
  clearer "Use my own picture" (PNG, JPG, ICO, BMP or SVG already work). See plan-amendments.
- Themed icons on every home screen, an on/off setting (owner, 20 December): every tile's icon in the look's
  colours, like phones' themed icons. Built on Blue Bar only (15 December, `crates/core/src/icons/tint.rs`).
- Live wallpapers: the fireplace (the rain is built on Rainy Window, 14 December; needs the Wyse measurement).
- Settings opened over the open visualizer (the admin combination) leaves it listening underneath until it closes (found by the moving-background stress test, 18 December).
- More screensavers (the first, the bouncing logo, is built 18 December; it stays off by default, the owner
  sees it as a video joke for now). Owner's ideas, 18 December: a calm video from Pexels with a clock over it;
  each visualizer (Dream, Canyon, Lights, Bars, Rings) as a screensaver, with the clock over it.
  Later the same day: a clock over a photo, video or GIF; a photo with a soft, low equalizer along the
  bottom (not full screen like Dream and Canyon). Proposed order: clock + photo, photo + soft equalizer,
  clock + visualizer first; video and GIF later (video needs mpv behind the UI, Slint has no GIF playback).
- Crossbar folders you can go into (owner, 18 December, from a PS3 music screenshot): OK on a folder slides
  the column icons out to the left, the folder's picture takes the icon's place with a small arrow, and its
  items list down the middle; the focused one is large with its art, artist, title and length, the others
  are dim text with small art. Back returns. Needs the music library (songs with their art) behind it.
- Era visualizers (owner, 18 December, from three videos of the PS3's music visualizers), each our own drawing:
  Earth (a planet turning slowly in the dark, going to a thin lit crescent, the sun flaring with the bass;
  NASA's Blue Marble pictures are public domain), Sky (soft clouds that drift and change colour: violet,
  pink, gold, sunset red), and Shards (equalizer columns built from loose triangles on a plain paper colour,
  with drifting dots). Then a neon one in the spirit of the first Xbox (glowing green lines and rings on
  black, no Microsoft shapes). All drawn small on the processor and scaled up, like Dream and Canyon.
- Port visualizers from spookyjbp/air-ps3-visualizer (owner likes it, 18 December; MIT, so they may come
  in with its notice kept in THIRD_PARTY_NOTICES): Spectrum (bars with a reflection, close to the PS3-style
  equalizer draft), Ribbons (crossbar waves), Halo, Scope, Nebula, and the full-screen Feedback, Tunnel,
  Kaleidoscope and Plasma, plus its six colour themes. Plain C drawing on the processor (src/ui/), so a
  Rust port fits our scene code; measure the full-screen ones on the Wyse. Leave out its font data file.
- A PS3-style equalizer view (owner, 18 December): glossy bars standing on a glass floor with their
  reflection under them, the album art on the left with its own reflection, title, artist and progress
  below. Rough draft sent 18 December. The owner then sent two designs of their own (18 December):
  "Glass floor" (one HTML file: steel-blue stage, cover on the left with its mirror, title over frosted bars
  with falling peak caps, a pool of light under the bars, glow colour taken from the cover, Solid or Segments
  bars) and "XMB Music Visualizer" (a zip: the same idea with XMB waves and Classic, LED and Crystal bars).
  The owner likes Glass floor's floor and the zip's reflection; build Glass floor faithfully with that
  reflection.
- Now playing: switch each source on or off in Settings; an "open app" button on the card; now playing
  as a widget in a slot.
- A "now playing" toast (owner: "not now").
- A "Strong focus outline" setting in Settings (exists only as `--focus-style bold`). The default is now
  the soft gray fill with a thin white edge (17 December); still to do: the small growth of the focused
  item (6 % cap) and its shadow, as in the owner's mockup.
- **A focus style picker in Settings** (owner, 17 December: "for later"): the four styles that exist (soft gray,
  strong outline, accent ring, thin ring); this is also the "Strong focus outline" setting. Later, colour and
  opacity of the highlight in the colour editor, limited so it stays at least 3:1 on every tile colour.
- Dates are English only (each look keeps its own format, as chosen).

**Browsers and websites**
- YouTube on older graphics chips: an Automatic H.264 choice and Settings > Video (after spike 0.4).
- **Video check for older PCs** (owner, 16 December): finds wrong colors, missing formats and the highest smooth quality in Setup or from
- Web page pictures inside Tenfoot (owner, 16 December, a loose idea): a hidden browser draws a page and Tenfoot shows that picture, as a tile or widget. See plan-amendments.
  Settings > Video, with a text to copy for bug reports. Goes with the video player; rules in `docs/plan-amendments.md`.
- Netflix-type services preferring Edge (waits on the Wyse check).
- Edge signing new profiles in and opening extension tabs (mostly avoided: Edge is last in Auto).
- A site's rows showing one poster in its tile (needs a test with the owner; blocker suspect open).

**Weather**
- "Find my town" (location or IP guess).
- The empty weather card as a button to Settings.

**Problem reports and help**
- Settings > Help "Make a problem report", the quiet line after a crash, "Tell me after a crash", the
  safe-theme button, the Start-menu entry, `launcherctl report`.
- "Call for help" (opens a GitHub issue; today it answers "not built yet"), and a Call for help tile.
- Remote help with RustDesk.

**Themes to share**
- Import a theme from a link or QR code; a hand editor for every skin value; a pack.css editor.
- Theme packs (zip) and import/export from a file or USB stick; installing an icon pack.
- Shell packs on by default with a Settings screen for them; docs for theme authors.
- An "Open the folder" button on the theme-code page: the daemon opens Tenfoot's theme-code folder (the audit fix of 20 December left it out; the page names the folder in words only).
- A theme maker with drag and drop: open, change and save whole themes by moving things around (the owner's idea, 16 December; "at some
  point"). Best as a program or page for a PC with a mouse, saving a theme pack Tenfoot can import; needs the two items above first.

**Store and installs**
- "Update all" and the winget COM interface.
- `.lnk` shortcuts whose children escape the job (resolve and start suspended).

**Voice**
- A "Say something" test line; the voice button outside Home; a "system" choice (Windows voice
  typing); picking the microphone on the voice remote's receiver; the speech model in Setup; a model
  choice and update path.

**Buttons**
- Per-device bindings for separate remotes; a remapped letter key still types into text fields;
  remapping in `--sample` mode.

**Files screen (the owner, 16 December: "now would be a good time"; mockups first)**
- A real file browser: this PC's folders, drives and USB sticks, opening videos, music and pictures. One screen that also picks a file or a
  folder (the music folder, themes to import, own pictures), grown from today's picker (`core/browser.rs`), which lists pictures and programs
  only. First version opens and picks; it never deletes, moves or renames. Later: network folders (NAS).

**Family lock (owner, 18 December: "sure"; after the review batches)**
- "Needs the code" on any tile, from its Menu: the settings code asks before that app opens.
- Hide a tile or a row (also the Projectivy item above); the code shows hidden ones again.
- An activity page in Settings, behind the code: what was opened today and this week, and for how long. Kept on
  this PC, sent nowhere (the use counts already exist).
- Help text says plainly it is a family lock, not security: a browser tile can go anywhere, and on a shared PC
  the desktop is reachable (TV box mode helps); real filtering belongs to the router or Microsoft Family Safety.
- Tested like the everyday-use batch: journeys in every home screen, worst-case data, the code never skipped.
- Later, maybe: a daily time limit per app.

**Sound output (owner, 18 December)**
- Choose where sound goes (TV over HDMI, speakers, headphones, Bluetooth) from Settings, in every home screen's
  own look, with the volume (the on-screen volume bar below). The daemon does the switching (rule 1).

**Seven features from the survey (owner, 18 December; skeletons first: `docs/handoff/seven-features.md`)**
- Device checks for the seven features are in `docs/STATUS.md`. The phone remote also needs the owner's OK before release.
- Later ideas from the same survey include opening one app at start, Tenfoot reading its menus aloud,
  Bluetooth pairing, other languages and "Who's watching?" profiles.
- Phone remote (owner, 19 December): the page is built (remote, live typing, what is playing; phone, tablet and
  computer). Still to do: a Setup step and add to the home screen. Plan: `docs/plan-amendments.md`.
- Phone remote, 0.3.0 (owner, 25 December: borrow what FSP TV Box does better): the swipe pad, hold for Back, the
  dial, the pointer, the volume, the Apps tab (open, reorder, hide, add a website), typing into websites and a small
  Android app (`phone/android`: aiming by tilt, the phone's volume keys) are built and need a device test. To decide:
  who signs the app and where people get it. The page's redesign, its themes and pairing a phone once (owner,
  27 December) are built and need a device test too. Later: VPN, TV power
  (HDMI-CEC). With the Linux version: Wi-Fi setup by code, a Pi image. Plan: `docs/plan-amendments.md`.

**Other ideas the owner or lead raised (never scheduled)**
- **Visualizers (owner, 16 December), in this order:** Canyon is built (hold OK to launch forward and the reaction strength are not). Then Dream (fractal flames that move with the music, the owner's idea from Electric Sheep; the drawing works, not in Tenfoot yet), one visualizer choice in Settings with moving previews, Planet, Ribbons, Warp, Liquid chrome, Deep sea, a hidden MLG mode. The remote sets the speed. Details in `docs/plan-amendments.md`.
- Music: the person's own songs (the list and the folder choice). The visualizer as a small home-screen widget. HDMI-CEC, photo slideshow when idle, on-screen volume bar, go home
  and close apps after a long idle time at night (CEC answers "not built yet").
- A Disconnect button on the Network screen (the daemon supports it).
- Aero Glass and Cinema shells.

**Housekeeping**
- Home keeps the focus on the same app when its row changes underneath (a change from the phone or another device): each home screen says which app its focused tile shows, then the race test `a_row_reordered_under_the_focus_keeps_its_app` is turned on (a first try by row number, 20 December, moved the focus into Recently used and missed screens that leave out empty rows).
- Retire the old React/Tauri build (`launcher/ui`, `launcher/src-tauri`); the Living Room's shell and
  skin files are still read from `launcher/ui`.
- A verification tool for the daemon's state.
- Remove the locked helper worktrees.

## Waiting on the owner

- Design audit: move the on-screen keyboard choice to General (Q3); Lavender's small row labels (Q5);
  Guide's empty cells (Q6); the now-playing song as a focus stop on Guide and Split (Q7).
- Audit fixes the design direction overruled: an On | Off pair for switches, the check on the open
  rail section, Setup's button order.
- Should an unreadable shell-trial record count as "trial pending"?
- A shared profile and an app with the same ID share one folder; renaming would sign people out.
- The disk budget: keep one installer, shrink launcherctl, or count program files only.
- Local Now: does it play without signing in, with a remote? (It is offered already.)
- Which owner design to build first (see Next, item 3).
- Linux questions (`docs/linux-plan.md` §9), and from 26 December: may Tenfoot's packages set automatic sign-in on a
  TV box, may installs run without a password (both need the owner's yes).
- Android TV: an optional accessibility service, so Home and the phone remote reach other apps
  (`docs/android-tv-plan.md`)?

## The owner's steps

- Test on the Wyse: `docs/testing/0.1.5-checklist.md` (38 steps), and the "needs device test" items in
  STATUS.md (Narrator/NVDA, overnight soak, Wi-Fi, installs, shell mode, voice remotes, small TVs).
- Phase 0 spikes on the Wyse and their decisions (Windows build, YouTube method).
- Browser benchmark and DRM test on the Wyse.
- Release 0.1.5: signing, `npm run dist -Release`, upload.
- A code-signing certificate for the installer.
- Delete the private release key file from this PC once it is stored safely elsewhere.
- GitHub organisation picture and description.

## Later (not scheduled)

- Linux, what is still missing in the first version (`docs/port-checklist.md`): sounds, the Fedora
  and Arch packages, signed repositories and updates, installing apps, running inside Wayland desktops.
- Linux: the desktop app, Tenfoot OS, its desktop and start menu, ARM and the Pi.
- Android TV / Google TV: step 2 and on of `docs/android-tv-plan.md`.
- Linux: move to a fixed `zbus` as soon as Slint and its screen reader library allow it (RUSTSEC-2026-0724, the
  dated exception in `deny.toml`). Until then a bad message from another program on the same computer can end
  the screen reader connection until Tenfoot restarts.
- Android TVs with 32-bit Android: needs Skia built from source (`launcher/android/README.md`).
- Games: RetroArch, Steam/GOG/Epic, Playnite/Heroic, a "Games" switch. **Owner, 16 December: wanted now, and
  in the video.** First step: the installed Steam games as tiles with Steam's own box art from the PC (no key,
  no account; parser from Sofa, MIT, notice kept), started through `steam://rungameid`. Then Epic and GOG's
  installed games, then RetroArch. Behind the Games switch. Where every store keeps its games: `docs/research/games-2026-12.md`.
  **Agreed later that day:** installed games only, no accounts and no downloads. Our own readers (no Heronite
  code, so the licence stays "or later"), order Steam, Epic and GOG, Xbox and Ubisoft, Battle.net and EA.
  Settings, Games: the on/off switch, each store's state in plain words ("Not installed", "28 games found",
  "Couldn't read games"; one store's trouble never stops the others) with a "Get it" button that downloads
  from the store's own source (Heroic on Linux), and a list to choose which games show. **Done for Steam:** the
  line in Settings, the states, "Get it" and the list. Left: the on/off switch. Epic has a new launcher in
  preview with its own list of games: read both (`docs/research/games-2026-12.md`).
- Emulators (owner asked, 16 December): RetroArch right after Steam, Epic and GOG: its playlists (`.lpl`) as a shelf on
  the Games wall, started with `retroarch -L <core> <content>`. Separate emulators after that. Tenfoot never
  ships or links games (ROMs) or console BIOS files.
- Games: hide demos and playtests at once in Choose games (16 December; a real library has dozens).
- A game takes its own picture from the tile menu, like any tile ("Use my own picture").
- The video shows someone searching for an app with the remote and adding it in Add an app (owner, 19 December), with an open-source app Tenfoot does not do itself: Moonlight (play PC games on the TV), else Jellyfin Media Player. Not VLC: Tenfoot has its own player. The same shot also adds a web app (an installed PWA or a website tile) (owner, 19 December: both).
- README and the video: a short accessibility part (contrast, text size, focus ring, Lite mode, every input) and
  voice. Say only what was tested: Narrator and NVDA not yet; voice is an optional build.
- Browsers in Settings, This computer: version and an Update button. Helium's own version can't be judged as
  too old today, and its updater (it has one) must not pop up over the TV: needs a check.
- The Debian appliance and everything under it.
- Ideas from the system-screen polish sketches (owner approved the sketches, 19 December; these
  were marked "Idea:", not built): the radio's Drift button and a "Broadcasting from" line; code boxes
  that fill with dots as digits are typed; "From winget" said in plain words; Add an app keeps Back on
  screen when its list scrolls; a shorter "Add Helium" label; Now playing opens on "Find a radio
  station" when nothing plays; the visualizer's arrows only while focused; Setup's "Ready"/"Missing"
  words, a "Chosen country" line and a dashed "Add your own" card; "Readable" offered only for colours
  that are not; a mark on the empty preview tile; the slashed 0 in "Step 10 of 11" (Lexend's digits).
