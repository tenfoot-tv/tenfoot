# Tenfoot on Linux: the plan

The owner asked for Linux on 11 December 2026. The first code was written on 26 December 2026: the daemon and the TV
screen run together on Ubuntu 24.04 (X11 with Openbox, on an invisible test screen). Nothing has run on a real TV PC
yet. **What works and what is missing, feature by feature: [`port-checklist.md`](port-checklist.md).** Where this plan
and section 0 differ, section 0 is newer.

## 0. Choices for the first version (26 December 2026)

Systems: Debian first (old PCs, and the base of a later Tenfoot system), then Ubuntu, Fedora and CachyOS. The aim is
the same features as on Windows.

| Question | Choice | Why, and what was weighed against it |
|---|---|---|
| Which apps does Tenfoot list? | Every app the system's own menu knows (`.desktop` files), however it was installed: apt, dnf, pacman, AUR, Flatpak, Snap. AppImages from `~/Applications`, `~/AppImages` and `~/.local/bin`, never from Downloads | One way for every system. A Flatpak is never needed or suggested. The same app from two sources is two tiles that say which is which |
| Installing apps | Later. First the list, and the system's own command for what is missing | Later: PackageKit on Debian, Ubuntu and Fedora, after a trial run that shows what would change, refusing any install that removes something. The other view: small helpers around apt, dnf and pacman. On CachyOS only with a full upgrade. AUR apps are listed, never installed |
| Password when installing | Always ask | A rule without a password weakens the PC and needs the maintainer's yes |
| Starting by itself | A desktop autostart file on a shared PC; Tenfoot's own session on a TV box | Signing in by itself needs the maintainer's yes |
| Screen system | X11 with Openbox in Tenfoot's own session. A Wayland session of its own (labwc) later | Inside someone's GNOME or KDE on Wayland Tenfoot will run with less, and say what is off, never refuse. To check: does Fedora's sign-in screen still start X11 sessions? |
| Remotes and keyboards | X11's raw key events (XInput 2), with the Home button for Tenfoot alone. A rule for one remote's rare buttons only when a person asks for it | Not the `input` group (sections 3 and 5 say so; no longer): it lets every program of that person read every key |
| Gamepads | The kernel's joystick devices, which the person at the screen may read | No extra rights |
| Packages | Signed apt, dnf and pacman repositories, updated by the system; Tenfoot's own updater is off there | A plain archive that updates itself, for other systems |
| Secure connections | rustls with the system's certificates | OpenSSL's version differs per system |

Sizes below are rough guesses in working days for one agent with tests. They will move once the first
milestone runs on real hardware.

## 1. What is already portable

Most of Tenfoot is plain Rust and Slint and compiles on Linux unchanged:

- `crates/core`: config files, rows and apps, the protocol, buttons and input maps, themes and skins, icons,
  weather, the changelog, voice text handling. A few small `cfg(windows)` spots (for example the folder
  places in `icons/requests.rs`) already have a non-Windows branch.
- `launcher/slint`: every screen, the focus core, the on-screen keyboard, shells and packs. Slint runs on
  Linux with its software renderer, or on X11 and Wayland through winit.
- `crates/launcherd` outside `platform/`: the run loop, the session state machine, the watchdog's decisions,
  the input router (`input/mod.rs`, `input/gamepad.rs`, `input/map.rs`), Jellyfin, the library, the
  updater's manifest checks and signature check, and the daemon's tests against `platform/fake`.
- The tests: almost all of them run against fakes, so they should pass on Linux before any Linux platform
  code exists. That is the first thing to prove (milestone 0).

What is **not** portable today:

- `platform/windows/` (about 3,100 lines): windows, fullscreen, processes, session, network, keyboard, apps,
  media, the installer hooks.
- `input/windows.rs` and `input/kiosk.rs` (about 640 lines): Raw Input, XInput, the low-level keyboard hook.
- `ipc/pipe.rs` and `launcher/slint/src/link/pipe.rs`: Windows named pipes. Linux needs a Unix socket.
- `voice/`: the microphone capture uses Windows audio.
- `scripts/setup/*.ps1`: the setup checks and installers.
- `installer/`: NSIS. Updates install an `.exe`.

## 2. The display session: choose this first

Everything in section 3 depends on it.

| Option | Good | Bad |
|---|---|---|
| **GNOME on Wayland** (Debian 13's default) | Already on the brother's PC, probably. Modern, good drivers. | Wayland does not let one program list, raise, move or fullscreen another's windows. Tenfoot's watchdog (rule 1: the daemon keeps apps in front and fullscreen) would need a GNOME Shell extension. Global keys also need a portal or root access to evdev. |
| **Xorg + Openbox, LightDM autologin** (already chosen in `docs/decisions.md`, kickoff fix 4) | X11 lets the daemon do everything it does on Windows: list windows, raise, fullscreen, watch the focus. Openbox is tiny and starts fast on old hardware. | Xorg is older. Some new drivers prefer Wayland. One more session to install. |
| **A kiosk compositor such as cage** (Wayland, one app full screen) | Simplest TV box: whatever runs is full screen. | Shows one app at a time. Tenfoot launches browsers and players as separate programs and switches between them, so cage fits badly. |

**Recommendation:** keep the recorded choice, **Xorg + Openbox with LightDM autologin**, as a separate
"Tenfoot" session the brother picks at login, or the only session on a dedicated TV box. GNOME stays
installed for normal desktop use (the same "Shared PC / TV box" idea as on Windows). Wayland support can
come later, if ever. This needs the owner's yes (section 8).

## 3. Each platform trait on Linux (X11 session)

| Trait or piece | Linux version | Notes |
|---|---|---|
| `WindowSystem` (list, foreground, raise, minimize, close, show/hide) | X11 through `x11rb`: `_NET_CLIENT_LIST_STACKING`, `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`, `_NET_CLOSE_WINDOW` | Works with any EWMH window manager (Openbox is one). |
| `FullscreenControl` (monitor, rect, fullscreen, maximise, F11, taskbar) | `_NET_WM_STATE_FULLSCREEN`, RandR for the TV's monitor, `XTEST` only for F11 inside the app's own window | No taskbar in Openbox, so hiding it does nothing. **Rule check:** sending F11 into an app is synthetic input; on Windows it is limited to the app's own window. Keep that on Linux and test it on the TV, never on the build PC. |
| `AppProcesses` (spawn, process tree, exit code, kill) | `std::process` with a new process group (`setsid`), the tree from `/proc`, kill the group | Simpler than Windows job objects. |
| `SessionControl` (autolaunch, sign-in, facts, shell mode) | A systemd **user** unit for the daemon (`systemctl --user enable`); LightDM autologin for "sign in by itself" (needs root once, so Setup explains it instead of doing it); "shell mode" = the Tenfoot Openbox session | Facts from `/proc` and `/sys`. |
| `NetworkControl` (status, Wi-Fi scan, connect, forget) | NetworkManager over D-Bus (`zbus`), or `nmcli` | Debian with a desktop uses NetworkManager. The same "never touch the owner's networks" rule applies to testing. |
| `SystemKeyboard` | Onboard, if installed; otherwise none | Tenfoot's own keyboard already covers this. |
| `AppScan` (installed apps, find a program) | `.desktop` files in `/usr/share/applications`, `~/.local/share/applications` and Flatpak's export folders | Store apps become Flatpaks. |
| `MediaSessions` (now playing, art, play/pause) | MPRIS over D-Bus (`zbus`) | Browsers and mpv publish MPRIS. Good match for the Windows media session. |
| Input (`input/windows.rs`) | evdev (`evdev` crate) for keyboards and remotes, read while other apps are in front, as Raw Input does now | Needs the user in the `input` group (Setup asks once, with root). Gamepads: `gilrs`, which uses evdev; SDL is heavier. |
| Kiosk lock (`input/kiosk.rs`) | Openbox key bindings plus an evdev grab only for the Home key | X11 cannot fully block keys like the Windows hook does. Say so in Settings. |
| IPC (`ipc/pipe.rs`, `link/pipe.rs`) | A Unix socket in `$XDG_RUNTIME_DIR/tenfoot/` | Same messages; only the transport changes. |
| Voice capture (`voice/audio.rs`) | `cpal` (ALSA or PipeWire) | The Whisper part is already portable. |
| Power and display (sleep, wake, TV resolution) | `systemd-logind` over D-Bus; RandR for the mode | Small. |

Unsafe code: X11, evdev and D-Bus have safe Rust crates (`x11rb`, `evdev`, `zbus`), so Linux should need
little or no `unsafe`. CLAUDE.md rule 9 still applies to any that is needed.

## 4. Browsers

- **Helium is the recommended browser, Brave the backup** (owner, 24 December 2026; the same order as on Windows), and Firefox ESR
  stays as the one Debian itself keeps up to date. Why (`docs/plan-amendments.md`, "Browser choice and too-old browsers", items 11 to 13):
  - On the owner's desktop Helium was the fastest (Speedometer 40.4 against Brave's 37), used about as much memory as Brave, and
    almost no processor on seven heavy pages (0.1 % against 14.6 %).
  - It blocks ads and trackers from the start, and its apt repository keeps it up to date.
  - **On the thin client under Windows that lead did not show:** with a used profile the two were about equal (6.8 % and 7.7 %;
    `docs/phase0-results.md`). Nothing has been measured under Linux yet. `scripts/linux/browser_bench.py` does that, and its
    results may still change this choice.
  - **Netflix in Helium on Linux is not proven.** Since 0.23.1.1 Helium offers to install Widevine itself when a site needs it, so
    the hand-made fixes for older versions should not be needed. One open report, from Fedora, says Netflix shows error NSES-UHX there while
    Chrome plays it (<https://github.com/imputnet/helium/issues/3184>). If it fails on the TV PC, Brave opens those services.
- **Helium, Brave and Chrome** on Linux take the same flags Tenfoot uses on Windows: `--app=<url>`,
  `--start-fullscreen`, `--user-data-dir=<one folder per app>`. Website tiles should work with only path
  changes (`/usr/bin/helium`, `/usr/bin/brave-browser`, `/usr/bin/google-chrome`, Flatpak paths).
- **Firefox** (Debian ships Firefox ESR): no `--app`; kiosk mode (`--kiosk`) and one profile per app with
  `-profile <folder>`. Spike 0.4's Firefox `user.js` (VP9 and AV1 off) is how YouTube is kept on H.264.
- **YouTube H.264 on old graphics:** the same question as on Windows. The brother's PC's graphics decide it;
  check what VA-API decodes (`vainfo`) before choosing. Old Intel and AMD chips decode H.264 but often not
  VP9 or AV1.
- Edge is not part of the Linux plan.
- **Pimersus and Servo are only in the test, not in the plan** (looked up 24 December 2026, not run). Pimersus 4.8.3 is a small window
  around Debian's own WebKitGTK; its package gives the license as "unknown", its page says it may not be used in California, and
  that WebKit has no Widevine as far as we know, so no Netflix. Servo 0.9.0 (11 December 2026) is an engine still in development.

## 5. Setup checks instead of the PowerShell scripts

`Test-Components.ps1` and the `Install-*.ps1` scripts become a small Rust module or shell scripts that:

- find browsers, mpv, Stremio, VacuumTube and the graphics driver (`/usr/bin`, Flatpak, `lspci -k`, `vainfo`);
- offer to install through **apt** (Helium's, Brave's and Chrome's official apt repositories, or Flatpak from Flathub).
  Installing needs root: Setup shows the one command to run, or asks through `pkexec` (a password
  dialog). Never silently.
- check the user is in the `input` group (for remotes and gamepads) and explain how to add it;
- keep the `MISSING: <what>  How to fix: <how>` lines (CLAUDE.md).

## 6. Packaging and updates

| Format | Good | Bad |
|---|---|---|
| **.deb** | Native on Debian; can add the systemd user unit, the Openbox session file and `input` group rules (udev); apt removes it cleanly. | One build per Debian version family; an apt repository is extra work (but not needed: the updater can install a `.deb` file). |
| AppImage | One file, runs anywhere. | Cannot add the session, the udev rules or the user unit by itself. |
| Flatpak | Sandboxed, Flathub. | The sandbox blocks exactly what the daemon must do (other apps' windows, evdev, starting other programs). A poor fit. |

**Recommendation: a .deb**, built on this Windows PC in WSL (Debian or Ubuntu) with `cargo deb`, or in a
Debian 13 container for the exact library versions.

The updater keeps working as it is: the same signed `tenfoot-update.json` (minisign, Ed25519) gains a Linux
entry (the `.deb`'s URL, size and SHA-256). On Linux it downloads and checks the `.deb` the same way and
installs it with `pkexec apt install ./tenfoot.deb` (a password prompt), or, once trusted, through a small
root helper installed with the package. Rollback keeps the previous `.deb` in the cache folder.

### Where each program comes from, so it keeps updating (owner, 17 December 2026; a list, nothing checked yet)

Rule: take everything from a source that updates itself through `apt upgrade` or `flatpak update`, never a
downloaded file that goes stale. Prefer Debian's own packages (slower, but they don't break); use a vendor's repository only
where Debian has no package or only an old one. No Debian testing or unstable sources: they break things.

| Program | Source | Why |
|---|---|---|
| mpv, ffmpeg, VA-API drivers (`mesa-va-drivers`, `intel-media-va-driver`) | Debian main | The player engine. Debian's version is older but stable and gets security fixes. |
| Helium | Helium's apt repository (`helium-bin`, `https://pkg.helium.computer/deb`; read 24 December 2026) | Recommended browser; not in Debian. No official Flatpak. |
| Brave | Brave's apt repository (`brave-browser`) | The backup; not in Debian. |
| Firefox ESR | Debian main | Always there, the last resort. |
| Google Chrome | Google's apt repository (`google-chrome-stable`) | Optional; the package adds its own repository. |
| Steam | Debian `contrib` and `non-free` (`steam-installer`, needs `dpkg --add-architecture i386`) | Steam updates itself after that. |
| Firmware (Wi-Fi, graphics) | Debian `non-free-firmware` | On by default since Debian 12. |
| Fast-moving apps (Jellyfin Media Player, Moonlight, RetroArch, Stremio, Kodi if used) | Flathub | Debian's copies are old; Flatpak updates them without touching the system. They are launched, not controlled closely, so the sandbox doesn't matter. |
| Security fixes | `unattended-upgrades` | Installs Debian's security updates by itself. |
| Tenfoot | Its own signed `.deb` through the updater (above) | |

To check before building: each repository's current address and key, and that Debian 13 still has `steam-installer`.

## 7. Testing

- **Builds:** WSL Ubuntu on this PC compiles and runs the tests that use fakes. A Debian 13 container gives
  the exact versions. GUI tests use Slint's software renderer, as on Windows.
- **Nothing synthetic on the build PC** (CLAUDE.md): the X11 and evdev code is tested against fakes here,
  and for real only on a test machine.
- **Real tests:** on the brother's PC, or a spare PC with Debian 13. A Debian VM can check the session,
  autologin and packaging, but not the remote, the TV or video decoding.
- Every Linux-only result goes into `docs/STATUS.md` marked "needs device test" until it has been run on the
  brother's PC with his remote.

## 8. Milestones, in order

| # | Milestone | Rough size |
|---|---|---|
| 0 | The whole workspace builds and its fake-backed tests pass on Linux (WSL and a Debian container). Fix any Windows-only paths in tests. | 1–2 days |
| 1 | **The UI and the daemon start on Debian with a windowed launcher, and apps launch.** Unix socket IPC, process spawning, browser and mpv paths, `.desktop` app scan. No window control yet. | 3–5 days |
| 2 | Window control on X11: list, raise, fullscreen, the watchdog keeps the app in front; Home comes back. | 4–6 days |
| 3 | Input: keyboards and remotes through evdev, gamepads through gilrs, the hold-for-home and Back rules; the `input` group check. | 3–4 days |
| 4 | Session: the Tenfoot Openbox session, the systemd user unit, LightDM autologin help; Setup's checks and installs. | 3–4 days |
| 5 | Media (MPRIS), network (NetworkManager), voice (cpal), power and display. | 3–5 days |
| 6 | The `.deb`, the updater's Linux entry, rollback. | 2–3 days |
| 7 | Device test on the brother's PC; fixes. | open |

Total: roughly 4 to 6 weeks of agent work, spread over waves like Phase 1 was.

## 9. Open questions for the owner

1. **Xorg + Openbox (recorded choice) or GNOME on Wayland?** The plan assumes Xorg + Openbox as its own
   session. Does the brother use the PC as a normal desktop too (then a separate session he can pick), or is
   it a TV box only?
2. Which graphics chip does the brother's PC have (`lspci | grep -i vga`)? It decides YouTube's codec path.
3. Is he on Debian 13 with GNOME (the default), or another desktop?
4. May Setup ask for his password (`pkexec`) to install Helium, add him to the `input` group and set
   autologin, or should it only show the commands?
5. Updates: is a password prompt for each update acceptable at first, or should the package install a small
   trusted root helper so updates install by themselves like on Windows?
6. One `.deb` for Debian 13 only, or also Ubuntu (more testing)?

## Players to compare on the same thin client under Linux (the owner's research agent, 15 December 2026; nothing run)

mpv as the reference, then QMPlay2 (VA-API is off by default there too), Clapper (under Wayland), Glide, Totem and Parole (all
four GStreamer), and `ffplay -hwaccel vaapi`. Reason: Clapper and QMPlay2's Vulkan failed on the old Windows driver, and Mesa may do
better. Compare with the table in `docs/phase0-results.md`, at least three runs each.
