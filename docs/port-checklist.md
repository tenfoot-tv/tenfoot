# Tenfoot on Linux and Android TV: every feature, one by one

The aim is the same Tenfoot everywhere. This list follows [`FEATURES.md`](FEATURES.md) line by line, so nothing is
left out quietly. Change a line when its state changes.

- **Tested:** it ran on Linux (Ubuntu 24.04, X11 with Openbox, an invisible test screen on a build PC) or in its
  tests there. Nothing has run on a real TV PC yet: everything still **needs a device test** (`STATUS.md`).
- **Shared:** the same code as on Windows, drawn by the same screens. It builds and starts on Linux, and the screens' own
  tests pass there (26 December, Ubuntu 24.04).
- **Built:** written for Linux, but not seen working yet.
- **Missing:** still to do. **Not possible:** the system does not allow it; the closest match is named.

Android TV (`android-tv-plan.md`): **tested** there means in the Android TV 16 emulator, never on a real TV. "Shared" means
the same screen and code; a step is the plan's. What is missing is left out of its Settings, not shown broken.

## Home screens and looks

| Feature | Linux | Android TV |
|---|---|---|
| Every home screen (14) | Shared; Living Room seen working | Shared |
| Color editor, color sets, theme codes, theme packs | Shared | Shared; step 3 |
| Own picture as the background | Shared | Hidden until step 6 (Android's file picker) |
| Icons in the theme's color | Shared | Shared; step 2 |
| Settings in the look of the home screen | Shared | Shared |
| Tenfoot sounds | **Missing:** the window has no way to play them yet | Missing |
| Widgets: clock, date, weather, network | Tested (weather's connection changed for Linux: built) | Clock, date and network tested; weather built |
| Now playing with its buttons | Tested with a stand-in player; every player that speaks MPRIS (browsers, Spotify, VLC) | Step 5, after the person allows it once |
| Internet radio | Built (needs mpv) | Missing; plays inside the app |
| Music screen, music player | Shared | Shared; step 6 |
| Video controls over a film | Shared script (needs mpv) | Missing; the app needs a player of its own |
| Screensaver, moving backgrounds | Shared | Shared; Android's own screensaver must be off |
| Visualizer | Built; listens through PulseAudio or PipeWire, not heard yet | Not possible for other apps' sound without asking each time; it moves to Tenfoot's own music |
| Files, USB sticks | Tested without a real stick | Step 6 |
| Games (Steam) | Tested with a stand-in Steam folder | Not possible: no Steam games there. Closest: games installed on the TV |
| File picker, music folder | Shared | Step 6 |

## Rows and apps

| Feature | Linux | Android TV |
|---|---|---|
| Rows: add, rename, move, remove; move tiles; most used; recently used | Shared | Shared |
| Add an app: apps already on this computer | Tested: apt, dnf, pacman, AUR, Flatpak, Snap and AppImage, however they were installed. Flatpak is never needed | Tested: the TV's own apps |
| Add an app: Tenfoot's list (Kodi, VLC, Steam and others) | Built: found when installed | Left out: the list holds websites and PC programs |
| Add an app: websites | Built (Helium, Brave, Chrome, Firefox, LibreWolf, Waterfox) | Step 7 |
| Add an app: Store apps | Not possible: no Microsoft Store. Closest: the line above | The TV's own apps |
| Install from the list | **Missing on purpose for now:** the first version lists what is there and shows the system's install command | Opens the store's page |
| Rename, remove, repicture a tile; App logos; Iconify | Shared; an app's own icon tested | Shared; an app's own icon tested |
| Choose a website's browser; ad blocking per website | Built | Not possible per website; the browser's own setting |
| Keep an app open; its tile brings it back; close it | Built | Android keeps apps open itself; closing: opens the app's settings page |
| Start an app full screen, close it, bring home back | Tested as one run, with a program and with an entry from the system's menu | Tested: opens, and Back or Home comes back |

## Control

| Feature | Linux | Android TV |
|---|---|---|
| Remote and keyboard, also while another app is in front | Tested with test keys. X11 cannot see a few rare remote buttons | Only in Tenfoot; elsewhere Android's own Home button |
| Gamepad | Built | Step 2: the arrows arrive, but Slint drops the other gamepad and play/pause buttons |
| Mouse and touch | Shared | Shared |
| Change what each button does | Shared | Only inside Tenfoot |
| Tenfoot's on-screen keyboard | Shared | Shared, or the TV's own |
| The system's on-screen keyboard | Built (Onboard) | The TV's own |
| Voice typing and commands (optional build) | Built: the microphone; the recognizer has not been built there | Missing; the TV's own voice button may do |
| Tenfoot stays in front (TV box) | Built | By being the home app |
| Kiosk lock's other keys (Alt+Tab, the Windows key) | Not possible in someone else's desktop. In Tenfoot's own session there is nothing to lock | Not needed |

## Settings and system

| Feature | Linux | Android TV |
|---|---|---|
| Power menu: sleep, restart, shut down | Built (never pressed on a build PC) | Not possible for an app; the remote's power button |
| Sleep timer for the PC or the screen | Built | The TV's own sleep timer |
| Home after wake | Built | By being the home app |
| Resume a film or start over | Shared (needs mpv) | With the app's own player |
| Save and restore a setup | Shared | Step 3 |
| Fit Tenfoot to the TV edges | Shared | Shared; most TVs do this themselves |
| Phone remote | Built: the page, live typing, now playing, its apps, and pointer, keys, typing and volume in the app in front (only run on an invisible test screen) | Step 8, for Tenfoot itself only |
| Phones that connect by themselves | **Missing:** only where the system itself marks the network private, and Linux has no such mark. The four digits work | Missing, for the same reason |
| Phone remote opens the firewall | Not possible without the administrator's password; Settings says what to check | Not needed |
| Setup wizard | Built: checks browser, mpv and graphics driver, and names the install command | Shorter; step 3 |
| Settings code, number pad | Shared | Step 3 |
| Wi-Fi and network | Built through NetworkManager; cable seen working | Android's own Wi-Fi page |
| Questions before closing; held arrows | Shared | Shared |
| This computer | Built (as the setup wizard) | Step 3 |
| Start at sign-in | Built and tested in its files; no real sign-in tried | By being the home app: built |
| TV-only mode | The Tenfoot session (Openbox) comes with the Debian package. Its script started on an invisible screen; never chosen on a real sign-in screen | By being the home app |
| Go to the desktop | Built | The TV's own home, when Tenfoot is not it |
| Updates and What's new | What's new: shared. Updates: built for the Debian and Ubuntu package, with going back; tested in its rules, a real update still to be tried | Built: Tenfoot updates itself (tried in the emulator); Android has no way back to an older version |
| Text size, Lite mode, focus ring, contrast | Shared | Shared |
| Screen reader names | Shared through AT-SPI, not tried with Orca | TalkBack not tried |

## Build and release

| Feature | Linux | Android TV |
|---|---|---|
| Package | Built: a Debian and Ubuntu package (Debian 13 and Ubuntu 24.04 or newer), installed and run once on Ubuntu 24.04. **Missing:** Fedora, Arch, signed repositories, a plain archive | A test app is built by hand; the store later |
| Notices, dependency check | Shared | Shared |
| Works under Wayland | Not yet: Tenfoot's own X11 session first, then one of its own on Wayland. Inside GNOME or KDE on Wayland it will run with a list of what is off | Not needed |

## The phone app and the port (0.4.0)

- **The hand on the PC** (`PhoneHand`: pointer, wheel, keys, letters): built for Linux with X11's XTEST
  (`crates/launcherd/src/platform/linux/hand.rs`). Letters outside the keyboard's language sit on a spare key for a
  moment. Under Wayland it reaches X11 programs only. The volume goes to PulseAudio or PipeWire.
- **The firewall:** Windows asks once. Fedora's firewall blocks the page by default and only an administrator can open
  it, so Settings has to say so.
- **Phones that connect by themselves** need a way to know that a network is the person's own. NetworkManager's
  connection zones or a question on the TV could give it; until then the door stays closed on Linux.
- **Nothing in the phone app itself:** it finds a TV by address and code, which are the same on every system.

On Android TV the hand can only reach Tenfoot's own screens.
