# Amendments to the plan's later phases

These are recorded now and built only in the phase named. Since the owner's Phase 1 handoff
(6 December 2026, `docs/handoff/phase1-handoff.md`) Phase 1 runs alongside the Phase 0 trials; the
first section below lists what that handoff changed, and wins over the older sections where they differ.

## Phase 1 handoff (owner, 6 December 2026)

### Scope and answers
- **Phase 1 starts now, alongside Phase 0.** Anything a trial may overturn (browser choice, the YouTube
  H.264 method, the window/focus strategy, the Windows edition) sits behind an interface with one
  implementation per option where cheap (`docs/contracts.md` §5, §8), settled when the results arrive.
  Nothing is called working until it has run on the Wyse; such items are marked "needs device test" in
  `STATUS.md`.
- **Big & Clear** is the second Phase 1 shell (confirmed).
- **Spike 0.12 (now playing)** is approved, low priority: list the media sessions Windows reports
  (Brave, Edge, Stremio Web, Spotify, mpv) on Tiny10.
- The repository is pushed to GitHub after every wave.
- **Moved into Phase 1** from the later phases by the handoff: the colour editor, theme codes (`TVL1-`),
  theme packs and safe theme mode (theme agent), shell mode (feature D), the admin code (shell mode's
  admin menu and the setup wizard need it).

### New features (each in the plan, the settings screen and `launcherctl`)
- **A. Custom tile icons.** Order: the owner's choice > web app manifest (largest square, `maskable`/`any`)
  > `apple-touch-icon` > favicon > bundled set > monogram; programs use the .exe instead of the web
  sources. "Change icon": bundled set, a picture from a folder or USB stick (PNG/JPG/SVG/ICO, crop-and-fit
  preview on the TV), extract from a program's .exe, reset to automatic. Icons cached in the config folder;
  a theme pack's icon pack overrides the automatic icons (never the owner's choice). Tile background: the
  icon's dominant colour with a contrast check, or the owner's colour.
- **B. Autolaunch.** Task Scheduler "at log on" task for the TV account (restart on failure, no window
  flash), HKCU Run key as fallback; `launcherd` starts first and starts the UI; no Explorer needed.
  Settings: a toggle and an automatic sign-in helper that explains and opens the right Windows screen (no
  stored passwords).
- **C. Automatic fullscreen.** Per app `auto` (browsers `--app --start-fullscreen`; programs: the daemon
  finds the main window in the process tree for up to 15 s, brings it to the front, borderless fullscreen
  on the TV's monitor) / `sendF11` / `maximiseOnly` / `off`. Taskbar hidden while an app is open. Restores
  fullscreen and focus, rate-limited, never fighting the user. Home always wins.
- **D. Shell mode.** Per-user Winlogon `Shell` value (Shell Launcher where the edition has it); 30-second
  "keep these changes?" revert; crash restart by `launcherd`; Ctrl+Alt+Del → Task Manager; a hidden admin
  combination opening an admin menu behind the 4-digit code; one-click "turn off shell mode" and
  `launcherctl shell off`. Off by default; enabled only after a self-check (autolaunch works, WebView2
  present, an admin account exists).

### First-time setup wizard (owner, 6 December 2026)
Runs on first launch, re-runnable from settings; remote-friendly and usable with a mouse; every step
skippable and resumable (progress saved after each step):
1. Welcome; set the 4-digit admin code.
2. System check: WebView2, Edge/Brave/Chrome, Stremio Service, mpv, graphics driver. For anything missing:
   what it is, and one-click install (official installer or winget, downloaded from the official source,
   signature verified) or "skip". Installing is done by the daemon (rule 1), never by the UI.
3. Input test: detect the connected devices and test each ("press OK on your remote", "press A on your
   controller", "move the mouse"): arrows, OK, Back, Home, with remapping when a button does not register.
4. Weather location from a list, no typing.
5. Apps from a starter list (Stremio, The Roku Channel, YouTube, "Add your own"), icons fetched
   automatically.
6. Sign in once per service: open each app's window for the login, then confirm the login sticks
   (reopen and check, as spike 0.2 does).
7. Look: shell and theme picker with live previews (only the highlighted shell live, the others as
   pictures), plus text size.
8. Start-up: autolaunch toggle, the automatic sign-in helper, an optional TV account. **Shell mode is not
   offered here**; settings offers it after a week of normal use.
9. Final check: the acceptance self-test (launch and return for each app), then a plain summary of what is
   ready and what was skipped.

### Installer (owner, 6 December 2026)
One signed NSIS installer for the launcher and the daemon that starts the wizard when it finishes, and a
matching uninstaller that turns shell mode and autolaunch off before removing anything. Signing needs a
code-signing certificate from the owner; until then the build produces an unsigned installer and says so.

### Input rule for every screen and shell (owner, 6 December 2026)
Home, settings, the setup wizard, the file browser and the theme editor, in every shell:
- **Remote / keyboard:** arrows move, Enter/OK opens, Esc/Back goes back, Home goes home.
- **Gamepad:** D-pad and left stick move (with a repeat delay), A = OK, B = Back, Guide or the Back+Start
  chord = Home, bumpers jump rows (`rowPrev`/`rowNext`). Read by the daemon (XInput) and sent as `input`.
- **Mouse / air mouse:** hover moves focus, click opens, the wheel moves between rows, right-click = Back,
  and an on-screen Home button appears while a mouse is in use.
- **Touch:** tap opens, swipe scrolls.
- One item is always focused; switching devices mid-use needs no mode toggle. Built into the UI core
  (`launcher/ui/src/core/focus.tsx`), so shells cannot break it; checked by the shell contract test.
- The Wave 3 accessibility audit includes these input checks on every screen.

### Acceptance tests added (to plan §8.6)
| ID | What the user does | Passes when |
|---|---|---|
| T17 | Uses only the remote on every screen (home, settings, setup, file browser, theme editor) | Every item is reachable, one item is always focused, Back and Home always work |
| T18 | Uses only the gamepad on every screen, holding the stick and tapping the bumpers | Movement repeats at a steady pace, bumpers jump rows, A/B/Guide or Back+Start work |
| T19 | Uses only a mouse or air mouse | Hover focuses, click opens, wheel moves rows, right-click goes back, the on-screen Home button works |
| T20 | Switches remote → mouse → gamepad → remote mid-screen | Nothing needs switching; focus stays where it was |
| T21 | Installs with the installer on a fresh account, runs the wizard, skips two steps, restarts halfway | The wizard resumes; the summary lists the skipped steps; the launcher works |
| T22 | Uninstalls with shell mode and autolaunch on | Explorer comes back at the next sign-in and nothing starts the launcher |
| T23 | Launches a program that opens a splash window first, then its main window | The main window ends up fullscreen and in front within 15 s; Home still closes it |

### VacuumTube for YouTube (owner, 6 December 2026)
The owner asked for a seamless VacuumTube integration. VacuumTube
([github.com/shy1132/VacuumTube](https://github.com/shy1132/VacuumTube), MIT) is an Electron app that
shows YouTube's TV interface (made for a remote) with ad blocking.
- **Setup wizard:** offered among the starter apps as YouTube for the remote, instead of (not beside)
  browser YouTube. One-click install from the official GitHub releases only; the download is checked
  against the digest GitHub publishes. If the release has no code signature the script says so, and
  the owner decides whether to accept that.
- **Tile:** a `program` tile started with VacuumTube's own `--fullscreen` option (owner's decision), and
  `fullscreen: "auto"`. The daemon makes it fullscreen and brings it to the
  front, and Home closes the whole Electron process tree (test T23 covers a late main window).
- **Icon:** taken from the .exe like any program.
- **Spike 0.4:** added as a candidate (`vacuumtube`), because smooth playback on the Wyse decides
  whether it, the browser TV interface or Firefox becomes the YouTube default.
- Needs device test: install path, silent install flags, fullscreen behaviour, playback on the Wyse.

### Wave 2 assignments (lead, Wave 1)
The handoff's six agents, plus three with their own folders so no file is shared:
- **App shell and IPC** (added): the Tauri app `launcher/src-tauri/`, the pipe servers
  (`crates/launcherd/src/ipc/pipe.rs`), `launcher/ui/src/settings/Settings.tsx` and `settings/general/`
  (autolaunch, shell mode and per-app fullscreen screens), weather (`crates/core/src/weather.rs`) and
  `launcherctl status/inject/launch/weather/doctor`.
- **Setup wizard and installer** (owner's request): `launcher/ui/src/setup/`, `scripts/setup/`,
  `installer/`.
- **Spike 0.12** (owner's answer): `spikes/0.12-now-playing/`.
- The input layer (`crates/launcherd/src/input/`, including the gamepad and the admin combination) goes
  to the autolaunch-and-shell-mode agent.


## Lightness budget (owner's goal, 6 December 2026)

The owner wants Tenfoot as light as the small community Android TV launchers, which use far less than the
stock Android TV launcher. Targets, measured on the Wyse by spike 0.1 and then on every build:
- **Idle:** no CPU use on the home screen when nothing changes (no timers but the clock once a minute),
  no network except weather every 30 minutes.
- **Memory:** daemon under 20 MB; UI process plus its WebView2 helpers as low as WebView2 allows, aim
  under 200 MB, and it is hidden and its timers stopped while an app is in front.
- **Start:** home screen ready in under 3 s after the UI starts; focus moves within one frame.
- **Disk:** the installed launcher (UI, daemon, fonts, icons, wallpapers) under 30 MB, without the apps.
- **Honest floor:** a web view (WebView2 on Windows, WebKitGTK on Linux) costs more than a native
  launcher. If spike 0.1 shows the floor is too high on the Wyse, Lite mode trims further (no wallpaper
  photo, no shadows); a native UI is a later decision, not a Phase 1 change.

## UI technology and the lightness goal (owner's question, 6 December 2026)

The daemon and launcherctl are plain Rust. The screens are Tauri 2 (Rust) showing a React page in the
system web view, as the build plan chose (§2, §5.1): no browser engine is shipped, theme packs and
shells are CSS, and the design tools work on web front ends. The cost is the web view's memory floor.
**Decision (owner, 6 December 2026):** the Windows build keeps Tauri + React; no restructuring. Spike 0.1
measures the home screen on the Wyse against the lightness budget. If it is over, the quick fixes come
first: Lite mode, WebView2's low memory target while the launcher is hidden
(`MemoryUsageTargetLevel = Low`), and no wallpaper photo. A native UI for Windows is considered only if it
is still clearly over budget and that is noticeable in use. **One interface for both builds (owner,
6 December 2026):** Windows and the Debian appliance share the same screens, themes and tests (Tauri
uses WebKitGTK on Linux); only the platform modules differ, so a fix to a screen fixes both and nothing is
forked. At the start of the Debian project WebKitGTK is measured on the Wyse; if it is too heavy, both
builds move to a native Rust UI (most likely Slint) together, once, never two separate sets of screens.

## Later: a Debian appliance (owner's idea, 6 December 2026; not scheduled)

Tenfoot as the whole interface of a minimal Debian system for old hardware, like LibreELEC but plain
Debian: every package and security update from Debian main (stable, with `unattended-upgrades`), Tenfoot
as a `.deb` from its own apt repository.
- **Fits the design:** only the `platform` modules change; the UI and the core stay. Start-up is an
  automatic sign-in into a single-app Wayland compositor (for example `cage`) under systemd; the compositor
  keeps apps fullscreen; input through evdev/libinput; HDMI-CEC through libcec; media sessions and
  "one sound at a time" through MPRIS and PipeWire; Waydroid for Android apps.
- **Drivers (the lesson from LibreELEC):** LibreELEC ships one fixed kernel and driver set with no package
  manager, so hardware it did not include stays broken. Debian has the stable kernel plus backports and
  `non-free-firmware`, so most Wi-Fi, Bluetooth and GPU firmware installs as packages. Some USB Wi-Fi chips
  still need drivers outside the kernel (DKMS). The appliance's first-run check lists every device
  (`lspci`, `lsusb`), missing firmware (kernel log) and video acceleration (`vainfo`), with a plain fix
  or "not supported"; a tested-hardware list is kept in the repository.
- **Known limits:** Debian's Chromium has no Widevine, so paid DRM services need Google Chrome or a Widevine
  add-on, often at reduced quality (LibreELEC has the same limit). Tauri uses WebKitGTK on Linux, usually
  slower than WebView2 on old GPUs, so spike 0.1 is repeated there first.
- **Image:** built with `live-build` or `mkosi`; installs to a small drive.
- **"Set it and forget it" (owner, 6 December 2026):** an automatic fixer, not boot flags typed by hand.
  - **First-boot video self-test:** short clips (H.264, VP9, HEVC) decoded by the GPU (VA-API) and by the
    processor; frames compared. Formats the GPU decodes wrongly (green lines, scrambled blocks) go to
    the processor, and the browser and mpv settings follow. If the processor is too slow, a lower
    resolution is chosen, with a plain message.
  - **Driver options, like Linux Mint's Driver Manager:** for each device, the choices that exist (for
    example `amdgpu` or `radeon` for older AMD chips, firmware packages, a backports kernel and Mesa) are
    shown with the one that passed the self-test marked. A quirks list keyed by PCI/USB ID lives in the
    repository.
  - **Safe tries:** a new driver or boot option is tried once from a second boot entry and kept only if
    the display and the self-test pass; otherwise the next boot goes back by itself.
  - **Snapshots instead of an atomic system:** a btrfs root (zstd compression, which also saves space on
    a small drive) with automatic snapshots before every update and every driver change (Timeshift or
    snapper), and older snapshots bootable from the boot menu (grub-btrfs). Updates still come from
    Debian main.
  - **Reference points:** the owner's brother found Linux Mint and Bliss OS the best of those tried on this
    device (apart from the scrambled live streams). Mint's Driver Manager and Timeshift are the model;
    LMDE (Linux Mint Debian Edition) shows the same tools on a Debian base.
- **Choice of base (owner's next project; discussed 6 December 2026):**
  | | Debian 13 + backports | Fedora | Arch / CachyOS |
  |---|---|---|---|
  | Kernel and Mesa | older; newer via backports | new, about two releases a year | newest (rolling) |
  | Set and forget | best: 5-year support, `unattended-upgrades` | major upgrade every 6–12 months | weakest: rolling updates sometimes need a person |
  | Video decoding | H.264/HEVC hardware decoding in Mesa | removed for patents; needs RPM Fusion `mesa-freeworld` | full |
  | Snapshots | btrfs + Timeshift/snapper + grub-btrfs, set up by us | btrfs default; Atomic has rollback | CachyOS ships btrfs + snapper |
  | Old CPUs | fine | fine | CachyOS's optimised repos need x86-64-v3 (AVX2); the Wyse's Jaguar falls back to plain Arch |
  - **Decision for now:** Debian 13 with backports as the base (Mint's driver freshness without Ubuntu,
    full codecs, longest support), with snapshots. Arch/CachyOS as a possible second image for people who
    want the newest drivers. Fedora only with RPM Fusion.
  - Regular Linux Mint (XFCE) worked best on the Wyse for the owner's brother. It is Ubuntu LTS based, with
    Ubuntu's HWE kernels and Mesa, which explains much of that; Debian backports play the same role.
  - **Package manager on the TV:** none. Viewers see only Tenfoot's own app finder. A graphical package
    manager (CachyOS now ships Shelly, which may itself be replaced by CachyOS Package Installer 2.0) is a
    maintainer tool, not part of the living-room interface.
  - **Session:** an X11 kiosk (Openbox) as a fallback on old GPUs where Wayland misbehaves. Waydroid needs
    Wayland (nested in Weston under X11 at a cost), so the default is a Wayland kiosk compositor (cage or
    labwc), chosen per device by the same self-test.
  - **Android apps through Waydroid (owner):** an optional "Android apps" step in setup that installs
    Waydroid and lets the helper add, each optional: Flicky (app.flicky, a GPL-3.0 F-Droid client built for
    Android TV and the remote, from F-Droid or its GitHub releases), Aurora Store
    (anonymous client for Google Play apps) and microG (open replacement for Google Play services, which
    needs an image with signature spoofing; the community `waydroid_script` can add microG, ARM
    translation (libndk on AMD, libhoudini on Intel) and Widevine L3). Android apps become ordinary
    tiles. Expect: apps that need Play certification or Widevine L1 (Netflix-type HD) will not play or
    will play at low quality; Spotify's TV app usually works with microG. Needs a device test on the
    Latitude 7420 first; on the Wyse only if the GPU and CPU keep up.
  - **Gap research (6 December 2026):** the parts exist (KDE Plasma Bigscreen in Plasma 6.7, Flex
    Launcher, Bazzite's HTPC image, LibreELEC 13 beta, WayDroid-ATV Android TV 16 builds, VacuumTube,
    Jellyfin), but nothing ships them as an appliance for non-technical older viewers: one launcher as the
    whole interface, a browser profile per streaming site, quiet Debian updates with snapshot rollback, a
    plain-words driver and video check, and support for weak old graphics. The gap is narrow; watch
    Plasma Bigscreen, which could grow into it. Stream quality: Linux browsers are capped at 1080p (720p on
    some services), and Android TV on x86 has only Widevine L3 (often SD), so Android TV's advantage is its
    interface, not picture quality. Spotify on a TV: a Spotify Connect receiver (librespot/spotifyd) with
    the phone as the remote is the dependable route; the Android TV app through Waydroid is unconfirmed.
    Punktfunk (unom, open source, Rust, QUIC) runs on Linux as host and client (Flatpak
    `io.unom.Punktfunk`), so it fits as an ordinary tile.
  - **Agreed (owner left the choice to the lead, 6 December 2026):** the kiosk session runs on labwc (Wayland,
    Openbox-like, light), with X11 + Openbox as the fallback the self-test picks on old GPUs. The optional
    desktop, off by default and reached from Settings, is XFCE (proven on the Wyse under Linux Mint;
    X11 first). *To revisit (9 December 2026):* the owner's brother found Linux Mint XFCE "a little
    heavy" on the Wyse. **Owner's decision:** compare, on the Wyse, plain XFCE (no Mint extras) with an
    Openbox desktop (Openbox is already in the image for the X11 fallback; add a panel, a light file
    manager and the needed settings tools), then pick by memory, disk, start time and ease. Not Fluxbox:
    it would be a second window manager on a small drive. *Superseded if the 11 December proposal holds
    (see "Tenfoot OS desktop: lighter than LXQt"): the desktop becomes labwc itself, and Fluxbox replaces
    Openbox as the X11 fallback, so there is still only one X11 window manager.*
  - **Built-in updater and everything on the TV (owner):** Settings has "Check for updates", which takes a
    snapshot, then runs apt (Debian and Tenfoot's own repository), then reports in plain words with "Go
    back to yesterday" if something broke. Every setting the appliance has is reachable from the TV with
    the remote; the desktop is never needed for normal use.
  - **Screen, sound and drivers from the TV (owner, 6 December 2026; for the Debian appliance, not Phase 1):**

    From the owner's Android TV x86 trial on a Dell Latitude 7420: the internal screen had to be unplugged,
    120 Hz and per-app refresh rates could not be set, and HDMI sound took hours to get working. Tenfoot's
    daemon owns these on the Debian appliance (wlr-randr/kanshi, PipeWire/WirePlumber), set from the TV with the remote:
    - **Which screen:** TV only, laptop only, or both; "TV only" turns the built-in panel off in software
      (`wlr-randr`/kanshi), restored if no picture is confirmed within 15 s.
    - **Resolution and refresh rate:** chosen from the modes the TV reports, with the same 15 s "Keep this?"
      countdown. Per-app refresh rate (for example 24 Hz for films, 120 Hz for games), switched when the app
      comes to the front and back at home.
    - **Sound output:** a list of outputs (HDMI, TV speakers, headphones, Bluetooth) with a test sound; the
      daemon sets the default device (PipeWire/WirePlumber) and remembers it, switching back to HDMI when
      the TV returns.
    - Setup's system check gains "Picture" and "Sound" steps using the same screens.

    - **Driver selector (owner):** a "Drivers" screen in Settings and in setup's system check. For the
      graphics, sound, network and Bluetooth devices it shows, in plain words, the device, its driver and
      date, and whether video decoding and HDMI sound work (the self-tests above). Choices offered:
      the kernel driver (for example `amdgpu` or `radeon`), firmware packages, a backports kernel and Mesa,
      each tried safely and kept only if the self-test passes, with a snapshot first and "Go back to the
      previous driver".
  - **Second target device:** the owner's Dell Latitude 7420 2-in-1 (Intel Iris Xe), with the Punktfunk
    streaming client; strong enough for Waydroid, which brings Android TV apps such as Spotify's
    10-foot interface.

## Phase 2 maintenance: remote help (kickoff fix 6)

Add an optional screen-sharing tool, for example RustDesk, to the maintenance list alongside SSH and
`launcherctl`, because some problems need the administrator to see the TV screen. Off by default; started
from the administrator menu; never reachable without the administrator code.

## App lifecycle: close or keep in the background (owner's request, 6 December 2026)

Requested: an Android-TV-like choice between closing apps and keeping them open in the background,
closed by default, with a global setting and a per-app setting; a way to close an app from inside it;
and an option to optimise resources.

- **Global default:** apps close when Home is pressed (the plan's current behaviour, §3.6).
- **Per-app setting "Keep open in the background":** Home hides the app instead of closing it; its tile
  shows a "running" marker (the `running` message of §3.7 already exists for this); choosing the tile
  resumes it.
- **Close from inside an app:** a long press of Home (or Menu then "Close app") closes the app instead of
  hiding it; the gamepad equivalent is Back+Start held longer than the Home chord.
- **Optimise resources:** a limit on how many apps stay open (the Wyse has 6 GB), and the daemon closes
  the least recently used background app when memory runs low.
- **Phase:** the plan lists "keeping selected apps running in the background" in Phase 3 (§8.4). Whether
  to move the per-app setting into Phase 1 is a decision for after Phase 0. The daemon's state machine
  (§3.4) needs a `Background` set of apps next to `App`.
- **Tested early:** spike 0.5's `background` ending measures returning home with an app still running and
  bringing the app back; spike 0.3 records each browser's memory, which sets the limit.

## More apps and features (owner's ideas, 6 December 2026)

**Owner's decision (6 December 2026): build all of these in Phase 1, as Wave 2b after the Wave 2 merges.**
Waydroid and the music visualiser are optional (off by default); the visualiser must be well designed,
not a test pattern. Waydroid is recorded only: it runs on Linux, and Linux versions are not written now.

- **VacuumTube kept open (owner).** The owner uses VacuumTube like an Android TV home app: it starts with
  Windows, fullscreen and hidden, and is never really closed, so opening it is instant. This is the
  per-app "Keep open in the background" setting above, plus "start hidden at sign-in". The daemon
  already tracks a running app (`running` message, "In use" marker); what is missing is the `Background`
  set in the state machine and Home hiding instead of closing. Lead's suggestion: bring this setting
  into Phase 1 for one app (VacuumTube) after Wave 2, because spike 0.5's `background` ending already
  measures it. VacuumTube updates itself when it closes, so a kept-open app also needs a quiet moment to
  restart (for example at night).
- **Playback controls (owner).** Play, pause and seek from the remote while VacuumTube is open come
  from Windows media sessions (spike 0.12). Electron apps usually register one; needs device test.
- **Android TV apps.** Waydroid runs only on Linux, and Microsoft ended the Windows Subsystem for Android
  in March 2025, so Windows has no light way to run Android apps; an emulator is too heavy for a
  GX-415 with 6 GB. Recorded for the Linux platform module (plan's later phase), where Waydroid could
  be one more app type, tested first for video decoding on the Radeon HD 8330E.
- **Jellyfin.** The Jellyfin desktop player as a program tile (it has a TV-style fullscreen mode; exact
  options to be checked), or the Jellyfin web page as a website tile. Server address and sign-in go
  in the setup wizard's sign-in step. Its playback would show in media sessions like VacuumTube.
- **Music visualiser.** A full-screen visualiser while music plays, as a test of the GPU and of Lite
  mode: drawn with transform and opacity only (or a small canvas), reacting to the playing audio
  through Windows loopback capture. Off by default; a good Phase 0-style trial before any design work.
- **Owner's additions (6 December 2026):**
  - **An easy place to close an app:** a spot reachable with the D-pad or controller to end playback and
    close an app, for apps kept in the background too (for example a "Close" choice on a running app's
    tile and in the Home overlay). No long press needed to find it.
  - **One sound at a time:** when an app starts or comes back to the front, any other app that is
    playing sound is paused first (Windows media sessions, spike 0.12), so two streams never play at once.
  - **Downloads without a signature:** the owner accepts GitHub's published SHA-256 over HTTPS (from the
    allow-listed hosts) for VacuumTube, Stremio Service and mpv.
  - **"Call for help" opens a GitHub issue:** the daemon creates an issue in a repository the
    maintainer chooses, with a fine-grained token limited to that repository's issues. Off until set up.
    The issue holds the daemon state and recent log lines, never sign-ins or personal details, and setup
    warns that issues in a public repository are public.
  - **Tenfoot is for anyone:** the owner wants other people to be able to use it, not only this family.
    Settings, wording and defaults must not assume this family; PRODUCT.md is to be made general before the
    repository is ever made public.
- **Classic TV and radio (owner, 6 December 2026):**
  - **BackWhenTV** (backwhentv.com): free, no account. It has a browser player at `/tv/` with remote-style
    keys (arrows change channel, Enter opens the guide, digits go to a channel, F fullscreen) and a direct
    Windows download. Its live Pluto TV channels are only in the apps. Offer it as a starter app: the web
    player as a website tile first, the Windows app after a device test.
  - **Local Now** (localnow.com): free, US only, live classic-TV channels (for example Johnny Carson,
    Carol Burnett, Dick Van Dyke). No Windows app was found, and it is not known whether the website plays
    without signing in or works with a remote. Trial it as a website tile before offering it.
  - **MeTV:** left out. There is no free official stream; the legal routes are an antenna or paid live-TV
    services.
  - **Internet radio:** a built-in radio screen using the open Radio Browser directory
    (api.radio-browser.info), played by mpv, with big station tiles, favourites and the music visualiser.
    Playback follows "one sound at a time".
- **Find and add apps from inside Tenfoot (owner, 6 December 2026; Wave 2b):** one "Add an app" screen,
  part of the launcher itself and the same in every shell (no separate store program), where the viewer
  or helper searches for popular apps and adds them in one step:
  - **Tenfoot's own list** (`resources/catalog.json`, in the repository, reviewed by hand): TV-friendly
    websites and web apps (for example Pluto TV, Tubi, BackWhenTV's web player, Local Now, Internet
    Archive, radio) and Windows apps with an install recipe (winget package id, or a GitHub repository,
    asset pattern and the checksum rule). Each entry says if it works with a remote, needs a sign-in, or
    is US only.
  - **Websites and web apps (PWAs):** added as website tiles in their own browser profile; a site's web
    app manifest gives its name and icon. No browser extension store, no unknown downloads.
  - **Windows apps:** searched with winget when it exists (its manifests carry SHA-256 checksums);
    Tiny10 may lack winget, so the catalog's own recipes come first. Only the daemon installs, with the
    same download rules as the setup scripts (HTTPS, allow-listed hosts, signature or published
    checksum, free-space check). Installs are per user where the installer allows it.
  - **Search with the remote:** the on-screen keyboard (spike 0.9), plus categories (Films and TV,
    News, Music and radio, Games, Family) so most people never type.
  - **The result is an ordinary tile** in a chosen row, with its icon found by feature A.
- **Repository public (owner, 6 December 2026):** the repository stays public; PRODUCT.md was made
  general, and no personal details go into the repository.
- **Lead's suggestions** (small, each optional):
  - Turning the TV on and switching its input with HDMI-CEC through a USB adapter (the Wyse has no
    CEC of its own).
  - A photo slideshow after some idle time at home, from a folder or USB stick; it also protects the
    TV from a still picture.
  - An on-screen volume bar when the remote's volume keys are pressed.
  - A "Call for help" tile that sends the owner a message (fits Phase 2 remote help).
  - Going home and closing apps after a long idle time at night, to save power.

## App types (owner's request, 6 December 2026)

The plan's providers are website, program and player (§4.13). The request adds:

| Type | How it starts | Tracking | Phase |
|---|---|---|---|
| Website | Browser in app mode, own profile (§4.3) | Process tree (job object) | 1 |
| Progressive web app | Browser `--app-id` or `--app=<start URL>` with the profile it was installed in | Process tree | 1 |
| Ordinary program (.exe) | Direct start | Process tree | 1 |
| Shortcut (.lnk, .url) | Resolve the target and start it; `.url` through its handler | Process tree, or window match when it hands over to a running program | 1 |
| Store / UWP app | Activation interface (`IApplicationActivationManager`), works without Explorer | Window match: the app runs outside the launcher's process tree | 1, if spike 0.10 shows Store apps exist on the chosen Windows build |
| Programs installed by an MSI | Through the Start Menu shortcuts the installer creates (§4.5); the launcher does not run installers | As shortcut | 1 |

Spike 0.5 already covers programs, browsers, Store apps (`-IncludeStoreApp`) and shortcuts (`-Shortcut`).

## Themes and shells: design brief for Phase 1 onward (owner's brief, 6 December 2026)

**Not built yet: Phase 0 results come first.** This brief replaces the earlier notes on the rows layout,
optional cards, wallpapers and themes. Phase 1 designs the theme system so that everything below fits
without a rewrite (see "Phase 1 design" at the end). The owner's two inspiration images are for
direction only; nothing in them is copied.

### 1. Two levels: skins and shells

- **Skin:** colours, fonts, sizes, corner radius, wallpaper and sounds. A theme code carries a skin, and
  the colour editor changes it.
- **Shell:** a whole different look and layout for the home screen. Each shell is its own set of React
  components over the same data (tiles, rows, weather, now playing). A shell can move the clock, change
  how rows look, or replace the row dock entirely, the way Jellyfin themes transform their interface.
- **Every shell supports the same things:** the focus outline, remote navigation, Lite mode, large text and
  the Home button. Shells change the look, never the behaviour.
- **Phase 1:** the shell system, the default shell, and one second shell as proof that switching works.
  The other shells come in Phases 2–3.

### 2. Default shell: "Living Room" (from the inspiration images)

- **One row by default.** More rows can be added; Down reaches them, and the next row peeks in at the
  bottom. Rows can be renamed, reordered and filled with any tiles.
- **Tiles show each app's real logo or icon:** from the web app manifest or the favicon (plan §4.2), or
  extracted from the program itself for programs and Store apps. The launcher fetches or extracts icons
  on the device when a tile is added. The repository bundles no brand artwork; there is a generic icon
  for anything that has none.
- **A floating row dock** over a full-screen wallpaper.
- **A large clock and date**, a **weather card** with units (°C/°F) and a 5-day forecast (Open-Meteo's
  daily forecast, plan §4.12, with its attribution), and **small status icons** (network, settings) at
  the top.
- **The current thick yellow focus outline stays.**
- **Wallpapers:**
  - A set of good static defaults, original or properly licensed: Material-style soft abstract shapes and
    gradients (generated like spike 0.1's), plus a few photographs. Each photograph's licence is recorded
    in `themes/wallpapers/LICENSES.md`.
  - **Choose your own** from a folder or a USB stick (read-only, plan §4.11). The launcher prepares a copy
    at screen size (plan §6.4 rule 6).
  - **Automatic accent colour:** when a wallpaper is set, the accent is picked from it once, Material You
    style, then adjusted until text on it passes the contrast check. It can be overridden in the editor.

### 3. Shells to build later

All are original designs that evoke an era. No trademarked logos, names, wallpapers, sounds or fonts
copied from Microsoft or anyone else. Fonts are open-licensed and bundled; sounds are original.

| Shell | Look | Notes |
|---|---|---|
| **Reactor** (original-Xbox era) | Dark green-black background, glowing green translucent panels, a slowly pulsing orb made in CSS/SVG, chunky rounded menu blades, a green focus glow | Optional short original UI sounds, off by default. Spike 0.1's "Console 2001" skin is its colour prototype |
| **Meadow** (Windows XP era) | An original rolling-hills-and-blue-sky wallpaper, glossy blue-and-green gradient bars, a start-panel-style app list, rounded bubbly buttons | Spike 0.1's "Desktop 2001" skin is its colour prototype |
| **Aero Glass** (mid-2000s glossy) | Glassy reflective tiles, aqua tones, soft light streaks | Glass is pre-rendered images, never live blur (§6.4) |
| **Cinema** | Dark and minimal, large posters and artwork from now-playing sources when enabled, very little chrome | Needs now playing (section 5) |
| **Big & Clear** (accessibility) | Very large tiles and text, high contrast, no motion, one row | One-press switch from the settings screen |

Every shell keeps the yellow-or-equivalent focus outline at the accessibility floor (contrast, size).
Glow and orb effects become static images in Lite mode.

### 4. Custom themes, codes and the editor

- **Colour editor:** change any colour in the skin with a live preview on a copy of the home screen. Warn,
  without blocking, when text contrast falls below WCAG AA. Offer "reset to shell default".
- **Theme codes:** export a skin as a short copy-and-paste text code, and import one by pasting.
  - Format: `TVL1-<base64url(deflate(JSON))>-<checksum>`. The readable prefix carries the format version;
    the JSON carries the skin values, the shell name and wallpaper references, but no images.
  - A wallpaper reference falls back to a bundled wallpaper, or the code points to a full theme pack file.
  - Invalid codes, or codes from a newer version, fail with a clear message, never a broken screen.
  - Parsing and validation live in the shared Rust library, so `launcherctl theme import <code>` uses the
    same rules.
- **Theme packs:** a zip with the skin JSON, one or more wallpapers, an optional small CSS file and
  sounds, for sharing complete themes (plan §4.8).
- **Safety:** user CSS cannot load anything from the internet: `url()` may point only to files inside the
  pack, and `@import` is refused. Sizes are limited. A broken theme falls back to safe theme mode
  (plan §3.5, test T8).

### 5. Now playing (off by default; weather on by default)

- **Prefer the operating system's media session** over a separate integration per service:
  - Windows: System Media Transport Controls (the global session manager).
  - Linux: MPRIS.
  - These report what's playing in Brave, Edge, the Spotify app, mpv and others, with title, artist,
    artwork and play/pause.
  - Reading sessions and sending play/pause controls other programs, so it lives in the daemon (rule 1);
    the UI only shows it.
  - **Check on the Wyse what each source actually reports.** Tiny10 may have removed the interface.
- **Stremio:** first check whether the media session already covers Stremio Web (browsers publish the
  page's media session). Only if it doesn't, research what Stremio Service or Stremio Web exposes locally.
- **Spotify:** media session first. Use the Spotify Web API only if it adds something needed, after
  checking its current developer terms and sign-in requirements.
- **Display:** an optional card or row with the artwork, title, play/pause and "open app". Each source can
  be switched on or off in settings.
- **Early check (approved by the owner in the Phase 1 handoff):** spike 0.12 that lists the media sessions Windows reports while Brave, Edge, Stremio Web, Spotify and mpv
  play. It answers the Tiny10 question before Phase 3 depends on it.

### 6. The first-run "wow"

- A short, skippable start-up animation in the chosen shell's style: under 3 seconds, static in Lite mode,
  and any key skips it.
- A first-run **theme picker** with previews of each shell on the TV, chosen with the remote and
  changeable later in settings. To stay within the Wyse's budget, only the highlighted shell is live; the
  others show pre-rendered pictures made by the Playwright picture check at build time.
- A one-screen setup: weather location (picked from a list, no typing), which apps to show, and text size.

### 7. Performance and checks

- Every shell and skin passes the §6.4 rules. In Lite mode only movement and fades are animated, with no
  live blur; the orb, glass and glow effects become static images.
- Each shell is measured on the Wyse with spike 0.1's frame-time meter before it counts as done.
- Every shell gets accessibility and design-critique passes, plus Playwright screenshots in
  full and Lite mode.

### Phase 1 design: what makes this fit without a rewrite

1. **One data model, many views.** The UI keeps rows, tiles, weather, now playing and status in shared
   stores fed by the daemon (plan §3.7). Shells only read them through hooks such as `useRows()`,
   `useWeather()` and `useNowPlaying()`, and never fetch or start anything themselves.
2. **Behaviour outside the shells.** Focus movement, input actions, the Home button, Lite mode, text size
   and sounds live in `launcher/ui/src/core/`. A shell marks its focusable items with a `useFocusable()`
   hook; the core decides where focus goes and draws nothing a shell can turn off. A shell cannot catch
   Home.
3. **A shell is a module with a manifest:** `launcher/ui/src/shells/<id>/` exports its home screen, an
   optional start-up animation, its default skin, its Lite-mode fallbacks and a preview picture. A
   registry lists the installed shells. Shells are built into the app, not loaded from theme packs, so
   theme packs never run code (plan §4.8).
4. **A skin is a versioned JSON document** (`SkinV1`) with named colour roles, open-licensed fonts, a text
   scale, sizes, radii, a wallpaper reference (`bundled:<id>`, `pack:<file>` or `user:<path>`) with
   `accent: auto|manual`, sounds (off by default) and motion settings. It becomes CSS variables through
   the existing token path. Shell-specific tokens are namespaced (`shell.<id>.*`) and validated against
   that shell's list. The token check (§9.4) applies to every shell.
5. **A shared contract test runs every shell:** every tile reachable with the arrow keys, Home works, the
   focus outline is visible on every tile, large text doesn't clip, and Lite mode animates only
   `transform` and `opacity`. The Playwright picture check shoots every shell in full and Lite mode.
6. **Second shell in Phase 1: Big & Clear** (recommended). It proves switching with the most different
   layout, it is the most useful for the parents, and it is the cheapest to make fast. The owner may pick
   another.

### Phases for this brief (proposed)

| Phase | Work |
|---|---|
| 1 | Shell system and skin schema; Living Room shell; Big & Clear shell; real icons; weather card with 5-day forecast and units; status icons; default wallpapers, choose your own, automatic accent; one-screen setup and theme picker |
| 2 | Colour editor; theme codes; theme packs with the CSS safety rules; Reactor and Meadow shells; start-up animation; optional UI sounds |
| 3 | Now playing (media sessions; Stremio and Spotify only if needed); Aero Glass and Cinema shells |

## Trial build tooling (6 December 2026)

- `TV_LAUNCHER_LAPTOP_TEST=1` (launcherd): a test mode for working PCs. The watchdog only minimizes or
  closes windows of programs the daemon started, and never hides the taskbar. Its log says what it did
  not do. Never set on the Wyse.
- `npm run dist` stages the installer's folder `dist\tenfoot\` (the three programs, `setup\` and the
  bundled icons in `resources\icons\`). The installer now ships the bundled icons too: before this, a
  fresh install had none.

## Audience and licence (owner, 6 December 2026)

- **Audience:** Tenfoot is an easy-to-use, good-looking TV launcher for anyone. The "elderly users and
  their carer" framing is dropped from the product, the design direction and the screens' wording. The
  setup wizard speaks to whoever is setting up the TV. Accessibility rules stay blocking (rule 8) as
  good design for a screen read across a room, not as a special audience.
- **Licence:** permissive open source. Anyone may do anything with it, and it is never to become closed
  source. Any UI technology must fit that (see spike 0.13 on Slint's licences).

## Rust-only if Slint passes on the Wyse (owner, 6 December 2026)

- Spike 0.13 (branch `spike-0.13-slint`, `spikes/0.13-slint-home/RESULTS.md`) showed the Living Room
  home in Slint with no visible downgrade. With the software renderer it uses about a tenth of the
  memory: one process and 42 MB, against 7 processes and 430 MB.
- **Owner's decision:** if the Slint build works on the Wyse, it becomes the replacement. From then on
  Tenfoot is Rust only (Slint UI and the Rust daemon), for both the Windows and the Debian builds.
  Tauri, React and WebView2 are retired.
- **Gate, in order:**
  1. The Wyse test kit (`spikes/0.13-slint-home/wyse/`): focus movement smooth on the software or
     OpenGL renderer.
  2. Slint's answer on whether a boot-to-Tenfoot appliance counts as "embedded" under Royalty-free 2.0.
  3. Screen-reader support for the tiles (`accessible-delegate-focus`).
- **What a rebuild covers:** every screen, not only home. That means settings, the 9-step setup wizard,
  Big & Clear, Add an app, icons and themes, and the shell contract test (Playwright cannot drive Slint;
  the test moves to Slint's own testing API). Streaming sites still open in real browsers (rule 2).
  Without WebView2, no screen needs it any more.

## Updates from GitHub Releases (owner, 6 December 2026)

The owner wants Tenfoot to update itself from the project's GitHub releases, so a fix made once reaches
every TV without a USB stick.

- **Where:** in the daemon (`launcherd`). Both the Tauri and the Slint builds share it, so it doesn't wait
  for the rebuild.
- **How (first design, to refine):**
  - check the latest release at most once a day, in a background job, never on the run loop;
  - download the installer asset to a temporary folder;
  - check it against a SHA-256 published with the release (and later a signature);
  - install only at home, when nothing is playing, or at the next start;
  - keep the previous version so a failed start rolls back.
- **Rules:**
  - an update never interrupts an open app;
  - a settings switch turns it off;
  - it works offline (a failed check is silent and retried the next day).
- **Not built yet.** It needs release builds published on GitHub first (`npm run dist`, then a release
  with the installer and its checksum).

## Rust build becomes the main line (owner, 6 December 2026, evening)

- **The decision:** after testing trial 0.1.3 on the Wyse, the owner called the WebView2 build "a good proof of
  concept". From now on the Slint build is built out fully (branch `slint-rebuild`, on the gaming PC).
- **More thorough testing is required** of launching apps, adding custom apps and behaviour in general, not
  only of the screens.
- **The owner's findings on 0.1.3, to fix in the Rust build:**
  - the Windows key opens the Start menu;
  - adding a custom app doesn't add it;
  - launching an app flashes dark, then white;
  - the UI is too big at 1080p;
  - the network and Settings controls belong top right;
  - Home always looks focused (yellow).
- **The merge gate still applies.** (Waived by the owner on 7 December 2026; see the end of this file.)

## On-screen keyboard and a subtler focus (owner, 7 December 2026)

- **Tenfoot's own on-screen keyboard,** built once in the core (`launcher/slint/ui/core/keyboard.slint`) and used
  by every text field (Wi-Fi password, Jellyfin address, weather town, theme code). Remote first: QWERTY,
  Shift and Caps, symbols, Space, Backspace, Done, "Show password".
- **The keyboard is a choice:** Tenfoot's keyboard, the system's on-screen keyboard, or none (a physical
  keyboard and trackpad, as some people use). A new config field, `onScreenKeyboard: tenfoot | system | off`,
  is chosen in the setup wizard and in Settings. Either place is reachable by remote, so a keyboard turned off by
  mistake can be turned back on without one. A physical keyboard always types into the focused field.
  Opening the system keyboard is the daemon's job (rule 1), behind a platform trait. "System" means the
  Windows on-screen keyboard on Windows. On Linux it means whatever keyboard the person
  installs (Maliit, Squeekboard, Onboard and so on), set by a command in the config. Linux covers both later
  forms: the Debian appliance, and Tenfoot as an ordinary program on someone's existing Linux desktop. Only the Windows side is
  built now (CONTRIBUTING.md: no Linux versions yet). Light first: nothing extra runs while the keyboard is closed.
- **A subtler focus indicator:** the owner finds the thick yellow ring on every item too strong. The focus
  stays unmistakable from across the room (WCAG 2.2 Focus Appearance: at least 3:1 against the unfocused
  state and the neighbouring colours, at least a 2 px perimeter), but it gets a quieter default. The bold yellow
  ring stays as an accessibility option ("Strong focus outline"). This overrides PRODUCT.md's "the thick
  yellow focus outline stays in the default shell"; that line and DESIGN.md are updated once the owner
  picks a style from the prototypes.
- **Picked (owner, 17 December 2026): a soft gray fill with a thin white edge.** The focused item gets a
  lighter, translucent fill of the text colour, a thin edge in the text colour, a small growth (within the
  6 % cap) and its shadow image; text stays the text colour. Bright white fill was "too bright"; gray alone
  fails the 3:1 rule on dark skins, the edge fixes that. It matches what Roku, Steam Big Picture and PS5
  do (thin white outline on tiles, lighter gray on menu rows; screenshots gathered 17 December). It applies
  on every screen and in the music and video players. The thick yellow ring stays as "Strong focus outline".
  **Not on the homes that copy another experience** (owner, 17 December: "a different experience
  altogether"): Blue Bar keeps Confluence's own highlight, Estuary (when built 1:1) keeps Estuary's, and
  Crossbar's main menu has no frame at all, as on the console it is after: the chosen item is larger,
  brighter and lit from behind. The same goes for any later console- or Kodi-style home. The other focus
  styles (the strong outline) still draw their ring there.

## Tenfoot as an ordinary Linux program (owner, 7 December 2026)

Besides the Debian appliance (boots straight into Tenfoot), Tenfoot is meant to run eventually as an ordinary
program on an existing Linux desktop, for people who don't want the whole appliance. Keep the `platform`
seams general enough for both: the daemon must not assume it owns the session, and features such as the
system keyboard, autolaunch and the shell are per platform. Not built now (CONTRIBUTING.md: Windows first). Note for
the licence question: as a normal desktop program on Linux it falls under Slint's Royalty-free 2.0 "desktop"
case, like the Windows build. Only the appliance raises the "embedded" question.

**What Linux changes for "Home always works" (7 December 2026):**
- **Launching is easy everywhere.** A new app window normally gets the focus, as with Heroic, Lutris, Steam
  or Kodi, and xdg-activation lets Tenfoot hand the focus over properly.
- **Home that closes the app works on any desktop.** The daemon started the app, so it ends the process, and
  Tenfoot's window is focused again.
- **The Home key is read from the input devices directly (evdev),** so it works even while a game has the
  screen. It needs the `input` group, set once by the installer.
- **Pulling Tenfoot over an app that keeps running is what Wayland blocks.** That would be "pause the show,
  go home, come back".
  - In the appliance build it works, because Tenfoot runs its own kiosk compositor (for example cage or
    labwc), as SteamOS runs gamescope.
  - On a KDE desktop it works through a KWin script.
  - On GNOME it needs an extension.
  - Elsewhere it falls back to closing the app.
- **Order:** the appliance first, then the ordinary desktop program.

## Voice to text (owner, 7 December 2026)

The owner wants speech typing wherever text is typed. It plugs into the same text-entry path as the
on-screen keyboard: a microphone key on Tenfoot's keyboard, and a remote's voice button if it has one.
- **Choice, like the keyboard:** Tenfoot's own (offline, on the device), the system's (Windows voice
  typing; on Linux whatever the person installs), or off.
- **Light first:** nothing listens or stays loaded while no one is speaking. The recogniser and its model
  load only while the microphone key is held or on, and unload afterwards. The model is an optional
  download in setup, because the Wyse's flash drive is small.
- **Candidates for "Tenfoot's own":** Vosk (Apache-2.0; small models of about 40–50 MB, fast enough for
  weak CPUs) as the default, and whisper.cpp (MIT; more accurate, heavier) for stronger machines. Both are
  permissive, which fits Tenfoot's licence. To be measured on the Wyse before choosing.
- **Privacy:** offline by default; no audio leaves the device. Listening is always visible on screen.
- **Owner (rule 1):** the daemon owns the microphone and the recogniser, possibly as a helper started only
  while listening; the UI only shows state and receives text.
- Needs a microphone: a remote with a voice button, a USB microphone or a webcam. It must be tested with the
  real remote.
- **Generic voice remotes work out of the box (owner, 7 December 2026: no specific remote; "have some stuff
  baked in for support").** The cheap air-mouse voice remotes (G20S, MX3 and the like) plug in a USB receiver
  that shows up as a keyboard, a mouse and a USB microphone, all on one USB device. Tenfoot:
  - recognises the common voice-button codes by default: the HID consumer usages for voice command and
    search, `KEY_SEARCH`/`KEY_VOICECOMMAND` on Linux, and the keys these remotes are known to send;
  - picks the microphone that belongs to the same USB receiver as the button that was pressed, then any
    other USB microphone, then the default input;
  - has a "Press your voice button" step in setup and on the Buttons screen (custom button mapping) for a
    remote whose code isn't known, and one test line ("Say something") that shows the words heard;
  - with no microphone found, says so plainly instead of showing a dead button.
  Hold to talk, or tap to start and tap to stop: both, because remotes differ in whether they send a
  release. Needs device test with several cheap remotes; the owner plans to try several.
- Built after the keyboard lands.

## Shells that feel different, not recolours (owner, 7 December 2026)

The owner's words: an earlier attempt "only changed the colours". Themes must feel like new shells, with
their own layout, navigation, movement and pictures, while behaviour stays the same (input rule, Home always
wins, one item focused). Moved forward from Phase 2 into the Slint rebuild:
- **Reactor** (original-Xbox era, brief §2): dark green-black, glowing translucent green panels, chunky
  rounded menu blades that slide in from the side, an orb. The orb moves only around input and settles
  within seconds (nothing runs when nothing changes); Lite shows it still.
- **Meadow** (Windows XP era, brief §2): an original rolling-hills wallpaper, glossy blue and green bars,
  a start-panel-style app list, rounded bubbly buttons.
- **New: a media-centre shell (XBMC era):** a large horizontal or vertical main menu of words (Watch,
  Music, Pictures, Apps, Settings), big readable type, a sub-menu sliding out for the focused entry, and a
  full-screen backdrop that changes with the focus. Working name **Marquee**; the owner may rename it.
- **Originality (PRODUCT.md):** inspired by those eras, never copies. No Xbox, Microsoft, Windows, XBMC or
  Kodi logos, names, fonts, sounds or wallpapers (no Bliss photo, no Tahoma or Xbox fonts). Bundled open
  fonts and original art only.
- **Each shell is tested like the others:** the contract test, behaviour tests (launch, return, Home,
  notices, still open), the random-input and fast-navigation tests, 1.5× text, Lite mode, and a design
  critique plus an accessibility review on its screenshots.

## Custom style import and export (owner, 7 December 2026)

People can share their own look: a theme pack (skin, the restricted `pack.css` style sheet, pictures, icons)
can be exported to a file and imported from a file or a USB stick in Themes, alongside `TVL1-` codes.
Free-form CSS can't drive a Slint UI, so "custom CSS" means the `pack.css` subset (spike 0.13): named parts,
an allow-list of properties, and a plain refusal message for anything else. The focus indicator can never be
changed by a pack. Imported packs are checked before they apply: size limits, no `..` paths, valid pictures.

## Home-screen widgets in slots (owner, 7 December 2026)

Each shell defines fixed **slots** (for example a corner, a side column, a strip). People add, remove and move
widgets (clock, weather, status chips, later now playing) between those slots, and turn any of them off. A
widget resizes to the slot it is in. The shell decides where the slots are; people decide what goes in them.
Set from Settings or Themes with the remote. This replaces "fixed layout plus switches".

## Windows updater, signed (owner asked, 7 December 2026; moved into the Slint rebuild, with Wave 4)

- Source: the project's GitHub Releases (`releases/latest`), with no Store or winget, which Tiny10 may lack.
- Every release has a manifest (version, file, size, SHA-256) signed with Ed25519 (minisign format). The
  public key is built into `launcherd`. The private key stays with the owner, offline, never in the
  repository. A bad signature or hash means the download is refused and deleted.
- The daemon owns it (rule 1). Download and checks run as a background job, never on the run loop. It
  installs only at home with no app open, by running the installer silently, then restarts Tenfoot.
- Settings has "Check for updates", with progress and the result in plain words, and an optional automatic
  check at most once a day (off by default). Nothing runs in between.
- Rollback: the previous version is kept. If the new UI fails to start 3 times in a row (the supervisor's
  existing count), it rolls back on its own. "Go back to the previous version" is in Settings.
- Tests against a local fake release: bad signature, bad hash, interrupted download, no network, no update
  while an app is open, automatic rollback. Never a real install on a build PC.
- The Debian appliance keeps its own plan (apt, a snapshot first, "Go back to yesterday").

## The product vision: what makes Tenfoot distinct (owner, 7 December 2026)

The owner's goal: a product that blows other launchers away. It must be clearly distinct from Flex Launcher,
and better than "just use Waydroid plus an Android TV launcher". What carries that:
- **Shells you can share like code:** a shell is a folder (`.slint` files, pictures, a `pack.json` manifest)
  that people copy from someone's repository and switch to: a whole new layout and feel, not a recolour.
  Built-in shells (Living Room, Big & Clear, Reactor, Meadow, Marquee) are built the same way and double as
  examples. Packs are markup only (no code runs). The core keeps focus, Home and accessibility, and a
  self-check runs the contract rules before a pack is enabled, falling back to the safe theme. Spike 0.14
  tests whether this works and what it costs (exe size, load time on the Wyse) before the shells are built.
- **Deep per-shell customisation:** each shell declares its settings (default colours, sizes, widget slots).
  Themes edits them, and theme codes and pack files share them.
- **Every kind of app as a tile:** websites and installed web apps (PWAs), programs, shortcuts, Store/UWP
  apps (contracts §1). The "Add an app" screen and the **app library** (the catalog: search common apps and
  add or install them from the TV) move into the Slint rebuild; both were Wave 2b.
- **Buttons your way:** a Buttons screen in Settings remaps any remote, gamepad or keyboard button
  (`input.json`), without redoing setup.
- **Native and light:** one Rust program, about a tenth of WebView2's memory, no Android layer; real
  browsers with one profile per app; Home always wins (the daemon owns windows).
## Network status and Wi-Fi screen (owner's request, 7 December 2026)

The home chips show how the TV is connected (cable, Wi-Fi with signal bars, or not connected, in the warning
colour when there is no internet). The chip is a button that opens a network screen, which Settings also
lists. The screen shows the connection, lists the Wi-Fi networks strongest first with a lock on secured ones,
scans again on request, joins a network (the password is typed on the core's on-screen keyboard), and
forgets a saved one. Opening the screen and joining need no code, because joining Wi-Fi is everyday use, but
Forget asks for the settings code when one is set. A TV without Wi-Fi says so plainly. Only the daemon
touches the network (rule 1): additive messages `network`, `wifi`, `wifiNetworks` and `wifiResult`
(contracts §4 and §8), a `NetworkControl` trait with a Windows version, and a status poll every 5 seconds
that sends a message only when something changes. Disconnecting is in the protocol but has no button yet.

## The Rust build merged into main before the gate (owner, 7 December 2026)

- **The decision:** the owner merged `slint-rebuild` into `main` without waiting for the gate, so `main` is
  the Rust/Slint line from now on. The React/Tauri UI stays in the repository until Wave 4 retires it.
- **The three gate items are still open checks, not passed:**
  1. the 0.13 focus trial on the Wyse;
  2. Slint's licence answer for a boot-straight-into-Tenfoot appliance;
  3. Narrator/NVDA reaching the tiles.
  Until they pass, nothing in the repository claims the Rust build works on the Wyse.
- **Work continues on `slint-rebuild`** and is merged into `main` after each wave, with every check passing.

## What the settings code protects, chosen by the family (owner, 7 December 2026)

The settings code (4 digits, optional, set in setup) is a set of switches, not one lock. Each one is set in
setup ("What should ask for the code?") and later in Settings (a "Settings code" section, itself behind the
code):

| Switch | Default | What asks |
| --- | --- | --- |
| Settings | on | opening Settings |
| Adding apps | on | the Add an app tile and the app library (built: c88ded8) |
| Wi-Fi changes | on | joining a new network and forgetting one (opening the screen never asks) |
| Look | on | Themes and the wallpaper |
| On startup | off | Tenfoot starts on a code screen; once it's right, nothing else asks until Tenfoot restarts |

- The examples behind it: a family that only wants to stop strangers using the TV turns on "On startup" and
  turns the rest off; a family whose children may join Wi-Fi but must not add apps turns off "Wi-Fi
  changes" and leaves "Adding apps" on.
- Turning a switch off, changing the code and removing it always ask for the code.
- No code set: nothing asks, whatever the switches say.
- Stored in config.json by the daemon (sent with `uiSettings`), like the keyboard choice.

## Testing additions, queued for the review wave (owner, 7 December 2026)

1. **Mutation testing** (`cargo-mutants`) on the focus walk, the settings-code check, the config and
   catalog parsers and button mapping: every surviving mutant gets a test or a written reason.
2. **Real-window test:** the daemon in laptop-test mode (windowed, temporary config) starts a harmless app
   from a tile, Home is sent through Tenfoot's own channel (never synthetic desktop input), and the test
   checks Tenfoot is in front with focus on the right tile.
3. **Accessibility-tree check:** a read-only UI Automation script reads the real window as Narrator/NVDA
   would: every focusable item has a name and the focused item is reported. A first pass before the manual
   screen-reader gate, not a replacement.
4. **Overnight soak with a memory log:** hundreds of thousands of moves, screen changes and theme switches,
   memory written to a file; a leak is fixed, a plateau is recorded.
5. **Worst-case data on every screen:** long and non-Latin names, 0 and 200 apps, no or slow network, the
   daemon missing or crashing mid-launch; every screen keeps one focused item and no clipped text.

Each writes its results to a file so the same scripts can run on the Wyse later.

## Testing voice to text with generated speech (owner, 7 December 2026)

- A local script makes WAV files of about 50 TV phrases ("open YouTube", "search for cooking shows",
  "Jellyfin", "go home") with text-to-speech voices the build PC already has (Piper and others), at two
  speeds, with and without TV noise mixed in. The files go to a gitignored folder: voices on a build PC
  are not committed, and the public repository holds only the phrase list and the script.
- The voice test feeds those files to Tenfoot's speech recognition and checks the words and the action. It
  is skipped with a plain message when the folder is missing. A reference recognizer's results on the same
  files, where one is installed, give a baseline.
- Later: the same phrases played through speakers into a real microphone (a cheap voice remote or a phone
  running Tenfoot's test-remote app), as an occasional end-to-end run.
- The script reads model files only; it never starts, stops or changes other programs on the PC.

## Text size: any size the family wants (owner, 7 December 2026)

Today the choices are 1, 1.25 and 1.5 (`TEXT_SCALES`). The owner wants text as big or as small as each
household likes:
- A wider range in small steps: 0.75, 0.85, 1, 1.15, 1.25, 1.5, 1.75, 2 (smaller for a monitor at a desk or
  Tenfoot as an ordinary program, larger for a far couch or weaker eyes), with the screen behind the
  setting changing live as the value moves.
- Setup asks once ("Can you read this from your seat?") with bigger/smaller buttons over a sample screen.
- Every screen and shell is checked at the smallest and largest size: nothing clipped, one item focused,
  contrast unchanged. Below 1 the minimum sizes for labels still apply (rule 8): the scale never makes
  text smaller than the readable floor.

## Visual redesign (owner, 7 December 2026)

The owner's research pass wrote `docs/handoff/visual-redesign-prompt.md`; the owner approved running it.
It replaces the generic review wave. Lead's adjustments: Meadow's warning colour is darkened to reach 7:1
on its light surfaces (the prompt's #a6311f measures 6.0:1), and Meadow's dark focus ring (3.1:1 on the
sky) is tested to sit only on surfaces. Order: after the settings-code/text-size and voice work merge,
(1) tokens and states, alone; (2) system screens and (3) shells, in parallel; (4) empty states and the
full screenshot set at 0.75x, 1x, 1.25x and 2x. `DESIGN.md` and `PRODUCT.md` are updated to match. The
five testing additions follow, then the installer and updater.

## Now playing from Windows media sessions (owner's designs, 8 December 2026)

Now playing from Windows media sessions: title, artist, art, progress, play/pause/skip, for the Lavender
banner and the Guide's Spotify row (owner's designs, 8 Dec 2026). The Lavender home screen already has the
banner's layout (`launcher/slint/ui/screens/lavender/screen.slint`, `Banner`), shown only while
`LavenderState.playing-shown` is true; nothing sets it until this feature is built, and its screenshot
uses demo data only. Builds on spike 0.12 and section 5 ("Now playing") above.

*Basic now playing built 9 December 2026* (`docs/STATUS.md`): title, artist, art and
play/pause/previous/next on the Living Room and One row homes and Lavender's banner, off by default
("Show what's playing"). Still open from this entry: the progress line (Windows' timeline is not read
yet) and the Guide's Spotify row.

## Linux: gaps found after the December work (8 December 2026)

Features built since the Linux notes above were written that each need a Linux answer. Not built now
(CONTRIBUTING.md: Windows first); recorded so the `platform` seams stay general enough for both forms.

**Both forms (appliance and ordinary program):**
- **Finding apps:** the Windows scan reads Start-menu shortcuts and Store apps. On Linux it reads
  `.desktop` files (XDG data dirs, including Flatpak's and Snap's exports), honouring `NoDisplay`, `Hidden`
  and `OnlyShowIn`, and launches through the entry's `Exec` (or `flatpak run` / `gtk-launch`). Icons come
  from the icon theme. Steam games appear as Steam's own `.desktop` entries.
- **Fonts for every script:** `platform::script_fonts()` lists Windows fonts per script; on Linux it asks
  fontconfig (`fc-match :lang=<code>`) and reports `MISSING: a font for <script>` with the package
  (for example `fonts-noto-cjk`).
- **Now playing:** MPRIS over D-Bus (already noted above); album art arrives as a `file://` or `https://`
  URL rather than a stream.
- **Memory:** the Segment Heap work is Windows only. On Linux the same question is answered with
  `malloc_trim` after big screens close, or mimalloc for both platforms, measured on the Wyse.
- **Update signature:** the same minisign key and `tenfoot-update.json` format serve both, so one release
  can carry Windows and Linux files.

**The ordinary program on someone's Linux desktop:**
- **Packaging and updates:** Flatpak (Flathub) as the main route, which updates itself through the
  person's software centre, and an AppImage for people without Flatpak, using the built-in updater with
  the same signature check. A `.deb` only if asked for. The Flatpak sandbox needs permissions to start
  other programs (`flatpak-spawn --host`) and to read the input devices for the Home key; check whether
  Flathub accepts that, or ship the AppImage as the full-featured build.
- **Autolaunch:** an XDG autostart entry (`~/.config/autostart/tenfoot.desktop`), off by default and
  switched in Settings, never by the installer.
- **Never take over the session:** no shell replacement, no compositor change.

**The appliance (Tenfoot as the whole system):**
- **Updates:** apt from Tenfoot's own repository with a snapshot first (already noted above); the
  Windows updater is not used. The repository's signing key is separate from the minisign key.
- **Image builds** run on the build laptop or CI, never on the Wyse; the image must fit the Wyse's small
  drive with room for snapshots.
- **First-run setup** gains the steps Windows doesn't need: Wi-Fi from the remote (NetworkManager),
  time zone, Bluetooth remotes and controllers (BlueZ pairing on the TV), and the driver and video
  self-test above.
- **Licence:** the "embedded" question for Slint (noted above) must be settled before the first public
  image.

## Problem reports and crash reporting (owner, 8 December 2026)

People need a way to send the owner what went wrong, without hunting for hidden folders, and without
popping up anything that would worry an older viewer.

**Make a problem report** (Settings → Help, remote only):
- Bundles `logs\launcherd.log` (+ `.old`), `logs\tenfoot.log`, the daemon's last 500 events, the Tenfoot and
  Windows versions, the hardware summary and the settings, **with private details removed**: Windows
  username in paths, Wi-Fi and other passwords, the weather town and coordinates, browser profile contents
  (never included).
- Shows a plain list of what is inside before saving. Saves one small zip to the Desktop, or to a USB stick
  if one is plugged in. Shows a short link and a QR code to open a GitHub issue where the zip is attached.
- Nothing is ever uploaded by Tenfoot; sending is always the person's choice (no server to run).

**After a crash: quiet, never a pop-up:**
- Only Tenfoot's own crashes count: a panic record, or the daemon seeing the screen die. A power cut, a
  Windows crash or a forced shutdown leaves no panic record and is ignored, so nothing appears after them.
- On the next start, Tenfoot makes the report automatically in the background and keeps the latest one.
- The home screen shows one small, calm line for that session only: "Tenfoot closed unexpectedly last time.
  A report is ready in Settings → Help." It never takes the focus, never blocks anything, and disappears
  on its own. The same crash is never mentioned twice.
- Setting "Tell me after a crash": on (the quiet line) or off.

**When it keeps crashing** (Settings can't be reached):
- After three failures in a row the daemon already starts the safe theme; that screen gains "Make a problem
  report" as a focusable button.
- The automatic report is already saved, so it exists even if no screen works at all.
- Outside the TV screen: a Start-menu entry "Tenfoot problem report" (added by the installer) and
  `launcherctl report`, both making the same zip on the Desktop.

**README section "If something goes wrong":** where the files are (`%APPDATA%\tv-launcher\logs\`, the
reports folder), what each stores and what is never stored, how to make a report from the Start menu or
the command line when the TV screen won't work, and where to send it. Linux paths added when Linux ships.

## Live wallpapers (owner, 8 December 2026)

The owner wants moving wallpapers later, for example rain falling on the "Rainy Window" design
(`tenfoot-design/stitch-later/08-*`, outside the repository). Constraints from §6.4 and the Wyse:
- **Optional, off by default, and off in Lite mode.** The static picture is always the fallback.
  *Exception (owner, 26 December 2026, for 0.4.0):* Rainy Window's falling rain is on by default. The windows' glow changes by at
  most 7 % either way, less than once a second, each on a spot 6 % of the screen's width: far below the three flashes a second that can harm.
  An Off chosen before 0.4.0 was never written to config.json (it was the default), so those people see the rain once
  and switch it off again; from 0.4.0 on, Off is stored. The same goes for theme codes made before.
- **Cheap by construction:** a few pre-drawn sprite layers (rain streaks, drifting light) moved with
  transform and opacity only, at a low frame rate, or a short seamless loop decoded by the GPU only where
  the self-test says hardware decoding works. No shaders, no blur, no particle systems.
- **Nothing runs when nobody is watching:** paused while an app is open, while the screen saver or
  display sleep is on, and after a few minutes without input (rule: nothing runs when nothing changes).
- **Measured on the Wyse first:** idle CPU and memory with the live wallpaper on must stay within the
  home screen's budget; otherwise the feature ships as "for stronger PCs" in Settings.
- Wallpaper packs carry their own licence file; only art Tenfoot may ship.
- **Fireplace (owner, 9 December):** a second idea for a moving wallpaper, fitting the Living Room.
  Cheapest form: a still painted fireplace with two or three flame layers that flicker by opacity and
  a soft glow that breathes; or a short seamless video loop where hardware decoding works. Same rules
  as above (optional, paused in apps and when idle, measured on the Wyse).
- **Music by the fire (brother, 9 December: an embedded YouTube / YouTube Music player on home, with a
  fire behind it, "a screen everyone would want to stay on").** Not an embedded player: Tenfoot has no
  web engine inside (rule 2, and the reason it is a tenth of WebView2's memory). The same experience from
  parts that exist or are planned: (1) **keep YouTube Music playing in the background** after Home
  (the per-app "keep open" setting; `keepOpen` is in the app format, the daemon side is not built, and
  Home closes apps today); (2) the **now-playing card** on home (built; Settings → "Show what's
  playing") with title, artwork and play/pause; (3) the **fireplace** wallpaper. Together: an ambient
  home that plays music. Build (1) first: it is the missing piece.
- **A visualizer as the home background (owner, 17 December 2026).** Any home screen can use a music
  visualizer (Dream, Canyon, later ones) as its background, chosen in Settings next to the picture. Same
  rules as above: optional, off by default, off in Lite mode, the theme's picture when nothing plays,
  paused while an app is in front and after a few minutes without input; measured on the Wyse first.
  Depends on Dream being in the app and Canyon being as smooth as Dream.
  A stress test comes with it (owner): keys pressed fast, the background switched on and off, apps and the
  visualizer opened and closed quickly; no crash, no frozen or torn picture, no picture left running behind an app.
- **A screensaver (owner, 17 December 2026).** Settings → Screensaver: Off (the default), or a bouncing logo:
  the Tenfoot logo on a flat rectangle, on black, bouncing at a slant and changing to the next flat color on
  every wall, as DVD players did (about one screen width in six seconds). Our own logo and colors only, never
  the DVD logo. It starts after some minutes on Home without a key, any key ends it and does nothing else, and
  it never starts while an app is in front. More screensavers can come later in updates.
  A second choice (owner, 26 December 2026): Bunchie, a dog's face in the cat's place, for 0.4.0. The logo stays the first choice.
- **One moving-background layer (owner, 17 December 2026).** Behind every home screen: Picture (the default),
  Rain (Rainy Window), a visualizer, or a meme live wallpaper. One code path and the same rules and stress test
  for all of them. The first meme wallpaper: **Vibing cat**, our cat logo in Deal With It glasses bobbing its
  head to what plays (the visualizer's beat), a slow bob when nothing plays. Our own flat art only.

## Sharing themes from GitHub and editing them by hand (owner, 8 December 2026)

The owner wants people to share themes the way they share code: someone posts a theme (code, pack or
shell pack) in a GitHub repository, and anyone can paste or import it and then adjust parts of it by hand.
Already built: `TVL2-` theme codes (copy, paste, save to and load from `<config>/theme-codes`), the colour
editor with live preview, the theme pack zip format (`theme::pack`), and shell packs (`.slint` layouts loaded
at run time, safety-scanned) behind the `shell-packs` build feature (spike 0.14). Still to do:
- **Import from a link:** paste a GitHub repository, release or raw link (or scan a QR code shown on a
  phone); Tenfoot downloads the code or pack over HTTPS, shows what it changes and who made it, and
  applies it only after OK. Same strict checks as a pasted code; size limits; never runs anything.
- **Edit by hand:** an advanced view listing every skin value (colours, fonts, sizes, radius, wallpaper,
  shell settings) with live preview, plus "open the theme folder" for editing `skin.json` on a PC; a
  broken edit falls back to safe theme mode, never a broken screen.
- **CSS:** kept, as a safe subset. A pack may carry `pack.css` (`launcher/slint/src/style.rs`): named parts
  only (tiles, dock, header, clock, weather card, chips), colours, gradients, borders, radius, bundled
  fonts, sizes, padding, gap, opacity and prepared-picture shadows; never layout and never the focus ring.
  The old web UI's free-form `theme.css` does not apply to the Slint build. Still to do: an editor for
  it and a part list wide enough for every shell (today it covers Living Room's parts).
- **Shell packs for everyone:** turn the feature on by default once its scan is complete (bounded `for`
  counts), and add a Settings screen to install, switch and remove packs.
- **Docs for theme authors** in the repository: the skin fields, the code format, the pack layout and an
  example theme repository people can copy.

## Linux research answers (9 December 2026)

Full report, package sizes and untested config sketches: `docs/research/linux-2026-12/`. What it changes
(supersedes the Flatpak line in "Linux: gaps found after the December work"):
- **Desktop program (A): AppImage first, plus a `.deb`.** Flathub only later, as a reduced build: its
  policy rejects host-dependent apps case by case, and the sandbox blocks starting host programs and a
  global Home key (no Global Shortcuts portal on wlroots desktops). Reading a remote that acts as a
  keyboard needs the `input` group or a per-device udev rule on any form; the installer offers the
  narrower udev rule.
- **Licence:** the appliance image (B) is released under **GPLv3** (Slint's Royalty-free 2.0 excludes
  embedded systems, and an image that boots into Tenfoot looks like one). *Settled 9 December 2026:* the
  whole project moved to GPL-3.0-or-later (docs/decisions.md), so the desktop program and the image both
  use Slint under GPLv3.
- **Compositor:** labwc built from a current release (0.20.x; Debian's 0.8.3 lacks `overrideInhibition`
  and `ToggleShowDesktop`, so a full-screen game could block Home). Openbox stays the X11 fallback.
  **cage is dropped** (one visible app only). gamescope only as an optional per-game wrapper on newer
  GPUs (it needs Vulkan, which the Wyse's radeon driver lacks). Tenfoot needs a `--toggle` switch that a
  second start sends to the running copy.
- **Image builder:** debos, with packages pinned to a dated Debian snapshot; mkosi as the alternative;
  not live-build. grub-btrfs is vendored (a version after CVE-2026-25828) with `inotify-tools`.
- **Wyse GPU (HD 8330E):** ship the default `radeon` driver on Debian's 6.12 kernel; test `amdgpu` with
  the backports kernel before moving (check HDMI audio). **Hardware video decoding is H.264 only** (no
  VP9, AV1 or HEVC), so on the Wyse the browsers must be steered to H.264 streams, as on Windows.
- **App discovery:** implement the Desktop Entry Specification (XDG data dirs, plus snapd's export
  folder; `Hidden`, `NoDisplay`, `TryExec`, `OnlyShowIn`/`NotShowIn` against a `Tenfoot` desktop name;
  hide `Terminal=true`), launch by parsing `Exec`, tested against `gio launch`.
- **Base:** Debian 13 kept. Backports kernel and Mesa become a **per-machine choice at first run**
  (recent hardware), not the default. Firmware: the 17-package default (about 492 MiB installed), not all
  23 (1113 MiB); a no-Wi-Fi image for the Wyse ships the 10-package set (about 188 MiB). DKMS drivers are
  optional only (Realtek USB Wi-Fi no longer needs them on 6.12). HDMI-CEC packages ship by default.
  Controllers work with the stock kernel; xpadneo and xone are optional builds. NVIDIA: nouveau by
  default, the proprietary driver offered on the driver screen. Convertibles: a small helper for
  auto-rotation (`iio-sensor-proxy` plus `wlr-randr`).
- **Next steps from the report:** licence statement; labwc 0.20.x Home-key test against a full-screen
  game; on the Wyse with the stock kernel: HDMI audio, `vainfo` H.264, Steam or a browser opening a second
  window; a debos recipe; an AppImage tested on GNOME and a wlroots desktop.

## Lessons from a Linux install on an old thin client (10 December 2026)

A tester put SpiralLinux 12 on an older UEFI-only thin client (Phoenix SecureCore Tiano, 2012 firmware).
What it taught the Tenfoot OS image and installer:

- **Never rely on the firmware's boot list.** Graphical installers failed at "install GRUB" because the
  firmware would not take a new NVRAM boot entry, however the disk was partitioned. The image installs
  GRUB to the removable fallback path (`EFI/BOOT/BOOTX64.EFI`) with no NVRAM write
  (`grub-install --force-extra-removable --no-nvram`), and presets debconf
  (`grub2/force_efi_extra_removable=true`, `grub2/update_nvram=false`) so every later GRUB update keeps
  the fallback copy current. Adding a boot entry is a bonus, never a requirement.
- **Check the EFI partition is really mounted.** A hand-made install had the wrong ID for `/boot/efi` in
  `fstab` (`nofail` hid it), so the boot files were never updated and a major upgrade could have left the
  machine unable to start. The self-test checks that `/boot/efi` is mounted and that the fallback loader
  matches the installed GRUB, and says so in plain words if not.
- **Some firmware will not start some USB sticks** even in UEFI mode, while the same stick starts on a
  newer machine. Document "install on another PC and move the drive" as a supported route; the image
  must then start on the new machine without changes (fallback path, no machine-specific IDs).
- **Sound over DVI does not exist.** "No sound" on that machine was a DVI monitor. When the only screen is
  on DVI or VGA, the sound screen says so ("This screen's cable carries no sound: use the headphone
  socket, or an HDMI or DisplayPort cable") instead of showing an empty device list.
- **A bare window manager is hard to use.** Plain Fluxbox (right-click menus, no taskbar) confused an
  experienced user. The optional desktop must arrive configured (taskbar, app menu), which counts for
  XFCE in the XFCE-versus-Openbox comparison.
- **Remote help needs almost no typing.** Pairing the machine with remote access took one typed line and
  a QR code, but the terminal's QR code drawn in `#` characters was hard to scan, and the tester used a
  tiny handheld keyboard. Tenfoot's remote help (Phase 2) shows a real QR code on screen and needs no
  typed key.
- Already in the plan and confirmed: Debian 12 has no labwc (Debian 13 base); a btrfs root with zstd and
  zram made 4 GB and a 16 GB drive comfortable.
- **labwc out of the box is bare too.** With no config its menu has only "Reconfigure" and "Exit", and
  nothing starts a panel or wallpaper. The image ships a configured labwc (see next section).

## Tenfoot OS desktop: lighter than LXQt (owner, 11 December 2026)

The desktop on Tenfoot OS is the second mode (the TV mode is Tenfoot itself), so it should cost little
and still arrive usable: a taskbar, an app menu, a tray, a clock, power choices. Not a full LXQt or XFCE;
those stay an optional install. Proposal, tried first on a tester's thin client (needs device test):

- **labwc**, configured: a desktop right-click menu, keys for search, terminal, files, browser and power,
  volume keys, screenshots.
- **Waybar** (in Debian) for the taskbar, tray, clock, volume and network, about 30–50 MB, idle when
  nothing changes.
- **fuzzel** (in Debian, a few MB, runs only while open) as the app search on the Super key and an
  "Apps" button.
- **A categorized app menu with no program running:** a small generator we ship builds labwc's menu
  (Internet, Media, Games, System…) from the installed `.desktop` files, so the start menu costs nothing
  while it is closed.
- Checked in Debian 13 (11 December 2026): fuzzel, Waybar, yambar, xfce4-panel 4.20 and lxqt-panel 2.1
  are packaged; **sfwbar, nwg-menu and Ironbar are not** (we would build and update them ourselves).
  sfwbar (GPL-3.0, C) is the fallback if one program with a start menu, taskbar and tray beats two;
  Ironbar if we want that look and accept packaging it. yambar is lighter still but has no taskbar.
- Things to measure on the low-end test machine: memory and CPU at idle for the whole desktop against
  LXQt.
- **Start menu for the trial (owner: plain is fine, least memory, 11 December 2026): categories in
  fuzzel.** First tried jgmenu (a nicer look, but an X11 program: 26 MB while open plus Xwayland 68 MB,
  which stays running). Replaced the same day by a small script: the Start button and Super key open
  fuzzel with favourites, the app categories (read by jgmenu's own app reader, which needs no X11),
  "Search all apps" and power choices; picking a category lists its apps. Always up to date, nothing
  to regenerate. Off-screen numbers on the thin client: fuzzel 20 MB **only while open**, no Xwayland,
  Waybar 47 MB, labwc 37 MB, swaybg 9 MB. For Tenfoot OS the script would read `.desktop` files itself
  instead of borrowing jgmenu's reader.
- **The tester's verdict (11 December 2026): "looks great".** Only wish: a volume slider. Added
  Waybar's `pulseaudio/slider` next to the volume figure the same day.
- **Proposal (owner, 11 December 2026): this light desktop *is* Tenfoot OS's desktop, one button away.**
  Replaces the XFCE-versus-Openbox comparison above if confirmed after the trial. How it would work:
  - **One labwc session for both.** Tenfoot runs full screen on labwc; "Go to the desktop" in Tenfoot
    (and a key combination) hides Tenfoot and shows the desktop; the Start menu, a panel button and the
    same key bring Tenfoot back. No log-out, no second session, a second or less to switch.
  - **The desktop costs nothing while Tenfoot is in front:** the daemon starts the panel and wallpaper
    when the desktop is shown and stops them when Tenfoot comes back (about 55 MB freed; the switch
    takes about a second). Programs the person opened on the desktop keep running. Only the daemon does
    this (rule 1). A setting can keep them running instead, for an instant switch.
  - Needs a current labwc (see Compositor: Debian's 0.8.3 lacks `ToggleShowDesktop`, which the trial hit).
  - **X11 backup: Fluxbox instead of Openbox** (owner's suggestion). The fallback desktop on old GPUs
    where Wayland misbehaves. Fluxbox has its own taskbar, clock and tray, so it needs no tint2 (Openbox
    does); jgmenu, an X11 program, is its start menu with no Xwayland cost. Arrives configured (the
    lesson above). Tenfoot runs on it too, as the X11 kiosk. About 30 MB of disk with Xorg.
- **Decided for later: our own start menu in Rust, Wayland-only (owner, 11 December 2026: "let's make
  our own for the future").** jgmenu is the latest
  release (4.5) but stays an X11 program; porting it (C, built on Xlib) would mean owning a fork, so no.
  A small menu of our own is a reasonable project instead: a layer-shell popup (smithay-client-toolkit),
  drawn in software, reading `.desktop` files and the icon theme (freedesktop crates), running only
  while open. Aims: well under jgmenu plus Xwayland in memory, opens instantly on the low-end test
  machine, Tenfoot's look, and **works with the remote and controller** like the rest of Tenfoot (no
  other menu does). Scope it to the menu only; keep Waybar for the panel (a tray, taskbar, volume and
  network of our own is where the work and the breakage would be). Stable ground: xdg-shell,
  wlr-layer-shell and the desktop-entry spec change rarely, Cargo.lock pins the crates, and Debian stable
  holds still for two years; the main upkeep is a rebuild and check at each Debian release. Test on the
  low-end machine and a newer one.

## Renaming apps and rows (owner, 9 December 2026)

Not in v0.1.2. Planned for the Saturday 12 December build: a "Rename" choice on a tile and a row,
typed with Tenfoot's own on-screen keyboard, as the first piece of the Projectivy-style row and app
management (move, rename, hide, remove). Custom icons already exist (Icons screen).

## Who Tenfoot is for, and games (owner, 9 December 2026)

- **Any machine, low or high powered.** Tenfoot is not built for the Wyse. The Wyse 5020 is the low-end
  test machine: if it runs well there, it runs well almost anywhere. The same Tenfoot is meant for old
  e-waste PCs and thin clients, and for gaming desktops under a TV. Public text says "the low-power test
  machine", never "built for the Wyse". No Wyse-only paths, sizes or names in the product.
- **Later: better game integration.** Ideas to weigh, not yet planned:
  - RetroArch (cores and playlists as tiles);
  - native PC games: Steam, GOG, Epic and others found and shown as tiles;
  - working with a game launcher such as Playnite (Windows) or Heroic (Linux, and Windows), or Tenfoot
    becoming its own game library.

  The choice between using an existing launcher and building our own is open. It needs research first:
  each launcher's library format and API, how it launches games, and licences.
- **Two ways to get Tenfoot on Linux.** (1) Install the Tenfoot app on any existing Linux
  (Debian, Ubuntu, Fedora, Arch, Raspberry Pi OS and others): AppImage and `.deb` first, then Flathub,
  as the research decided. (2) The Tenfoot OS image, a ready-made Debian system for a machine used only as
  a TV box. The app is the same in both; the OS is one way in, not the only one. So the app must not
  depend on anything only the Tenfoot OS provides (labwc, its config, its services). When those are
  missing, it works within the person's own desktop, as it does on Windows.
- **Linux runs on a Raspberry Pi too.** The Linux version (the app and the Debian-based Tenfoot OS) is
  meant for low-power PCs, gaming desktops **and the Raspberry Pi (ARM64)**. So Linux code must not assume
  x86-64: build and test for ARM64 as well (no x86-only dependencies, AVX or similar), and the image
  builder needs a Pi image alongside the PC one.
- **A reference for games: Sofa** (github.com/AGregDev/sofa, MIT, Rust, Windows and Linux; seen
  9 December 2026, about two weeks old). It is a controller-first console home for gaming PCs. MIT is
  compatible with our MIT/Apache-2.0, so code may be reused if its copyright and licence notice are
  kept. Worth reading when the games work starts:
  - `crates/vdf`: a small parser for Valve's `.vdf`/`.acf` files (Steam's library folders and app
    manifests), tested on 172 recorded cases;
  - `crates/steam`: turning off Steam's "Guide button focuses Steam" in each account's `localconfig.vdf`.
    For us this would be opt-in and done by the daemon only, after asking;
  - ideas: Steam art and play time on tiles, switching to a game that is already running, a quick menu
    (sound output, volume, sleep timer), the Linux AppImage that installs per user.
  Take the parts and ideas, not its look.
- **Another reference: MPC-HC TV** (github.com/fshometheater/mpc-hc-tv, GPL-3.0, C++; seen 9 December
  2026). A media player with a remote-friendly overlay, not a launcher: something Tenfoot could offer as
  a tile for local video files. GPL, so ideas only, no code in the app (the GPLv3 OS image may ship it
  as its own program). Ideas: a control bar driven by arrows, OK and Back; subtitle and audio track
  lists with language and flags; "Ends at" time; smooth seeking.
- **Another reference: CouchHUD** (github.com/kewe87/CouchHUD, C# and WebView2, Windows; seen 9 December
  2026). A controller-first console library for gaming PCs. **Licence: PolyForm Noncommercial, which is
  not open source and not compatible with ours: ideas only, never its code or art.** Ideas:
  - one game library from Steam, Epic, GOG, Ubisoft Connect and Xbox/Game Pass, with art for non-Steam
    games;
  - a Guide-button menu over any game: volume per app, audio output, Bluetooth, power; hold to go back;
  - the phone as a remote;
  - an "app or shell" choice in setup (shell = instead of the desktop, with a service doing admin work);
  - parental controls; skins and plugins from a signed catalogue;
  - checksums plus a signature for every release download, explained in the README.
- **Another reference: Efxlve Launcher** (github.com/efxlve/efxlve_launcher, GPL-3.0, Rust with Tauri
  and TypeScript; Windows, Linux, macOS; seen 9 December 2026). A full game launcher: Epic, GOG,
  Amazon, itch.io, Steam, Xbox, EA, Ubisoft, Battle.net and Riot in one library, with downloads, cloud
  saves, achievements, an in-game overlay and a couch mode. It is the kind of launcher Tenfoot could
  **work with** rather than rebuild: offer it (or Playnite, Heroic) as a tile, and later show its games
  if it offers a way to list and start them (no deep links or CLI found on a first look). GPL, so no code
  in the app. It uses `legendary` (Epic) and `gogdl` (GOG), both GPL command-line tools, the same ones
  Heroic uses: a sign of how much work a store library is.
- **Another reference: Cornerplay** (github.com/raulgbh-ctrl/cornerplay, MIT, Python and Qt/QML; Linux
  first, Windows too; seen 9 December 2026). A game library for Steam, Epic, GOG, Amazon, Battle.net,
  Xbox/Game Pass and Humble, with a SteamOS-style TV mode and Proton set up automatically on Linux.
  MIT, so its store code could be ported to Rust with its notice kept, but it is Python on top of
  `legendary`, `gogdl` and `nile` (all GPL tools run as separate programs). Like Efxlve, the case for
  working with a launcher rather than rebuilding store sign-ins. Ideas: an installer that lists what the
  PC still needs and asks once; "the game you played last" up front; Proton chosen for each game.
- **Closest projects found on GitHub (search, 9 December 2026).** None is the same as Tenfoot. Those
  worth watching:
  - **Flex Launcher** (complexlogic/flex-launcher, C, Unlicense, about 560 stars): an established,
    lightweight HTPC launcher for Windows and Linux, configured by a file. It is the closest older
    project. Public domain, so anything may be reused.
  - **Strange Media** (dirkstrange/pilauncher, GPL-3.0): turns a Raspberry Pi into a streaming box with
    one Chromium kiosk window per service, each with its own profile and login, the same approach as
    ours. It also adds Android apps through Waydroid, an idea for the Tenfoot OS.
  - **TV Launcher** (Darkvinx88/TvLauncher, Python, MIT, about 94 stars): Windows and Linux. Ideas: a
    gamepad mouse mode with an on-screen keyboard for apps with no TV interface; art from SteamGridDB.
  - **SOFA King** (hylianux/sofa-king, GPL-3.0, Linux): streaming, Jellyfin/Plex and live TV, with
    search across services and "where is this streaming".
  - **Omarchy TV** (joetheshmoe/omarchy-tv, MIT, Linux, only on Omarchy): each app in its own container,
    so Close really closes it; a phone remote; voice.
  - Smaller: webTV (a web page as a launcher), Couch Launcher by lcorb10 (Electron, Chrome with an
    injected keyboard), Canapey (Rust and Tauri).
  - Android TV, webOS and Tizen have many ad-free launchers (Projectivy's space), but none for PCs.
- **A Games switch (a tester's idea, 11 December 2026; later, "version 3").** Tenfoot starts as Media
  only. A switch in Settings ("Games: on/off") turns it into both: a Games library and row, games first on
  home if the person wants, with box art and short descriptions. Off means nothing about games runs,
  so a low-power PC pays nothing for it. How to keep it light when it is on:
  - art and descriptions are fetched **once**, in the background when nothing else is happening, sized
    for the screen and kept on disk; home never waits for them;
  - use official sources, never scraping web pages (pages change, and their terms often forbid it);
  - **sources that need no key come first**: Steam's own local art cache and public store art, the
    metadata Playnite (Windows) or Heroic have already downloaded, RetroArch's libretro thumbnails;
  - sources that need a free personal key (SteamGridDB for art, IGDB through a Twitch developer account
    for descriptions, TMDB for films and shows) are an optional "Add a key for more pictures" step. An
    open-source app can't ship a key of its own (anyone could copy it), so the person's own key is
    stored locally, and each source's attribution rules are followed;
  - ties in with the game launcher integration above (Steam, Epic through Heroic/Playnite, emulators and
    RetroArch).

## Using the Windows desktop alongside Tenfoot (owner, 9 December 2026)

The owner's brother switched (Alt+Tab) to another program on the desktop, and Tenfoot kept coming
back. This is watchdog rule 2: at home, a window in front of Tenfoot is pushed back three times
(about 1.5 s), then sent a polite close (WM_CLOSE). During an app, rule 3 minimises any other window
after 2 s, and closes it if it returns. There is no shortcut out today: `exitToDesktop` exists in the
protocol, but no screen sends it. Only Task Manager (Ctrl+Alt+Delete) is left alone.

Asked for: a choice, in Setup and in Settings, between
- **TV box:** today's behaviour; Tenfoot stays in front (what the owner first wanted);
- **Shared PC:** switching to another window is allowed. Tenfoot never closes or minimises a window it
  did not start, and Home (or the Tenfoot window) brings it back.

Plus a **"Go to the desktop"** choice that works in both modes: Tenfoot steps aside until Home is
pressed. Never closing other programs in Shared PC mode also removes the risk of closing someone's
work. The default for new installs is to be decided (Shared PC is the safer guess for a family PC).

## Finding a program without typing its path (owner, 9 December 2026)

Add an app > Program asks for a typed path to an `.exe`, `.lnk` or `.url`. The owner asks for a
**Browse** button beside it. There is no file browser inside Tenfoot yet (the remote-friendly one is
Phase 2, with USB files and mpv). Proposal: first, Browse opens the standard Windows "Open" dialog
(mouse and keyboard; it belongs to Tenfoot's own process, so the watchdog leaves it alone), filtered
to programs and shortcuts, starting in Program Files. Later, Tenfoot's own remote-friendly file browser
replaces it when Phase 2 builds one. "Apps found on the PC" already lists installed programs, so
Browse is for the ones it misses.

**Owner's decisions (9 December 2026), for v0.1.3 today:** the setup fix, the TV box / Shared PC
choice (**Shared PC is the default** for new installs; existing installs are asked once), "Go to the
desktop", and Browse all ship in 0.1.3. Also: **a "back to Tenfoot" key that the person chooses**
(any key or combination, set in Settings, Buttons screen), which works from anywhere in both modes,
including from the desktop in Shared PC mode.

**Change (owner, later on 9 December):** to save usage, 0.1.3 ships only the setup fix and "Go to the
desktop". Everything else moves to Saturday (below).

## Saturday 12 December build: the list (owner: "please please please")

Must fix, from the brother's first days with 0.1.2:
1. **TV box / Shared PC choice** in Setup and Settings, Shared PC the default; existing installs asked
   once. In Shared PC mode the watchdog never closes or minimises a window Tenfoot did not start
   (rules 2 and 3), so Alt+Tab to the desktop works and nobody's work is closed.
2. **A "back to Tenfoot" key the person chooses** (any key or combination), set on the Buttons screen,
   working from anywhere in both modes, the desktop included.
   **The owner's wish for the brother (later on 9 December):** keep Tenfoot and the open app in front
   (refocus them as TV box does), **and** still reach the desktop on purpose: Alt+Tab or the chosen key
   pauses the keeping-in-front until Home (or the key again) brings Tenfoot back. So TV box mode gets
   this "pause" built in; it is not either/or.
   **Brother (9 December): a key combination for the desktop.** Give "go to the desktop" its own
   combination by default (for example Ctrl+Alt+D; Win+D is taken by Tenfoot's Home hook while it is in
   front), changeable on the Buttons screen with the back-to-Tenfoot key.
3. **Go to the desktop without quitting:** in 0.1.3 it closes Tenfoot (reopen from the Start menu); on
   Saturday it steps aside instead, and Home or the chosen key brings it back.
4. **Browse** beside the program path in Add an app (the Windows Open window, programs and shortcuts).

Planned before:
5. **Renaming apps and rows** from the remote (the first piece of Projectivy-style management).
   **Brother: "too bad the launcher couldn't download icons".** It already does for websites (the site's
   own icon) and programs (the icon in the .exe). Idea for later: "Find a picture online" in Icons, a
   search in a free icon or logo source with licences that allow it, picked with the remote.
6. **Choose the picture while adding** (owner, 9 December): custom tile pictures already exist in
   Settings → Icons (our pictures, a photo from a folder or USB stick with crop and fit, a program's own
   icon, tile colour, reset). Offer the same choice as a last step of Add an app, so nobody has to find
   the Icons screen afterwards. Icons' on-TV folder browser could also serve as the remote-friendly
   Browse in item 4, beside the Windows Open window.
7. **Removing an app from home** (owner, 9 December: "how do you delete apps from the main screen").
   No screen offers it yet, though the daemon already handles `DeleteApp` (deletes the app file and takes
   it out of every row). Add "Remove from home" with a confirm step; build it with renaming (item 5) as
   one tile menu. Until then: delete `%APPDATA%\tv-launcher\apps\<id>.json` and restart Tenfoot.
8. **Esc as a way home** (owner, 9 December: not everyone has a Home button). Plain Esc must stay with the
   app (leaving fullscreen video, a game's menu, closing a site's dialog), so: **holding Esc for about a
   second** goes back to Tenfoot, on by default and switchable on the Buttons screen, alongside the
   chosen key of item 2. A gamepad gets the same: holding Back/View.
9. **A site's rows broke in its tile** (owner, 9 December): in the person's own Brave the site showed
   full rows of posters; in its tile (Brave `--app`, `--start-fullscreen`, new profile) each row showed one
   poster at a time. Zoom (Ctrl+minus) only resized the posters, so it is not the page width. Suspects,
   to test with the owner: (a) the row's carousel script measured the window before it went fullscreen
   (F5 in the tile would fix it); (b) Shields in the new profile blocks a script the rows need. If (a):
   start the browser at full screen size instead of resizing after. If (b): explain per-tile Shields.
10. **Your own picture as the background** (owner, 9 December: "does it have custom background yet").
    Not yet: each home screen comes with its own wallpaper and Themes changes only colours. The look
    format already takes a `user:` wallpaper (checked, kept out of theme codes), but no screen picks one.
    Add "Use my own picture" to the Wallpaper tile / Themes, reusing Icons' folder-and-USB browser and
    its fit/fill preview, with the automatic accent and the contrast floor applied over the picture.
    **The file browser, one for all (owner, 9 December):** Browse (item 4), the tile picture (item 6) and
    the background (item 10) use one shared file browser, the same on every home screen ("keep the coding
    easy and flat"). It takes its colours from the current theme and the colour picker, like the Settings
    screens, so it fits any look without per-shell code. Built from Icons' existing folder-and-USB browser,
    moved into `core/`. Maybe a layout choice: a stacked list (names, easiest to read) or a horizontal
    grid (big previews, good for pictures).
    **More themes (owner, 9 December: "and some more themes probably too").** The owner's own designs
    come first; they are kept outside the repository in `tenfoot-design/` (see its `RESUME.md`):
    - next in the owner's order after Lavender: **Guide** (`owner-images/12`, the mock
      `mock9/12-guide.html#open`; not `12-guide-cut.html`) and **Split** (`owner-images/11`,
      `mock9/11-split.html`);
    - the Stitch designs in `stitch-later/` (Pop Sticker, Room Home, Room Cinema, Discover Rail, What's On
      The Box, Cinematic Dusk, Rainy Window; its README lists what each needs, such as photos from the
      Stitch zip or artwork we may ship);
    - "Side A" in `study/`.
    Each is built 1:1 as an extra home screen (preserve the owner's design; report every difference).
    Cheap fill-ins: ready-made colour sets per home screen (built-in theme codes, contrast-checked).
    Big & Clear, Reactor, Meadow and Marquee are in git history if one should come back.
    **Apps at the bottom (owner, 9 December: "move the app bar to the bottom of the screen").** Today
    Living Room and One row put the first row about 40 % down (the skin's `dock-top-rem`, 26 rem) with
    the next row peeking in below. Proposal: a per-home-screen setting "Where the apps sit: middle /
    bottom". Bottom: the focused row rests on the bottom safe edge, the wallpaper and header get the rest,
    Up and Down swap rows in place (no peeking row, or a row-name hint). Rainy Window's dock already works
    this way. Owner to say which home screen(s) and how more rows should behave.
    **Owner's answer (same evening):** rows of **8 apps** (tiles a little smaller than today's 5 across),
    sitting at the bottom, with the **next rows stacked above** (not swapped in place), so little
    scrolling is needed. Make "apps per row" a setting (5 to 8) and keep text and focus-ring sizes
    within the accessibility rules at 8.
    *Built on slint-rebuild, 11 December 2026, for the Living Room and One row as two Themes settings
    ("Where the apps sit", "Apps per row"); the defaults keep today's look (see STATUS). Rows higher
    than the line under the header are cut there until the focus reaches them, so the clock stays.*
    **Rows your way, like Projectivy (owner: "didn't we talk about adding/removing rows as we please").**
    *Built on slint-rebuild, 11 December 2026, in the tile menu (see STATUS); no separate "Manage rows"
    screen yet.* Planned since 7 December: the Living Room's "Add a row" tile still says "This is not built
    yet", and rows come only from Setup. The daemon already saves rows (`SaveRows`). Build as one "Manage
    rows" screen plus a tile menu: add a row (name typed on the on-screen keyboard), rename, remove (its
    apps are not deleted; they can be put in another row), move a row up or down, and move an app to another row or along its row.
    Item 5 (rename) and item 7 (remove an app) become part of it.
    **Order by use (owner, 9 December):** *Built on slint-rebuild, 11 December 2026 (see STATUS); the
    "Recently used" row is not.* Besides moving apps by hand, a per-row choice "Order: my own /
    most used", and maybe an automatic "Recently used" row. The daemon already sees every launch, so it
    counts them in the config folder (never sent anywhere). Most used re-sorts only when home opens, never
    while the person is moving through a row, so tiles don't jump under the focus.
    **Install Brave from Tenfoot (brother, 9 December: "so it could run right from the app, people
    wouldn't have to do anything, no configuring hardly").** Half built: Setup's "What this computer has"
    step installs Brave or Chrome (`Install-Browser.ps1`, signature checked) but only offers it when *no*
    browser is found, and every Windows has Edge, so it never shows. Offer "Install Brave (blocks ads,
    recommended)" whenever Brave is missing, in Setup and in Settings, and make website tiles use Brave
    once it is there. **Also found:** that step's driver help names the Wyse's AMD Radeon HD 8330E,
    against the any-PC rule; say "your graphics driver" and name the PC's own adapter if one is read.
11. **Weather: say why it's missing** (owner, 9 December: the brother saw "The weather will show here
    once the TV is online" while online, and wondered about location permission). Tenfoot uses no
    Windows location: the weather comes from the town chosen in Setup or Settings → General. Home shows
    that one sentence for both "no town chosen" and "the service could not be reached", and a failed
    request is silent. Split it: no town → "Choose your town in Settings to see the weather here" as a
    button that opens Settings → General → Weather; a failed request → a plain reason in Settings'
    weather status (and the log).
    Also (brother, same day): the Home screen widgets screen calls a widget's position "Place", which reads
    like the weather's town; he looked there for the weather setting. Rename it "Where on the screen", and
    give the Weather widget's section a button "Choose the town" that opens Settings → General → Weather.
    **Bug found the same evening (brother typed his town, "nothing" happened):** when the town search
    fails (not found, or the service can't be reached), the daemon sends only a general `Notice`, so
    Settings' weather status stays on "Looking…" forever. Fix: a `WeatherPlaces`-style failure reply that
    the status line shows in plain words, with a regression test first. Also: the search refuses
    "Town State" without a comma ("Columbus Ohio" finds nothing; "Columbus, OH", "columbus" and a ZIP code
    work): retry with the words after the town dropped, and say "Try just the town name, or a ZIP code".
    **Second bug (brother: "it came up on the list but when I click on it it doesn't set, just goes
    away"):** picking a town saves it (the daemon writes config.json), but the UI fetches the forecast
    only every 30 minutes or when it comes back from an app; `ConfigChanged` reloads rows, not the
    weather. So Settings keeps saying "No place chosen yet" and home stays empty for up to half an hour.
    Fix: refresh the weather on `ConfigChanged` (`is_due` already sees the new place), with a test.
    **"If it could find you" (brother):** a "Find my town" button. Options: Windows' location (asks the
    person's permission once; needs Location turned on) or a guess from the internet address (no prompt,
    town-level only, sends the address to a lookup service, so it asks first). Either fills the list to
    pick from; typing stays.
    *Done in 0.1.4:* both bugs above (a picked town fetches the forecast at once; a failed search says
    why). Still to do: the wording, "Where on the screen", the "Town State" retry and "Find my town".
12. **Say on home when an update is ready** (brother, 9 December: on 0.1.3 he didn't know 0.1.4 existed;
    the daily check is off by default). A quiet line or badge on home ("Tenfoot 0.1.5 is ready: Settings →
    Updates") when the person has turned the daily check on, and a one-time question after Setup: "Check
    for Tenfoot updates every day?" Nothing installs without the person choosing it.
    **"What's new", when you want it (owner, 11 December 2026).** There is no changelog yet, in the app
    or the repository. Each GitHub release already carries notes; the updater reads the release anyway,
    so Settings → Updates gets a "What's new in 0.1.x" item that opens the notes in plain words, for the
    version on offer and for the one installed. Never a pop-up: after an update, at most a quiet line in
    Updates ("Updated to 0.1.5: see what's new"). The repository gets a `CHANGELOG.md` written from the
    same notes, so both say the same thing.
    *Built 11 December 2026:* the updater reads only the signed manifest (not the GitHub release), so the
    notes travel in the manifest's optional `notes`, copied from `CHANGELOG.md` by the installer build
    and signed with the rest; the installed version's notes are built into the UI (STATUS.md).

## YouTube on older graphics chips: decide automatically (owner, 10 December 2026)

Not for Saturday (spike 0.4 picks the method first). `H264Method` already has four options; add an
"Automatic" default that forces H.264 only when the graphics chip cannot decode VP9 or AV1 in hardware
(Windows: ask Media Foundation / D3D11 video decoders; Linux: `vainfo` profiles), and leaves YouTube
alone on chips that can, since forcing H.264 caps quality at 1080p for nothing. Settings → Video: "Best
quality / Smoother on older PCs / Automatic". The original h264ify is a Manifest V2 extension, so the
Brave route needs a trustworthy MV3 port; the Firefox settings and TV-interface routes stay as backups.

Commit with it: the related-projects notes (Sofa, MPC-HC TV, CouchHUD, Efxlve, Cornerplay, the GitHub
search) are already in this file.

## Tenfoot on Android TV / Google TV (owner's question, 9 December 2026)

Not planned; feasibility only. Android shares the Linux kernel but not the Linux desktop, so the Linux
build does not carry over by itself:
- **Carries over:** the Rust core (config, rows, themes and theme codes, weather, icons, input mapping)
  and the Slint UI (Slint runs on Android through `android-activity`; GPLv3 covers it).
- **Must be rewritten:** the daemon. Android forbids one app touching another's windows and processes, so
  the watchdog, fullscreen takeover, per-app browser profiles and the input hook have no equivalent.
  Apps start through intents; the system owns Home.
- **Home on Google TV:** replacing the stock launcher is restricted; launchers like Projectivy catch Home
  through an accessibility service, which Play reviews closely.
- **Size:** a separate Android app (an APK sharing the core and UI), not a port of the Linux build.
  Weigh it after the Linux build; Projectivy already fills this space on Android.
- **Owner's scope (9 December):** on Android TV, Tenfoot would only be a home-launcher alternative with its
  widgets and now playing, maybe web apps. Feasibility of each: clock, weather, rows, themes: yes. Now
  playing: yes, through Android's media sessions once the person allows "notification access" (one
  switch in Android's settings). Web apps: weak; most Android TV boxes have no Chrome, so no installed
  web apps, and a website would open in whatever TV browser is installed (or a webview, which rule 2
  avoids). Most services have their own Android TV app, so tiles for those apps matter more.
- **Getting Home on Google TV, from open-source launchers (owner: fork and credit; searched 9 December).**
  Now that Tenfoot is GPL-3.0, GPL and MIT code can be reused with its notice kept:
  - TV Launcher (F-Droid `com.tvlauncher`, GPL-3.0-or-later): optional Home override through an
    accessibility service, off by default.
  - LTvLauncher (LeanBitLab, a FLauncher fork, GPL-3.0 per a mirror): a built-in "Home button fix" for
    Google TV and Fire TV through an accessibility service.
  - GenTV (Elaine-Lynn/GenTV, MIT): Home through an accessibility service.
  - FTVLaunchX (codefaktor): a Fire TV helper with a Home accessibility service; licence not yet checked.
  - FLauncher (svrooij/flauncher, a fork): points people to Button Mapper instead.
  - The ADB route the owner mentions: with wireless debugging, disabling the stock launcher
    (`pm disable-user --user 0 <stock launcher package>`) makes Tenfoot the real Home with no
    accessibility service. Offer both, with plain steps.
  Read each repository's LICENSE before taking code.
- **RustTV (found by the owner, 15 December 2026):** <https://github.com/damienmiheev/rusttv>, Apache-2.0 or
  MIT, Rust and Slint like Tenfoot, first release October 2026. Its documents say, not checked by us:
  - The remote's arrows, OK and Back reach Slint on Android. Tested on one real TV (Philips, Google TV, Android 14).
  - It takes Home by the ADB route above, with a check, a way back, and the stock launcher only switched off.
  - Its app is 15 to 24 MB, about 10 MB of it the Skia renderer Slint uses on Android. Going Home leaked about
    1.6 MB each time until they patched Slint.
  - Plan: keep our own screens and borrow its Android layer with credit, not a fork.

## A splash screen at startup (brother, 9 December 2026)

"It would be awesome if it had a splash screen, when Windows starts it starts the splash screen."
Not built: with "Start at sign-in" on, the Windows desktop shows until Tenfoot's window is drawn.
- **Ours to do:** launcherd shows a plain full-screen splash the moment it starts (the Tenfoot name or
  the chosen wallpaper, a calm fade, no spinner that runs for long), covering the desktop and taskbar,
  and hands over to the home screen when the UI's first frame is drawn. Cheap: one static picture,
  drawn by the daemon's platform module, gone in a few seconds; a safety timeout so it can never stay up.
  Optional "Show the splash screen" setting, on by default.
- **Not ours:** Windows' own boot logo and the sign-in screen. Tenfoot doesn't change boot settings or
  the registry (CONTRIBUTING.md). Signing in automatically is a Windows setting the person chooses; Setup can
  explain it. TV-only mode already starts Tenfoot instead of the desktop.

## A "now playing" toast (owner, 11 December 2026)

Not now. A small drop-down at the top of the screen with the song, artist, album and its art, like a
toast notification, over whatever is in front (an app or the desktop as well as home). Settings choice:
**Off** (the default), **When the song changes** (shows for a few seconds, then slides away), **Always
on** (stays while something plays). The daemon already reads the media session (`nowPlaying`, with
album and art), so the data is there; showing it over other programs is the daemon's job (rule 1), as a
small top-most window that never takes the focus or the keys. Movement follows §6.4 (transform and
opacity only; Lite mode: no slide, it just appears). Needs device test: that it stays on top of
fullscreen video without stealing focus.

## Tenfoot on Linux (owner, 11 December 2026)

After Windows is finished: the owner's brother has an old Debian 13 PC. The plan, milestones and open
questions are in [`docs/linux-plan.md`](linux-plan.md). No Linux code until the owner says go.

## Design audit, questions for the owner (12 December 2026)

The phase-end design audit (screenshots and source) found these, which need the owner's call.
The rest of its list was fixed the same night (see `docs/STATUS.md`).

1. **Two text-size controls multiply each other.** General has "Smaller/Bigger" (`user-text-scale`), Look
   and colours has "Normal/Large/Larger" (`skin-text-scale`), Setup says "1.25×"; the result is their
   product (1.5 × 1.5 = 2.25×). Suggestion: one Text size control in General; Themes' one removed or
   labelled as the look's own size with the combined result shown.
2. **Themes saves differently** (a draft and a Save button) from the rest of Settings (applied at once).
   Suggestion: apply at once with Reset, or one fixed full-width Save with "Saved / Not saved yet".
3. **The on-screen keyboard choice** sits in Setup's "Choose a look" step and is the only inline control
   on the Settings overview. Suggestion: move it to General (and to Setup's input step).
4. **Dates are written three ways** on the home screens ("Wednesday, December 9", "Wed, Dec 9",
   "Tuesday 8 December"). Suggestion: one locale-aware formatter; each screen picks long or short.
   Guide and Lavender are the owner's designs.
5. **Lavender's row labels** (Watch/Listen/Play) are below the 10-foot text floor, lavender on purple.
   The owner's design: kept as drawn until the owner decides.
6. **Guide's empty right-hand cells** on most rows read as missing data. The owner's design.
7. **The now-playing song on Guide and Split** is said in full to screen readers as a labelled group, not
   a focus stop; making it focusable would add a stop to the design.

## Owner's answers (12 December 2026, midday)

- **Text size: one control.** One text size in Settings, General; each look keeps its own built-in
  proportions (no second, per-look size that multiplies the first).
- **Themes: apply at once.** Colour changes apply as they are picked, with an Undo; no Save button,
  like every other setting.
- **A browser profile shared by two apps:** only the tile that started the browser says "Still open".
- **Dates: each look its own.** Each owner design keeps its date as drawn; Living Room and One row
  share one format.
- **Small screens:** bigger text, less fits (see `docs/handoff/screen-sizes.md`).

## Browser choice and too-old browsers (brother's report and owner, 12 December 2026)

Report: a website app (Catflix) on the brother's PC opened in Edge and showed "Something went wrong!
WebAssembly.instantiateStreaming(): invalid value type 'externref', enable with
--experimental-wasm-reftypes". That means a Chromium older than 96 (late 2021): a Tiny10 Edge whose
updates are off. The site also opened pop-ups that could not be left with the remote.

Owner's decision: Auto stays the default, made smarter, and a per-tile choice overrides it.

1. **Auto skips browsers that are too old.** Read each browser's version (file version of the exe);
   Chromium-based under 96 or Firefox under 100 do not count. Order among the rest: Brave (blocks
   ads), Chrome, Edge, Firefox. An app already signed in to a browser keeps it unless that browser is
   too old.
2. **The tile's menu gets "Browser":** Auto (recommended), Brave, Chrome, Edge, Firefox (only those
   installed). It sets `browser` in the app file (`BrowserChoice`, already in the format and obeyed;
   no screen sets it yet). Say plainly that another browser has its own sign-in.
3. **Every browser too old:** a `MISSING:` line at startup and a plain message on This computer and
   when the app opens: "This PC's browsers are too old for this site. How to fix: add Brave in
   Settings, This computer."

   *Item 2 built 12 December 2026 (needs device test):* a website tile's menu has "Browser:
   Automatic (recommended)"; it lists Automatic and the browsers on this PC new enough for streaming
   sites (the daemon's `describe` answer), says that each browser keeps its own sign-in, and saves the
   choice with `setAppBrowser`. Not offered for programs or a web app in the person's own profile.

   *Built 12 December 2026 (items 1 and 3; needs device test):* `browsers::installed_major_version`
   reads the version folder next to a Chromium browser's program (Firefox: `application.ini`;
   Helium's folder is its own version, so it always counts); `find_browsers` leaves out a browser
   under Chromium 96 or Firefox 100 everywhere a browser is chosen (Auto, a tile's own choice, and a
   site signed in there), in the order Helium, Brave, Edge, Chrome, Firefox. With none left, the
   app says `sentences::browsers_too_old` and the daemon prints `MISSING:`. Setup's check
   (`Test-Components.ps1`) no longer counts such a browser, names it ("Edge 95 is too old") and so
   offers Helium, Brave and Chrome."
4. **Pop-ups:** holding Back (or Esc) in a website app should come back to the app's own window
   before going home; pop-up windows that take the screen should be closed or sent behind it.
   Needs a device test with the brother's site.

   *Built 12 December 2026 (needs device test):* Home (the remote's button or holding Back) in a
   website app whose pop-up is in front closes that pop-up (`WM_CLOSE`) and raises the site's own
   window (the takeover's target); the next Home goes home (`Daemon::close_popup`). Programs are
   left alone: their second window may be their own dialog. A site now opens in Helium or Brave,
   whose ad blocking stops most such pop-ups in the first place.
5. **Which browsers (owner, 12 December 2026):** Brave stays the default. Helium and LibreWolf
   become browsers Tenfoot recognises (Auto and the tile's "Browser" choice), not the default.
   Light checks on the build laptop (headless, fresh profiles; not a benchmark): Brave (Chromium
   154), Helium 0.23 (Chromium 159) and Chrome all run the WebAssembly feature the old Edge lacked
   and play H.264, VP9 and AV1; none showed Widevine headless (Chrome neither: the Widevine
   component only arrives after a normal first start), so DRM is untested. Helium's install has no
   Widevine files: unknown whether it supports it. LibreWolf: DRM off by default, hardening breaks
   some sign-ins, no self-update on Windows, so not a default.
6. **Netflix-type services:** on Windows, Netflix in Chrome, Brave and Firefox is said to be limited
   to 720p, while Edge and the Netflix Store app get 1080p and up (PlayReady). To check on the
   Wyse. If true, Auto should prefer an up-to-date Edge (or the Netflix app when the Store is
   there) for those services and Brave for the rest; the catalog can say which services want it.
7. **Real benchmark on the Wyse** (brother's checklist): the same site and video in each browser,
   smoothness and memory in Task Manager; a DRM test video (a Netflix trailer signed in, or a
   public Widevine/PlayReady demo) in Brave, Helium and Edge.
8. **Light benchmark, build laptop (12 December 2026; headless, GPU off, fresh profile, one tab
   visiting Wikipedia, YouTube, then CNN; private MB / CPU seconds after each, two rounds for Brave
   and Helium):**

   | | idle | + Wikipedia | + YouTube | + CNN (ads) |
   |---|---|---|---|---|
   | Brave | 188 MB, 1.1 s | 289-326 MB | 482-507 MB, 4 s | 1384-1405 MB, 29 s |
   | Helium | 262-272 MB, 1.9 s | 618-723 MB* | 809-914 MB, 6 s | 1345-1374 MB, 18 s |
   | Edge | 194 MB, 1.5 s | 306 MB | 591 MB, 6 s | 1492 MB, 37 s |
   | Chrome | 233 MB, 1.4 s | 325 MB | 541 MB, 4 s | 1540 MB, 31 s |

   \* Helium aborted the first Wikipedia load both times (likely its first-run page in the fresh
   profile), so its memory from there on probably counts an extra page; rerun with a warmed profile.
   Reading: Brave is lightest at rest and on ordinary pages; Helium used the least CPU on the
   ad-heavy page (uBlock Origin), about 40 % less than Brave and half of Edge. Neither is written
   off: rerun both with a warmed profile on the Wyse, with video, before choosing the default.
9. **Other browsers the owner asked about (12 December 2026):**
   - **Waterfox** (Firefox engine): self-updating, reasonable as an optional browser; same
     Firefox limits as LibreWolf for Tenfoot (no app window per site, more memory per site). Not
     installed or measured.
   - **Light Browser** (lightbrowser.net, 404 Friends, Tbilisi; read from its site, not verified):
     on Windows it is a small native shell (about 8 MB installer, 11 MB installed) around
     **WebView2**, the Chromium engine Windows keeps up to date; built-in ad blocking (Brave's
     adblock-rust and EasyList); auto-updates from GitHub; vendor's own figures: about 110 MB for one
     tab, 631-750 MB for ten. Against it for now: closed source (public repo holds releases only),
     **not code-signed** (SmartScreen "Unknown publisher"), a very young project, and nothing said
     about DRM (Netflix) or the command-line switches Tenfoot needs (one profile folder per app,
     an app or full-screen window). Worth one test on the Wyse (memory, a site like the
     brother's, DRM, whether it takes a profile folder and a URL from the command line) before
     Tenfoot recognises it. Note its engine is WebView2: it would fix the "frozen Edge" problem
     where Windows still updates WebView2, but not where Tiny10 has removed it.
   - **Min** (minbrowser.org; from memory, not checked): open source, minimal, blocks trackers and
     ads, but built on Electron (its own bundled Chromium, so not light on memory), probably no
     Widevine (no Netflix), and not built around one site per profile in a full-screen window.
     Not a contender unless a Wyse test says otherwise.
10. **Same-method benchmark, build laptop (12 December 2026, 16:22):** normal windows, a fresh profile
    per start, one site per start, private memory and CPU of the whole process tree after 15 s;
    single run each, so noisy (Brave and Helium also do first-start work in a fresh profile):

    | | Wikipedia | YouTube | CNN (ads) |
    |---|---|---|---|
    | Min 1.35.7 | 480 MB, 2.9 s | 778 MB, 6.5 s | 1343 MB, 27.4 s |
    | Brave | 397 MB, 3.0 s | 1032 MB, 8.1 s | 2123 MB, 26.6 s |
    | Helium 0.23 | 796 MB, 5.0 s | 1114 MB, 10.8 s | 1998 MB, 11.0 s |

    Min did better than expected (least memory on YouTube and CNN), so it stays in the running;
    Helium again used by far the least CPU on the ad-heavy page. Waterfox: the winget install needs
    administrator rights and did not finish here; still to measure. Repeat on the Wyse with warmed
    profiles, several runs, and video playing.
    **Waterfox 6.7.10** (same method, child processes counted; installed without admin into a
    temporary folder, not system-wide): Wikipedia 727 MB, 5.8 s; YouTube 886 MB, 8.3 s; CNN 1098 MB,
    33.6 s. Least memory on the ad-heavy page, but no ad blocker of its own (most CPU there).
    Memory and CPU per browser therefore trade places by site; no single winner on the laptop.
11. **Speedometer 3.1 (browserbench.org; owner's desktop, 12 December 2026; GPU off, fresh profile;
    higher is faster):** Helium 40.4 and 40.4, Edge 39.8, Chrome 38.9, Brave 36.8 and 37.2,
    Waterfox 6.7.10 30.5 (headless, via WebDriver BiDi), Min 1.35.7 29.6 (a visible window: Electron
    cannot run headless; its engine is Chromium 150). Repeat runs agree within 1 %. Reading: Helium
    is the fastest of all here, about 9 % ahead of Brave; Waterfox and Min are about 20-25 % slower.
    MotionMark (graphics) was not run: no GPU stress tests on the build machine. Repeat on the Wyse.
12. **Heavy load (owner's desktop, 12 December 2026, 17:00-17:20):** each browser started normally
    (as Tenfoot starts them) with a fresh profile, no other browser running (checked before each
    run), 7 heavy pages at once (Wikipedia, CNN, Reddit, GitHub, BBC News, Amazon, Weather), 60 s to
    settle, then private memory and CPU of the whole process tree over 60 s:

    | | memory | CPU while sitting there | CPU while loading |
    |---|---|---|---|
    | **Helium** | 880 MB | **0.1 %** | **16 s** |
    | Brave | **867 MB** | 14.6 % | 108 s |
    | Edge | 997 MB | 17.0 % | 124 s |
    | Chrome | 1054 MB | 15.4 % | 120 s |
    | Waterfox | 2069 MB | 0.1 % | 31 s |

    Control: one blank page leaves Brave at 0.1 % CPU (114 MB) and Helium at 0 % (188 MB), so the
    15 % is the pages' own ads, trackers and autoplaying clips, which Helium's built-in uBlock
    Origin stops and Brave's default Shields did not. Brave and Helium use the same memory; Waterfox
    twice as much. Min would not start from this script; not measured. A playing YouTube video was
    dropped from the test: Helium does not autoplay a video it was started with, which made the
    first two rounds unfair. **Reading: on a weak processor like the Wyse's, Helium is the strongest
    candidate for the default** (fastest on Speedometer, same memory as Brave, almost no CPU on
    ad-heavy sites). Before switching: Widevine (DRM) in Helium, auto-update, silent install, and
    the same test on the Wyse with a warmed profile and video.
    **Min 1.35.7, same test:** it crashes (exit -1) when given more than one address at start, so
    it was started with one page and handed the other six one by one. Result: 2353 MB, 18.3 % CPU
    sitting there, 185 s CPU while loading: the heaviest of all six on both counts.
    **One blank page, fresh profile (the browser on its own):** Brave 114 MB, Helium 188 MB, Min
    289 MB, Waterfox 640 MB; all at 0-0.1 % CPU.
13. **Helium, the open questions answered (12 December 2026, from helium.computer and the
    installed copy):** installer signed (valid Authenticode, "imput LLC"); winget package
    `ImputNet.Helium`; updates itself on Windows while "Helium services" are on (WinSparkle is in the
    installed 0.23.1.1); blocks ads, trackers and cookie banners by default; runs Chromium
    extensions; still called a beta. **DRM:** the site says Netflix, Spotify, Disney+, Prime Video
    and other Widevine services play; since 0.23.1.1 (10 December) Helium offers to install Widevine
    the first time a site needs it and asks which sites may use it (older articles saying "no
    Widevine" are out of date). For Tenfoot, with one profile per app, that question probably
    comes up once in each DRM app: check on the Wyse that it can be answered with the remote, or
    find a profile setting that allows it ahead of time. So Helium can be the default for all
    services once the Wyse test confirms DRM playback.
14. **Linux (owner, 24 December 2026):** Helium is the recommended browser there too, Brave the backup, Firefox ESR stays
    (`docs/linux-plan.md`, section 4). The owner also asked for one test that compares Helium, Brave, Firefox, Pimersus and Servo on the
    Debian thin client: `scripts/linux/browser_bench.py`, with its README. *Written 24 December 2026; not yet run on the thin
    client* (needs device test). Its counting was tried with stand-in programs under Ubuntu, its pages in one browser.

## App search and install from the TV (owner, 12 December 2026; built the same day)

An "Add an app" screen, driven by the remote: one search over winget's own repository and the
Microsoft Store (winget's `msstore` source), results side by side; choosing one makes the daemon
install it with winget (user scope where the package allows; no admin) and adds the tile; the
same screen can offer "Update all". Through the winget command line or its COM interface
(Microsoft.Management.Deployment). Tiny10 may lack winget (App Installer): `MISSING:` line and a
plain message. Chocolatey left out (mostly needs admin) or optional. UniGetUI (open source, many
package managers) is the reference for the idea, not something to embed. The Microsoft Store has
no public search API of its own; winget's `msstore` source is the way in.

**Built (owner asked for it on 12 December 2026), on the existing Add an app screen** rather than a
screen of its own: a finished search (2 letters or more) also lists the Windows app store's
packages under Tenfoot's own list ("From the Windows app store": winget's source, then the Store).
OK on one makes the daemon install it through the winget command line (`Find-Package.ps1`,
`Install-Package.ps1` in `scripts/setup/`; `--scope user` on winget's source, no administrator:
a package that only installs for everyone is refused plainly), with progress, then it adds a
tile for the app that appeared (by name; else it says to add it from Apps on this PC). One
install at a time. Checked while building: the Store's IDs are 12 characters (`9N…`, Store apps)
or 14 (`XP…`, programs sold through the Store); the `msstore` source finds VLC by name but not
Spotify or Netflix. "Update all" and the COM interface are not built. Protocol: `docs/contracts.md`
§4 (`catalog packages`, `catalog install` with `rowId` and `name`). Needs device test.

## Sites that refuse ad blockers (brother's Pluto TV report, owner, 12–13 December 2026)

Pluto TV said "Error Code 3304": its player refuses to play when adverts are blocked, and Helium and
Brave both block. The owner chose both automatic and a switch: Tenfoot's list marks such sites, and
every website tile's menu has "Block adverts: On/Off" for the rest.

*Built 13 December 2026 (needs device test):* `catalog.json` marks Pluto TV, Tubi and The Roku Channel
`refusesAdBlockers` (Pluto TV is confirmed; the other two are the same kind of free, advert-funded site,
not yet tried). A tile's `blockAds` absent follows the list; the menu's "Block adverts" saves it
(`setAppBlockAds`). Blocking off: Automatic prefers Brave, then Chrome, Edge, Firefox, and Helium last
(and an old Helium profile does not keep the site there); Brave gets Shields down for the site in the
tile's own profile `Preferences` (`browsers::brave_shields`, Brave's own per-site setting, removed again
when blocking is turned back on). Helium's blocker is a built-in extension that `--disable-extensions`
does not stop (tested 13 December) and whose switch is in protected settings, so a tile that opens in
Helium says "Off, but Helium blocks them anyway". Not tested here: this PC's network already blocks
advert addresses for every program.

## A music and a video player of our own, themed per home screen (owner, 15 December 2026; engine: mpv)

The owner asked which players Tenfoot could embed and give each theme's look. Research of 15 December (nothing built or run):

- **Recommended engine for both: mpv**, as a separate, optional `mpv.exe` that `launcherd` starts and controls over its
  JSON pipe (rule 1). Runner-up for music: rodio with Symphonia (no HE-AAC, no HLS). Runner-up for video: libmpv in a
  window handle (a crash takes its host down). libVLC works too, but its Rust crates date from 2018-2019.
- **Theming:** each home screen draws its own controls in Slint with the same tokens, focus ring and keys.
- **Sources:** own files, Radio Browser, Jellyfin and Navidrome/Subsonic. Spotify's Web API is remote control only, needs
  Premium and has a user limit; YouTube forbids separating the audio and playing in the background, so it stays in its
  own app. No yt-dlp (`--ytdl=no`).
- **The risk:** transparent Slint controls from the software renderer over mpv's window. No example was found. Spike on
  the Wyse: 1080p H.264 with a small transparent bar over it; passes when it is see-through, `hwdec-current` is
  `d3d11va`, frames are not dropped and the remote still reaches Tenfoot. Fallback: solid bars.
- **Suggested order:** music (radio, own files), Jellyfin, then video after the spike.
- **Second research report (owner's, 15 December 2026)** agrees on mpv and adds a safer way to draw controls over
  video: the menus keep the software renderer, and the video player is a separate program that draws with the
  graphics chip, mpv's picture under Slint's see-through controls in one window. vivi (MIT, Slint and libmpv)
  works this way and can be borrowed from with credit. This replaces the two-window idea as the first choice for
  video. Music stays a hidden `mpv.exe`, which reports to Windows' media controls by itself (libmpv does not).
- **A third way, probably the simplest (Couchfin's code, read 15 December 2026, not run):** its interface is Slint, but
  it plays video in a separate `mpv` it controls over a socket, and the control bar is a Lua script that mpv draws over
  its own picture (`assets/couchfin.lua`, about 1,000 lines, MIT or Apache-2.0). No see-through window is needed, and it
  works with the plain `mpv.exe`. Each home screen would pass its colours and style to the script. Cost: the
  player's controls are drawn in Lua, not with our Slint parts, so focus, text size and contrast need their own tests.
  Couchfin itself runs on Linux only (Unix sockets); on Windows the same works over mpv's named pipe. Try this first.
- **First results on the Wyse (15 December 2026, `spikes/0.11-local-playback/README.md`):** H.264 is smooth up to 1080p30
  and at 720p60, with mpv's fast profile and the video matched to the screen. 1080p60 depends on the file (one
  x264 clip played perfectly, Jellyfin's clips reach about 52 frames a second);
  4K is too much; 1080p24 HEVC played in VLC but not
  yet in mpv. So the player checks what the PC can decode and asks for the best version it can play. Two real recordings
  at 1080p60 did not keep up, so don't choose 1080p60 on such a PC. mpv's default output showed wrong colors there and
  `--vo=gpu --gpu-api=d3d11` did not: the player needs a fallback output and a "Does this look right?" check.
- **After comparing ten players on the Wyse (15 December 2026, numbers in `docs/phase0-results.md`): stay with mpv for both music
  and video, libVLC as the backup.** The others are complete apps, or (GStreamer through Clapper) did not start there. No player
  kept 1080p60 reliably, so on such a PC choose 720p60 or 1080p30. QMPlay2 came closest (55 a second) with DXVA2
  decoding and OpenGL output: this mpv build can't use that pair. **Player settings for weak graphics:
  `--profile=fast --vo=gpu --gpu-api=d3d11 --framedrop=decoder+vo`** (skips late frames before decoding; tested 16 December).
- **Hidden mpv and Windows' media controls (checked 16 December 2026, mpv 0.42, desktop PC, no sound):** with `--no-video
  --force-window=no` mpv shows up as `mpv.exe` with title, length, play, pause, next, previous and stop; next and pause worked from outside;
  28 MB. So the Now playing card can control music without a second control channel. Radio's messages are already in `docs/contracts.md`.
- **Also test playing from a Jellyfin server (owner, 15 December 2026):** the same clips, after the run from the
  drive, so a slow network isn't taken for a slow box. Two cases: the original file over the network (direct play), and
  the server converting what the box can't play (4K or HEVC to 1080p H.264). Record the box's connection (cable or
  Wi-Fi), time to start, time to jump, stalls and dropped frames. `stress.ps1` only takes folders so far.
- **Stress test first:** `spikes/0.11-local-playback/README.md`, on both of the owner's old thin clients.

## Video check for older PCs: find the problem before the viewer does (owner, 16 December 2026; not built)

The owner asked that what went wrong on the test device is found and fixed automatically for anyone with old hardware, at first
start or from Settings. This is the Windows side of the "First-boot video self-test" (Debian appliance section above); one
design for both. Evidence: `docs/phase0-results.md` ("Known about this device") and `spikes/0.11-local-playback/results-2026-12-15.csv`.
Decide from what is measured, never from a PC's or a graphics chip's name.

**This is for everyone, not for the test device** (owner, 16 December: it was "just a challenge to prove it can run on even this" machine).
The limits found there apply only where a PC's own check finds them. A PC that passes gets full quality, with no limit:
1080p60, 4K, HEVC, AV1 and mpv's normal output.

**When it runs:** in Setup (can be skipped), from Settings > Video ("Check video again"), and offered again when the graphics driver or
the adapter changes. The result is kept with the driver's version. It never runs while something plays.

**Skip (owner, 16 December):** a Skip button on every step, also while a clip plays; Back does the same. Skipping keeps the safe output
(`--vo=gpu --gpu-api=d3d11`), sets no quality limit, and Setup goes on. It isn't offered again by itself until the driver or adapter
changes; Settings > Video always has it.

**What it checks, in this order:**

| Check | How | If it fails |
|---|---|---|
| A real graphics driver | the adapter is not "Microsoft Basic Display Adapter" | say so, open the driver help Setup already has |
| Formats the chip decodes | ask Windows for its decoder profiles (H.264, HEVC, VP9, AV1) | ask Jellyfin, YouTube and browsers for H.264 |
| Colors | play a short real clip full screen with nothing on top and ask "Does this look right?" | change mpv's output: `gpu-next`, then `gpu` with `d3d11`, then decoding on the processor; ask again. Also offer the driver help: a newer driver cured a similar case |
| Speed | a 10-second clip at 720p60, 1080p30 and 1080p60, three times each; frames lost | the best quality where all three runs lose under 1 % becomes the limit |
| Internet speed | measured before blaming the player | "Your internet is slow right now", and a lower quality |

**Rules learned the hard way:**

- **Screenshots and frame counts can't see wrong colors,** and the fault hides while any window is in front. Only a person can answer, so the
  question comes after the clip, not over it. No answer keeps the safe output (`--vo=gpu --gpu-api=d3d11`).
- **One good run proves nothing:** 1080p60 was perfect once and then failed five times. Three runs, and the worst one counts.
- **People don't notice a low frame rate reliably.** Measure smoothness; ask only about colors and sound.
- **The decoder can be the limit while the processor is idle** (95-100 % against about 20 %). A low processor figure does not mean there is room.
- **Use real footage.** Abstract clips hid the color fault and were too easy to decode.
- `--framedrop=decoder+vo` on weak graphics, always: a file that is too heavy then stutters instead of freezing.
- Don't turn on `--vd-queue-enable`: mpv then copies every frame and loses more.

**Other things old Windows PCs lack (each needs a plain message, never a crash):** Vulkan features (QMPlay2's output failed), an OpenGL
context (Clapper crashed), WebView2, HEVC decoding, the Visual C++ runtime (ship its DLLs beside `mpv.exe`), and a `tar` that unpacks
`.7z` (ship `.zip`). The first start of a new program can take 15-20 seconds while antivirus scans it: show "Starting", don't give up.

**For bug reports:** Settings > Video shows, and copies as text, the adapter, driver version and date, screen size and rate, formats decoded, the
output chosen, the quality limit and the last check's numbers. No names, paths or addresses.

**Settings > Video:** Automatic (recommended), the highest quality, "Colors look wrong" (tries the next output), "Check video again".

## Where Tenfoot goes next (owner, 15 December 2026; intentions, no dates promised)

- **Linux:** the owner hopes to start on the weekend of 19 December, then the Debian-based Tenfoot OS a weekend
  later, all in this repository. The order of work is in `docs/linux-plan.md`. Whatever is built from now on
  must have a way to work on Linux.
- **Android:** later; everything is under "Tenfoot on Android TV / Google TV" in this file.
- **RustTV also runs on Linux** (experimental, one ARM projector on Debian, labwc): starting `.desktop` apps,
  remote and gamepad input, `wpctl` for sound, `nmcli` for the network, a panel over apps. Read
  `crates/rusttv-launcher/src/linux.rs` there before writing our Linux platform module, and weigh labwc
  again against the Xorg and Openbox choice in `docs/linux-plan.md`.
- **Projects to read before building (GitHub search, 15 December 2026; READMEs only, nothing run):**
  - Player: **couchfin** (chengkangzai, Apache-2.0): Jellyfin for the TV in Rust and Slint, mpv for video, remote
    first, a `.deb`; claims 1080p H.264 at about 8 % CPU on a Raspberry Pi 4. Closest to what we plan; read first.
    **Oxyfin** (0xsharkboy, GPL-3.0): Slint and libmpv on Windows, Linux and macOS.
  - Music: **infrasonic** (FionaPreroll, GPL-3.0): Navidrome and own folders, radio, gapless, engine in Rust.
  - Android TV: **Lounge** (Gingerbreadfork, MIT, 119 stars): Rust and Kotlin, rows shown, hidden and moved from the
    remote. **Hey Stream** (Shweepsi, GPL-3.0, sent by the owner): a live TV player, one Rust core with Kotlin
    screens through UniFFI.
  - Linux: **Arinn** (LimeBeck, GPL-3.0, pre-alpha): a TV shell for KDE on Wayland and XFCE on X11, with notes on both.
- **More projects (the owner's research agent, 16 December 2026; the points below checked in the code or on GitHub,
  nothing run):**
  - **cablebox** (ice1man, GPL-2.0-or-later, so we may reuse it with credit): a TV shell for Linux in Slint. mpv draws
    into the window first and Slint paints over it (`crates/app/src/main.rs`, `crates/player/src/lib.rs`). Needs a
    GPU renderer (femtovg); no Windows code; one author, quiet since 31 October. Read first for the Linux version.
  - **mpv-engine** (ophymx, MIT or Apache-2.0): puts mpv inside a program, on Windows too, but there through
    `WGL_NV_DX_interop2` with a copy per frame, checked by its author on NVIDIA and Intel, not AMD. Not needed while mpv
    runs as its own program; read it if we ever put mpv in our window.
  - **rustylight** (affectman, GPL-3.0): one Slint app for Windows, Android TV and LG TVs. Read for the Android version.
  - **patina-iptv** (teng-lin) and **nori** (norifm): AGPL-3.0. Ideas only: copied code would stay under the AGPL.
  - **rustream-player** (drnagel, MIT): Slint and mpv with Stremio addons, days old. **Laterna** has no licence: don't copy.
  - mpv facts: sound that stays away after sleep is fixed from **0.42.0** (PR 17851; not in 0.41), so ship 0.42 or newer.
    `gpu-next` becomes the default inside other programs after 0.42 (PR 18845): test again before any newer version.
  - Slint on Android TV: a memory leak with Skia on Mali chips is open (issue 14397), one Back press can arrive twice on
    Android 16 (15380), and Slint has no gamepad events (12854; ours come from the daemon).
- **A map for any AI tool:** `docs/MAP.md` and `AGENTS.md`.

## Settings that match the home screen, and editing buttons only in context (owner, 16 December 2026)

This replaces "system screens keep one fixed look" (visual redesign D1) for the look; the readability rules stay.
- **Blue Bar first, 1:1 with Kodi's classic settings** (mockups approved; own artwork, no Kodi name or logo). The other home screens only
  need their own background, colors, font and shapes ("less picky about the rest"), done together with one full check.
- **Editing buttons** (Add an app, Add a row, Tiles, Themes) show only while Settings is chosen on a home screen, not all the time.
- **Previews:** the owner sees a mockup before a look is built, and pictures of the real screens before it is finished and pushed.
- New, empty rows with an "Add an app" card on the other home screens: mockups sent 16 December, not answered yet.
- **Night of 16 December 2026 (owner: "keep building out", two agents at a time, usage under about 50%):** the other home screens' settings and
  the Files screen are built without a mockup round; the owner sees pictures of the real screens before they are pushed.

## Files screen and file picker (owner, 16 December 2026)

- **One screen, two jobs:** browse this PC's folders, drives and USB sticks and open videos, music and pictures; and pick a file or a folder
  wherever Tenfoot needs one. Opens and picks only: nothing is deleted, moved or renamed. Network folders later.
- **Blue Bar's picker is 1:1 with Kodi's** ("isn't there a file picker in Kodi?"): the panel from the right, the list, OK and Cancel beside it,
  the picture of the chosen file under them, the path at the bottom. Kodi's two-pane file manager copies, moves and deletes: not now.
- The other home screens get it in their own settings look.
- Videos play full screen in mpv, the player already chosen; Home closes them like any app.

## More visualizers, with the speed on the remote (owner, 16 December 2026)

- **Canyon is the star:** the feel of the owner's favorite console visualizer. Soft, out-of-focus glowing mountains that the music raises, a camera
  that banks and rises, colors that drift from one mood to the next. Own code and math; no art or code of others.
- **Then:** Planet, Ribbons, Warp, Liquid chrome, Deep sea, and a hidden MLG mode.
- **Keys:** Left and Right slower and faster, Up and Down the next visualizer, OK pause or play, Menu the colors and how strongly it
  reacts, hold OK to freeze and then launch forward.
- projectM as an optional extra later. Each must run on weak PCs: drawn small and scaled up, which suits the soft look.
- **Canyon built the same day** (`src/screens/visualiser/canyon.rs`): each row of land is one moment of the sound, born at the horizon;
  eight worlds with open land, valleys, or streaked sand. Owner: "If it's too much for old computers they don't have to use it too."
  Lite mode paints it smaller.
- **Dream, first called Flames (the owner, about Electric Sheep; the owner chose the name):** our own drawing of fractal flames, from the published method, moving with the music. Not their
  sheep: those made by its algorithm are licensed for non-commercial use. No server, votes or downloads.
- **Canyon and Dream stay two separate visualizers, each with its own name and its own worlds or colors, and neither belongs to a theme**
  (the owner): every visualizer is in the list on every home screen. A home screen only decides which one opens first.
- **Choosing one in Settings, with a moving preview of each** (the owner; not built): one choice for every home screen. "Match the theme" is
  the first and the default (Crossbar then opens Canyon); then each visualizer by name; then Off. The small now playing card stays its own thing.

## Web page pictures inside Tenfoot (owner, 16 December 2026; an idea, not decided)

The owner asked what could be done by showing the picture of an invisible browser instead of hiding it, and how
that compares with opening Helium.

- Playwright is the driver, not a browser: it can drive Helium. Measured here with Helium 159 headless, an empty
  profile: 435 MB for a blank page, 1.2 GB with one site, 1.5 GB with three.
- Could fit: a tile or widget with a small picture of a page, refreshed now and then, the browser closed in between.
- Does not fit as a way to watch: the page is drawn, packed as pictures and drawn again, so it costs more than
  the browser's own window; sound, protected video and the remote would each need work. Rule 2 stays: sites open
  in a real browser with one profile folder per app.
- Not checked: whether ad blocking works headless, and the cost on a low-spec PC.

## Family lock and sound output (owner, 18 December 2026)

- Family lock: "Needs the code" on a tile, hiding tiles and rows behind the code, and a local activity page
  (what was opened and for how long). Basic parental control, honest about its limits. Built after the review
  batches and bug-tested like the everyday-use batch. Details in `docs/BACKLOG.md`.
- Sound output: pick the device sound plays on, with the volume, from Settings, themed like every other page.

## Phone remote: a finished page, typing like a smart TV, and a Setup step (owner, 19 December 2026)

Asked after seeing the first draft of the phone page:

- The page works on any phone, tablet or computer browser on the same network, and looks like Tenfoot, not
  plain browser buttons; it fits every width.
- Typing like Google TV: when a text field on the TV takes the focus, the phone shows its keyboard by itself,
  and letters appear on the TV as they are typed (no Send button needed).
- A Setup step and a Settings entry: "Scan to use your phone as a remote", with the large QR code.
- An app to install: a web page needs nothing installed and works on Android and iPhone alike; an option to
  add it to the phone's home screen so it opens like an app. A separate Android app (APK) is not planned unless
  the owner asks again after trying the page.
- Every part gets its own tests, like the rest (pairing, wrong codes, field focus, live typing).
- Owner, same day: the page follows Tenfoot's design rules (its own tokens, contrast, large targets, one focus
  style), not plain browser buttons. Secure if possible: the QR code carries a long random key after the `#` in
  the address (a browser never sends that part over the network), and the page encrypts every message with it,
  so another device on the Wi-Fi sees only scrambled data. If that cannot be done well, the page says plainly
  never to send passwords through it.
- Power from the phone works only while the PC is on (an asleep or switched-off PC serves no page). Turning the
  TV off with it, through HDMI-CEC, would need CEC first (not built; it needs a USB adapter on PCs without it).
- Owner, same day: the phone page also shows what is playing (title, artist, the cover) with play/pause,
  previous, next and a seek bar, from the same media sessions as the Now playing card
  (`crates/launcherd/src/media.rs`). A small visualizer strip under the song is a later, optional extra: the
  levels already exist (about 30 a second), it runs only while the page is open and music plays, and it stops
  when the phone's screen goes off.
- Owner, same day, later: Tenfoot's settings changed from the phone (switches, choices, the weather town typed on the
  phone), after the first version of the phone page. The phone asks for the settings code first, the same as the TV,
  so it never gets round the family lock.

## Tile pictures: online search, local icons, themed icons (owner, 20 December 2026)

- "Find a picture online" in a tile's picture menu: type a word, pick from a grid, crop as usual. Sources:
  Iconify's free search (about 200,000 icons; only sets whose licence needs no credit line) and Simple Icons
  (about 3,000 app and brand logos, free; the brands keep their trademarks). Optional: off until the person
  presses it (no request leaves the PC before), and not shown without internet. The brother asked for it on
  12 December ("too bad the launcher couldn't download icons").
- Local icons: a set shipped with Tenfoot, so a picture can be chosen offline; the fallback when the online
  search is off or unreachable. Proposed (owner leaning to Simple Icons, "or both?"): ship Simple Icons
  itself as the local set (CC0, a few MB packed), so app logos work offline; Iconify stays the optional
  online extra for general icons.
- "Use my own picture" said plainly (it exists: PNG, JPG, ICO, BMP or SVG, up to 20 MB, with crop and zoom).
- Themed icons: every tile's icon redrawn in the look's colours (like phones' themed icons), an on/off setting
  per home screen. Exists on Blue Bar only (owner, 15 December).
- Before building: the design passes (screen design, critique, accessibility, interface review) on sketches
  first, the owner approves, then build and test.

## Linux and Android TV: the same features everywhere (owner, 26 December 2026)

- The ports mirror Windows one to one: every feature works the same on Linux and Android TV, or the list says why it
  cannot and what comes closest (`docs/port-checklist.md`). Streaming services that refuse Linux are accepted.
- Linux: Debian first, because a later Tenfoot system will be built on it and old computers run it; also Ubuntu, Fedora
  and CachyOS.
- "Whatever is on there": the first version lists the apps already on the computer, however they were installed.
  Installing apps from Tenfoot, as with the Windows app store, comes later.
- Not everyone wants a Flatpak: Tenfoot never needs or pushes one; installed ones are listed.
- Tenfoot starts with the computer, as on Windows.
- The choices made for the first version: `docs/linux-plan.md`, section 0.

## Phone remote: what FSP TV Box does better (owner, 25 December 2026, for 0.4.0)

The owner asked to borrow everything FSP TV Box (github.com/FullStackProduct/FSP-TV-Box, MIT) does better, its
remote included. Its code may be reused with its copyright notice (`resources/licenses`); its name, logo, icons and
fonts are not.

- **Built first:** one large pad: tap or swipe to move, hold OK for Back, circle around OK to wind a film (slow turns
  about a second a notch, fast ones minutes), and Pointer (drag to move it, tap to click, two fingers scroll).
  Volume buttons. Every gesture has a plain button that does the same.
- **Inside apps:** the phone's arrows, OK and Back used to work only on Tenfoot's own screens. In an app the daemon now
  presses the key a TV remote would send. This is real Windows input (`SendInput`), only while the phone remote is on,
  and never in laptop test mode.
- **Apps tab (built 25 December):** a tap opens an app through the TV's own screen; Edit moves an app through the rows,
  hides it (it leaves every row, its file stays), shows it again and adds a website. When adding apps asks for the
  settings code, the phone changes nothing: the page is not encrypted, so the code is typed on the TV only.
- **Typing into websites (built 25 December):** Type, in an app, sends finished words to the window in front.
- **Aiming by tilting the phone** cannot work in the page: browsers give motion sensors only to encrypted pages, and
  the page is plain HTTP on the home network. A small Android app (`phone/android`, built 25 December) shows the same
  page and adds the sensors and the phone's volume keys. It opens home network addresses only. iPhones keep the pointer that is dragged.
- **Pairing once (owner, 27 December, built):** the app connects by itself after one Allow on the TV, encrypted, with
  a list of phones and a switch on the TV (`docs/decisions.md`).
- **The app on its own (owner, 27 December):** a companion app, downloaded or used over Wi-Fi. To decide: who signs it
  and where people get it.
- **Later:** VPN (theirs drives Linux programs), TV power over HDMI-CEC (most PCs need a USB adapter; untested).
- **With the Linux version:** Wi-Fi setup by code and a ready-to-flash Pi image.

## The Dock (owner, 29 December 2026)

- The apps in a bar at the bottom of the picture with their names under them, icons in their own colors ("Themed
  icons" stays a setting). The selected app opens up wide; a setting keeps it the size of the others.
- Panels see-through by default, solid as a setting. See-through gets darker by itself on a bright picture.
- What plays: a small card right under the song's name in the top right corner, the apps stay on screen. Taken from
  the full-screen player, stripped down. A wide version was turned down.
- Weather: opens in the dock's place, no white, the full width used: now, the next hours, five days.
- It is what a new install starts with. Nobody's present home screen changes.

## A new home screen for new installs, and weather without a box (owner, 29 December 2026)

- "Second one default": Living Room, one row on the cat's shadow is what a new install starts with (the Dock took its place the same day). People who
  already use Tenfoot keep the home screen and the picture they have.
- "A transparent weather widget too": the forecast without its box. A setting ("Weather": No box, In a box) of One
  row, which comes with it, and of Living Room, which keeps the box. A soft shade under the words keeps them at 7:1
  on any picture: only as dark as that picture needs, so a dark one stays as it is.

## Which home screens stay, and two new ones (owner, 30 December 2026)

- Living Room, Guide and Split Horizon Minimal go. People on them move to Dock, Lavender and Split Horizon.
- Split Horizon and Discover Rail: logos fill the whole card, no drawn card backgrounds. Lavender: the spacing looked
  awkward. Pop Sticker and Split: fixed after mock-ups.
- A home screen without the dock, with no pill or line under the selected app, and a grid of cards by row.
