<div align="center">

<img src="assets/logo/tenfoot-256.png" width="128" height="128" alt="">

# Tenfoot

**A TV home screen for the PC under your TV.**<br>
Made to run well on low-end hardware, and on a gaming desktop too.

**Windows: out now · Linux: beta · Android TV: beta**

[![Latest release](https://img.shields.io/github/v/release/tenfoot-tv/tenfoot?label=release)](https://github.com/tenfoot-tv/tenfoot/releases/latest)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2f6feb)](#install)
[![Licence: GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-3b7d4f)](#licence)
[![Early release](https://img.shields.io/badge/status-early-orange)](ROADMAP.md)

### [Download Tenfoot for Windows](https://github.com/tenfoot-tv/tenfoot/releases/latest)

For 64-bit Windows 10 and 11. About 14 MB, free and open source.<br>
Windows may show a warning, because the installer isn't code-signed yet. Choose **More info**, then **Run anyway**.

<img src="docs/images/living-room.jpg" alt="The Living Room home screen: a large clock and date, a five-day weather forecast, and rows of app tiles." width="100%">

</div>

Open your streaming sites, films, music and games from the couch, with a remote, a gamepad or your phone.
Press Home to come back to Tenfoot.

> **Tenfoot is early.** Most of it has been tested only on development PCs, not on a real TV setup with a
> real remote. The phone remote hasn't been tried on a real phone. Narrator and NVDA support is built in but
> hasn't been tried either. The test on a low-end PC is still to come.

<!-- Platforms: when a version is released, change its line here and in the line under the title. -->
| Platform | |
|---|---|
| **Windows 10 and 11** | [Out now](https://github.com/tenfoot-tv/tenfoot/releases/latest) |
| **Linux** (Debian 13, Ubuntu 24.04 and newer) | [Beta, out now](https://github.com/tenfoot-tv/tenfoot/releases/latest) |
| **Android TV** (8 and newer, 64-bit) | [Beta, out now](https://github.com/tenfoot-tv/tenfoot/releases/latest) |

**Jump to:** [Home screens](#home-screens) · [Looks](#looks) · [Apps](#apps) ·
[Music and radio](#music-and-radio) · [Films](#films) · [Files and photos](#files-and-photos) · [Games](#games) ·
[Remotes and buttons](#remotes-and-buttons) · [Phone remote](#your-phone-as-a-remote) · [Settings](#settings) ·
[Accessibility](#accessibility) · [Install](#install) · [Known limits](#known-limits) ·
[Build from source](#build-from-source)

## Home screens

There are 15, and each is a whole layout of its own. Each keeps its own colors, settings and widgets.
Settings and other pages match the home screen you're using. A new install starts with
the Dock. Living Room is at the top of this page; here are the other 14.

**Dock**

<p>
<img src="docs/images/dock.jpg" alt="Dock: a cat's shadow on a wall, with the apps in a see-through bar along the bottom and the selected one wide." width="410">
</p>

**Living Room, one row** and **Lavender**

<p>
<img src="docs/images/one-row.jpg" alt="Living Room, one row: the clock and weather above large tiles with no panel around them." width="410">
<img src="docs/images/lavender.jpg" alt="Lavender: the chosen app's name written large over a city at dusk, with rows of app names as words." width="410">
</p>

**Guide** and **Split**

<p>
<img src="docs/images/guide.jpg" alt="Guide: a list like a TV guide, with one line per app." width="410">
<img src="docs/images/split.jpg" alt="Split: a misty road photo on the left and the apps in two columns on the right." width="410">
</p>

**Split Horizon** and **Split Horizon Minimal**

<p>
<img src="docs/images/split-horizon.jpg" alt="Split Horizon: tall tiles with geometric artwork under a large clock." width="410">
<img src="docs/images/horizon-minimal.jpg" alt="Split Horizon Minimal: tall plain tiles under a large clock." width="410">
</p>

**Discover Rail** and **Crossbar**

<p>
<img src="docs/images/discover-rail.jpg" alt="Discover Rail: a menu on the left and large illustrated cards." width="410">
<img src="docs/images/crossbar.jpg" alt="Crossbar: a row of categories crossing a column of apps over a red wave." width="410">
</p>

**Nebula** and **Rainy Window** (the rain is optional)

<p>
<img src="docs/images/nebula.jpg" alt="Nebula: northern lights over a lake, a menu on the left and a row of tiles." width="410">
<img src="docs/images/rainy-window-rain.jpg" alt="Rainy Window: rain over a painted city at night, with a row of tiles." width="410">
</p>

**Pop Sticker** and **Blue Bar**

<p>
<img src="docs/images/pop-sticker.jpg" alt="Pop Sticker: tilted, brightly colored tiles on a yellow dotted background." width="410">
<img src="docs/images/blue-bar.jpg" alt="Blue Bar: a classic media center look with a black menu bar across a blue background." width="410">
</p>

**Estuary**, a modern media center look

<p>
<img src="docs/images/estuary.jpg" alt="Estuary: a side menu and rows of square tiles on dark teal." width="410">
</p>

## Looks

### Colors

Each home screen has its own ready-made color sets. Or change any color yourself: the preview shows it live,
you get a warning when text becomes hard to read, and you can undo.

<p>
<img src="docs/images/themes.jpg" alt="Look and colors: small previews of the home screens beside a live preview." width="410">
<img src="docs/images/themes-colours.jpg" alt="The color editor: ready-made sets and a list of colors to change beside a live preview." width="410">
</p>

### Share a look

Share your look as a file or as a short code that starts with `TVL2-`. Theme packs go further: a zip with a
skin, wallpapers, icons and a safe subset of CSS.

<p>
<img src="docs/images/themes-share.jpg" alt="A theme code on the screen, with a button to copy it." width="410">
<img src="docs/images/themed-icons.jpg" alt="The Living Room home screen with every app icon in the same warm color." width="410">
</p>

Themed icons, in the second picture, turn all app icons one color.

### Backgrounds

Use your own picture, or a moving background: rain, Dream, Canyon, or a cat in pixel sunglasses that nods to
the beat. They move only on the home screen, stop after five minutes, and are off in Lite mode.

<p>
<img src="docs/images/own-picture.jpg" alt="The home screen over a photo of three stones on a lake in front of mountains." width="410">
<img src="docs/images/background-cat.jpg" alt="The cat in pixel sunglasses behind the Crossbar home screen." width="410">
<img src="docs/images/background-dream.jpg" alt="The Dream background: glowing green and violet curves behind the home screen." width="410">
</p>

### Screensaver

The Tenfoot logo bounces around and changes color at every wall. It starts after 2, 5 or 10 minutes, and is off
until you turn it on.

<p>
<img src="docs/images/screensaver.jpg" alt="The screensaver: the Tenfoot logo on a black screen." width="410">
</p>

### Widgets and weather

Show, hide and place the clock, date, weather and network widgets. The weather has a five-day forecast from
Open-Meteo.

<p>
<img src="docs/images/widgets.jpg" alt="Home screen widgets: switches and places for each widget." width="410">
<img src="docs/images/weather.jpg" alt="Weather settings: the temperature unit and a search for your town." width="410">
</p>

### Sounds

Tenfoot can make a short sound when you move, choose or go back. Each home screen has its own set. Off until you
turn it on.

<p>
<img src="docs/images/sounds.jpg" alt="The Tenfoot sounds switch in Settings." width="410">
</p>

### Fit to the TV

If your TV cuts off the edges, move the four arrows until you see them all.

<p>
<img src="docs/images/fit-tv.jpg" alt="Fit to TV edges: an arrow in each corner of the screen and a Save button." width="410">
</p>

## Apps

### Add an app

Search a list of 41 TV apps in 7 categories. You can also add apps already on the PC, Store apps, and any
program, shortcut or website. Tenfoot can install programs from its own list and from the Windows app store
(winget).

<p>
<img src="docs/images/add-app.jpg" alt="Add an app: ways to add one, and Tenfoot's own list with search and categories." width="410">
<img src="docs/images/add-installed.jpg" alt="Apps on this PC, each with an Add button." width="410">
<img src="docs/images/add-store.jpg" alt="A search for VLC, with results from Tenfoot's list and the Windows app store." width="410">
<img src="docs/images/add-website.jpg" alt="Add a website: its address, its name and how it opens." width="410">
</p>

### Websites

Websites open full screen in a real browser, such as Edge, Chrome, Brave or Helium. Each one has its own browser
profile, so sign-ins stay apart. For each website you can choose the browser and turn ad blocking on or off. Ad
blocking needs a browser that blocks ads: Helium or Brave.

### Tiles and rows

Press Menu on a tile to rename, move or remove it, change its picture, choose its browser, or keep it open. Rows
can be added, renamed, moved and removed too. Order a row by most used, or show a Recently used row. The usage
count stays on the PC.

<p>
<img src="docs/images/tile-menu.jpg" alt="The tile menu for YouTube, with the browser, ad blocking and keep open choices." width="410">
<img src="docs/images/row-menu.jpg" alt="The row menu: rename, order, move and remove." width="410">
</p>

### App logos

About 3,300 app logos are included and can be searched without internet. You can also use your own picture, or an
online picture search that asks first.

<p>
<img src="docs/images/app-logos.jpg" alt="App logos to choose from: Netflix, YouTube, Spotify, Plex and more." width="410">
</p>

### Going home and switching apps

- Home always brings Tenfoot back. Holding Esc or Back for a second does the same.
- If an app is open, Tenfoot won't open a second one unless the first is set to stay open. To allow that, turn on
  **Keep it open after Home** in its tile menu. Up to two apps can stay open, and their tiles bring them back.
- Tenfoot asks before it closes a game, an app or itself.

A small background service starts, watches and closes the apps.

## Music and radio

Radio, your own music and films play through the free mpv player. Setup offers to add it.

### Now playing

See what's playing on the home screen, with buttons to control it. It works with Spotify, browsers and most
players. Off until you turn it on. There is a full-screen player too.

<p>
<img src="docs/images/now-playing.jpg" alt="The home screen with a card for the song that's playing." width="410">
<img src="docs/images/player.jpg" alt="The full-screen music player with a large album cover." width="410">
</p>

### Internet radio

Browse popular stations, choose a kind of music, or search by name. Save your favorites. You can also play music
from your own folder.

<p>
<img src="docs/images/radio.jpg" alt="Internet radio: a search, kinds of music and a list of stations." width="410">
</p>

### Visualizer

Five pictures move with the music: Canyon, Dream, Lights, Bars and Rings. Change the speed with the remote.

<p>
<img src="docs/images/visualizer-canyon.jpg" alt="Canyon: glowing orange dunes." width="410">
<img src="docs/images/visualizer-dream.jpg" alt="Dream: green and violet curves." width="410">
<img src="docs/images/visualizer-bars.jpg" alt="Bars: orange bars that follow the music." width="410">
<img src="docs/images/visualizer-rings.jpg" alt="Rings: a ring of lines around a music note." width="410">
<img src="docs/images/visualizer-lights.jpg" alt="Lights: soft circles on blue." width="410">
</p>

## Films

Films have Tenfoot's own controls: subtitles, sound, and skipping 10 seconds back or forward. If you stopped
partway, Tenfoot asks whether to resume.

<p>
<img src="docs/images/film-controls.jpg" alt="Tenfoot's controls over the film Big Buck Bunny." width="410">
<img src="docs/images/resume-film.jpg" alt="Continue watching: resume from 42:10 or start over." width="410">
</p>

## Files and photos

Browse folders, drives and USB sticks. Play videos and songs, or look at pictures. Tenfoot only opens your files,
it never changes them.

<p>
<img src="docs/images/files.jpg" alt="A folder with subfolders, pictures, videos and a song." width="410">
<img src="docs/images/photo.jpg" alt="A photo of a palm tree at sunset shown full screen." width="410">
</p>

## Games

See the covers of the Steam games installed on the PC, last played first. Add other game launchers as tiles.

<p>
<img src="docs/images/games.jpg" alt="The games wall: two rows of Steam covers with their names." width="410">
</p>

## Remotes and buttons

Use a remote, a gamepad, a keyboard, a mouse or touch on every screen. Change what each button does. Home always
keeps working. When you need to type, there's an on-screen keyboard.

<p>
<img src="docs/images/buttons.jpg" alt="The Buttons settings: a list of actions for the remote, keyboard and controllers." width="410">
<img src="docs/images/keyboard.jpg" alt="The on-screen keyboard." width="410">
</p>

## Your phone as a remote

Scan the code on the TV and the remote opens in your phone's browser, with nothing to install.

- One large pad: swipe to move, tap for OK, hold for Back, and circle around OK to wind a film. It also moves the
  mouse pointer and scrolls.
- It works inside apps and websites too, with volume buttons and what's playing.
- Open an app from the phone, put your apps in order, or add a website.
- Type on the phone to fill in text on the TV. Tenfoot's own passwords can be typed only on the TV.
- There's an optional Android app for aiming by turning the phone and using its volume keys. With Tenfoot on Windows
  it also connects by itself, once you allow it on the TV.
- The phone and the PC must be on the same home network.
- It's off until you turn it on, and turns off after 10 minutes without use.

<p>
<img src="docs/images/phone-code.jpg" alt="The pairing code on the TV." width="410">
</p>

<p>
<img src="docs/images/phone-remote.jpg" alt="The remote on a phone: one large pad with OK, then Back, Home, Menu, Type and the volume." width="260">
<img src="docs/images/phone-playing.jpg" alt="What's playing on the phone, with its buttons." width="260">
</p>

## Settings

<p>
<img src="docs/images/settings.jpg" alt="The Settings list." width="410">
<img src="docs/images/general.jpg" alt="General settings: starting up, and power and tools." width="410">
</p>

### Setup

Setup has 11 steps, from text size to choosing a home screen. You can skip any of them.

<p>
<img src="docs/images/setup-look.jpg" alt="A setup step: choose a look." width="410">
</p>

### Backup

Save your setup as one file and restore it later. Sign-ins and the settings code are left out.

<p>
<img src="docs/images/backup.jpg" alt="Saving a backup to a drive." width="410">
</p>

### Power and sleep

The power menu can sleep, restart or shut down the PC, or close Tenfoot. Tenfoot asks before each action. A sleep
timer runs for 30, 60 or 90 minutes, for the whole PC or only the screen. When the PC wakes, you're back on the
home screen.

<p>
<img src="docs/images/power.jpg" alt="The power menu." width="410">
<img src="docs/images/sleep-timer.jpg" alt="The sleep timer." width="410">
</p>

### Settings code

Set a 4-digit code and choose what it protects, such as Settings, adding apps or Wi-Fi.

<p>
<img src="docs/images/code.jpg" alt="The keypad for the settings code." width="410">
<img src="docs/images/code-asks.jpg" alt="What asks for the code, with a switch for each." width="410">
</p>

### Shared PC or TV box

On a shared PC, other programs can come in front. On a TV box, Tenfoot stays in front. Go to the desktop without closing Tenfoot. Start
Tenfoot when you sign in. On a PC used only for the TV, TV-only mode makes this Windows
account show only Tenfoot. Tenfoot offers it after a week of use.

<p>
<img src="docs/images/tv-box.jpg" alt="The choice between a shared PC and a TV box." width="410">
</p>

### Wi-Fi and this PC

Join and forget Wi-Fi networks. **This PC** shows what Tenfoot found and what it can add.

<p>
<img src="docs/images/network.jpg" alt="The network screen with a list of Wi-Fi networks." width="410">
<img src="docs/images/computer.jpg" alt="This PC: a list of what Tenfoot uses, and buttons to add what's missing." width="410">
</p>

### Updates

Check for updates yourself, or let Tenfoot check GitHub every day. They install only when you choose, and only if
they carry the project's release signature. You can go back a version, and Tenfoot goes back by itself if a new
version fails to start three times. **What's new** shows what changed.

<p>
<img src="docs/images/updates.jpg" alt="The Updates screen." width="410">
</p>

## Accessibility

- Text has at least 7:1 contrast and labels at least 4.5:1. Tests check this.
- Text size goes from 0.75x to 2x.
- Every screen has one clear focus, so you can see where you are.
- **Less movement** stops things from sliding.

<p>
<img src="docs/images/living-room-2x.jpg" alt="The home screen with text at twice the usual size." width="410">
</p>

## Slow PCs

Tenfoot is a native program built with Rust and Slint, with no web view and no Electron. The screen isn't redrawn
when nothing changes. Lite mode uses simpler pictures and fewer effects, for a PC that still feels slow.

<p>
<img src="docs/images/lite-mode.jpg" alt="The Lite mode switch in Settings." width="410">
</p>

## Install

1. Download `Tenfoot-Setup-<version>.exe` from the
   [latest release](https://github.com/tenfoot-tv/tenfoot/releases/latest).
2. Run it. It installs for your Windows user only.
3. If Windows says "Windows protected your PC", choose **More info**, then **Run anyway**. The installer isn't
   code-signed yet.
4. Start Tenfoot. Setup opens the first time and helps you add apps and choose a home screen.
5. Press **OK** on a tile to open it, and **Home** to come back.

## Known limits

- The installer isn't code-signed, so Windows warns about it.
- The games wall shows only Steam games.
- Voice typing works offline, but only in an optional build. It isn't in the installer.
- Tenfoot won't open a second app while one is open, unless the first is set to stay open.
- Most of 0.2.0 hasn't been tested on a real TV setup with a real remote.

What comes next is in the [roadmap](ROADMAP.md).

## If something goes wrong

Tenfoot keeps a small log on the PC. Logs are not sent anywhere.

| File (in `%APPDATA%\tv-launcher\logs\`) | What it holds |
|---|---|
| `launcherd.log` | What the background service did: apps started and closed, apps that failed, and crashes, with times. Program paths can include your Windows user name. Kept under 1 MB. |
| `launcherd.old.log` | The previous `launcherd.log`, once it grew past 1 MB. |
| `tenfoot.log` | Written only when the Tenfoot screen itself crashes: the error and where it happened. |

The logs don't hold passwords, browsing history or anything inside the browser profiles.

To open the folder, press Windows + R, type `%APPDATA%\tv-launcher\logs` and press Enter. To report a problem,
[open an issue](https://github.com/tenfoot-tv/tenfoot/issues). Issues are public, so read the files before you
attach them. If the screen keeps crashing, Tenfoot switches to a plain safe theme after three crashes in a row.

## Build from source

You need a Windows PC with Rust (stable, MSVC), Node.js and Python 3.

```
npm install                                   once
npm run check                                 every check (Rust, TypeScript, tokens, PowerShell syntax)
cargo run -p tenfoot-ui -- --sample           the home screen with sample apps, no background service
cargo test -p tenfoot-ui --test shots -- --ignored   screenshots of every screen into shots/slint/
npm run dist -- -TenfootOnly -Installer       build Tenfoot and its installer into dist\
```

| Folder | What is in it |
|---|---|
| `launcher/slint/` | The Tenfoot screen (`tenfoot.exe`, Rust and Slint); see its [README](launcher/slint/README.md) |
| `crates/launcherd/` | The background service that starts, watches and closes apps, and `launcherctl` |
| `crates/core/` | Shared code: apps, themes, theme codes, weather, buttons, the app library |
| `installer/` | The NSIS installer |
| `themes/`, `resources/` | Wallpapers, fonts and the app library list |
| `docs/` | [What exists](docs/FEATURES.md), [status](docs/STATUS.md), [releasing](docs/releasing.md), decisions, testing notes |
| `launcher/ui/`, `spikes/` | The older React screen and early trials, kept for reference |

## Contributing

Ideas and bug reports are welcome as [issues](https://github.com/tenfoot-tv/tenfoot/issues). Before changing code,
read [`CONTRIBUTING.md`](CONTRIBUTING.md). Made a look you like? Share its theme code in an issue.

## Support Tenfoot

Tenfoot is free, and nothing in it is locked. If it's useful to you, you can buy the developer a coffee on
[Ko-fi](https://ko-fi.com/derpasticous).

## Licence

Copyright © 2026 the Tenfoot contributors. Tenfoot is free and open source under the
[GNU General Public License, version 3 or later](LICENSE). Use it, change it and share it. If you share or sell a
copy, changed or not, it must stay under the same licence with its source code, keep this notice and say what you
changed. Versions up to 0.1.3 were released under MIT or Apache 2.0. Tenfoot uses [Slint](https://slint.dev) under
the GNU GPL version 3. The fonts and pictures carry their own open licences
([`themes/default/LICENSES.md`](themes/default/LICENSES.md)).

The screenshots are Tenfoot's own screens with made-up songs, folders and networks
([picture credits](docs/images/CREDITS.md)). App names and logos belong to their owners. Tenfoot is not connected
to them.
