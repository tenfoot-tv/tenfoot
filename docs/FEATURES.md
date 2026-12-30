# Features: what already exists

**Look here before building anything.** One line per feature: what it is, where its code is, and a test that
covers it. If it is listed, change it; don't build a second one. A new feature adds its line in the same commit.
`scripts/check_map.py` fails when a file named here is gone.

Built here means built and tested on a PC, not on every device: `docs/STATUS.md` says what still needs a device
test. What is not built is in `docs/BACKLOG.md`.

## Home screens and looks

| Feature | Code | Test |
|---|---|---|
| Home screens (themes, skins): Dock, No Dock, App Grid, One row, Lavender, Split, Split Horizon, Discover Rail, Crossbar, Nebula, Rainy Window, Pop Sticker, Blue Bar (Kodi style), Estuary (Kodi's Estuary 1:1, `launcher/slint/tests/estuary.rs`) | `launcher/slint/src/screens/mod.rs`, `launcher/slint/ui/screens` | `launcher/slint/tests/behaviour.rs` |
| Color editor, ready-made color sets, theme codes, theme packs | `launcher/slint/src/screens/themes`, `crates/core/src/theme` | `launcher/slint/tests/themes_presets.rs` |
| Own picture as the background | `launcher/slint/src/screens/themes` | `launcher/slint/tests/themes_picture.rs` |
| Icons in the theme's color: Blue Bar's Icon colors, every other home screen's Themed icons (owner, 20 December 2026), in the look's color or one picked (Icon color); a picture the person chose keeps its own | `crates/core/src/icons/tint.rs`, `launcher/slint/src/data.rs`, `launcher/slint/src/screens/themes` | `launcher/slint/tests/blue_bar.rs`, `launcher/slint/tests/tile_pictures.rs` |
| Settings in the look of the home screen in use: each has its own background, colors, fonts and focused row; a color set changes settings too (a shell pack gets the plain one) | `launcher/slint/src/look.rs` (`system_look`, `palette`), `launcher/slint/ui/core/look`, Blue Bar: `launcher/slint/ui/core/glass`, `launcher/slint/src/app/glass.rs` | `launcher/slint/tests/looks.rs`, `launcher/slint/tests/glass.rs` |
| Tenfoot sounds, on or off in Settings, General; each home screen has its own set | `launcher/slint/src/sounds.rs` | `launcher/slint/tests/blue_bar.rs` |
| New installs start on the Dock with the cat picture; whoever used One row before keeps Dusk and the weather's box | `crates/core/src/theme/mod.rs` (`keep_earlier_looks`), `themes/default/wallpapers/cat_wallpaper.py` | `crates/core/src/theme/mod.rs` |
| Dock: the apps in a bar at the bottom, the selected one wide or the same size (setting "Selected app"), the panels see-through or solid (setting "Panels"; see-through gets darker on a bright picture), what plays as a small card in the corner, and the weather with the next hours, "Feels like" and five days in the dock's place | `launcher/slint/ui/screens/dock`, `launcher/slint/src/screens/dock`, `launcher/slint/src/skin.rs` (`panel_needed`) | `launcher/slint/tests/dock.rs` |
| No Dock and App Grid: the Dock's parts laid out two other ways, a row of bare logos under a large clock, and every row as cards on one page | `launcher/slint/ui/screens/no-dock`, `launcher/slint/ui/screens/app-grid`, `launcher/slint/src/screens/no_dock.rs`, `launcher/slint/src/screens/app_grid.rs` | `launcher/slint/tests/dock_kin.rs` |
| App cards in the app's own colours with its bundled logo (Split Horizon, Discover Rail, App Grid); a logo that is already the name stands alone | `crates/core/src/icons/logos.rs` (`card_colors`, `is_wordmark`), `launcher/slint/src/data.rs` | `crates/core/src/icons/logos.rs` |
| A removed home screen hands its people to another one: Living Room to the Dock, Guide to Lavender, Split Horizon Minimal to Split Horizon | `crates/core/src/theme/shells.rs` (`REMOVED_SHELLS`) | `crates/core/src/theme/mod.rs` |
| Hourly weather and "feels like" from Open-Meteo | `crates/core/src/weather.rs`, `launcher/slint/src/data.rs` (`next_hours`) | `crates/core/src/weather.rs` |
| Weather without its box, straight on the picture with a soft shade under it (One row, setting "Weather"; One row comes with it) | `launcher/slint/ui/screens/living-room/screen.slint` (`WeatherCard`, `WeatherShade`), `launcher/slint/src/skin.rs` | `launcher/slint/tests/weather_plain.rs` |
| Widgets: clock, date, weather, network | `launcher/slint/src/core/widgets.rs` | `launcher/slint/tests/ui_settings.rs` |
| Now playing card with play, pause, next, previous, seek, stop | `launcher/slint/src/screens/now_playing.rs`, `crates/launcherd/src/media.rs` | `launcher/slint/tests/blue_bar.rs` |
| Internet radio, the daemon's half: search, favourites, play and stop through a hidden mpv, one sound at a time | `crates/launcherd/src/radio.rs`, `crates/launcherd/src/supervisor/radio.rs`, `crates/launcherd/src/player.rs` | `crates/launcherd/tests/radio.rs` |
| Music screen: now playing, radio (popular, kinds, search), favorites, my music (a list another part fills) | `launcher/slint/src/screens/music/mod.rs`, `launcher/slint/ui/screens/music/` | `launcher/slint/tests/music.rs` |
| Video controls over a film (after the owner's mockup, the music player's feel): "Playing from" the folder, the title, a thin line with both times, subtitles and sound at the left, back to start / 10 s back / play / 10 s on / next in a dark box, information at the right; drawn by mpv from a script; OK pauses and Left/Right go 10 s while hidden | `crates/launcherd/assets/video-controls.lua`, `crates/launcherd/src/player.rs` | `crates/launcherd/src/player.rs` |
| Music player over the whole screen (after the owner's older-Spotify-TV mockup): where it plays from, cover, title, a thin line with both times, previous/play/next in a dark box, the heart for a radio station, the visualizer; after 8 s only the song, larger | `launcher/slint/src/screens/player/`, `launcher/slint/ui/screens/player/` | `launcher/slint/tests/player.rs` |
| Screensaver: the Tenfoot logo, or Bunchie the dog, bouncing on black, the next flat color at every wall (each home screen's setting "Screensaver": off, or either one after 2, 5 or 10 minutes); the next key or mouse move only ends it; never over an app or another screen | `launcher/slint/ui/core/screensaver/`, `launcher/slint/src/app/moving.rs` | `launcher/slint/tests/moving.rs` |
| Moving background behind every home screen: its picture, rain, Dream, Canyon or the vibing cat (our logo's cat in pixel sunglasses nodding to the beat; each home screen's setting "Background"); only on Home, off in Lite mode, asleep after five minutes without a key | `launcher/slint/ui/core/moving/`, `launcher/slint/src/app/moving.rs` | `launcher/slint/tests/moving.rs` |
| Visualizer: music as a full-screen picture (Canyon, Dream, Lights, Bars, Rings; Dream: our own drawing of fractal flames with five colors on Menu) with its speed on the remote, each home screen its own style or off; ‹ › arrows change the speed with a mouse or a finger | `launcher/slint/src/screens/visualiser/`, `launcher/slint/ui/core/visualiser/`, `launcher/slint/ui/screens/visualiser/`, `scripts/make_visualiser_art.py` | `launcher/slint/tests/music.rs` |
| Sound levels for it: 32 bands, bass, middle, highs and beats; the daemon listens to what the PC plays | `crates/core/src/levels.rs`, `crates/launcherd/src/visualiser.rs`, `crates/launcherd/src/supervisor/visualiser.rs` | `crates/launcherd/tests/visualiser.rs` |
| Files: folders, drives and USB sticks; a video full screen in mpv, a song in the background, a picture on the whole screen with Left and Right. Opens only, changes nothing | `launcher/slint/src/screens/files`, `launcher/slint/src/core/browser.rs`, `crates/core/src/files.rs`, `crates/launcherd/src/supervisor/files.rs` | `launcher/slint/tests/files_screen.rs`, `crates/launcherd/tests/files.rs` |
| Games: a wall of the covers of the games on this PC (Steam), last played first; OK plays, Menu closes or takes one off, Choose games says which show. Home keeps a game open | `launcher/slint/src/screens/games`, `crates/core/src/games`, `crates/launcherd/src/supervisor/games.rs` | `launcher/slint/tests/games_screen.rs`, `crates/launcherd/tests/games.rs` |
| The file picker every screen uses for a file or a folder (`Ctx::pick`; Blue Bar: the panel from the right) | `launcher/slint/src/core/picker.rs`, `launcher/slint/src/app/picker.rs`, `launcher/slint/ui/core/picker` | `launcher/slint/tests/files_screen.rs` |
| The music folder (Settings, General), kept for the music screens | `launcher/slint/src/screens/settings/general.rs`, `crates/launcherd/src/supervisor/files.rs` | `launcher/slint/tests/files_screen.rs` |

## Rows and apps

| Feature | Code | Test |
|---|---|---|
| Add, rename, move and remove a row; move a tile along its row or to another row. On Blue Bar: Menu on the row's word | `launcher/slint/src/screens/icons/rows.rs`, `launcher/slint/src/screens/icons/tile_menu.rs`, `crates/launcherd/src/registry.rs` | `launcher/slint/tests/tile_menu.rs` |
| Recently used row; a row ordered by most used | `launcher/slint/src/data.rs`, `launcher/slint/src/screens/icons/rows.rs` | `launcher/slint/tests/tile_menu.rs` |
| Add an app: library, websites, programs, Store apps, install from the list | `launcher/slint/src/screens/add_app`, `crates/launcherd/src/library.rs`, `crates/launcherd/src/packages.rs` | `launcher/slint/tests/add_app.rs` |
| Rename, remove or repicture a tile (Menu button) | `launcher/slint/src/screens/icons` | `launcher/slint/tests/tile_menu.rs` |
| A tile's picture from App logos (Simple Icons, about 3,300, shipped, searched as you type) or found online on Iconify after one question (owner, 20 December 2026) | `crates/core/src/icons/logos.rs`, `crates/core/src/icons/iconify.rs`, `launcher/slint/src/screens/icons/find.rs`, `scripts/make_logo_pack.py` | `launcher/slint/tests/tile_pictures.rs`, `crates/launcherd/tests/run_loop.rs` |
| Choose a website's browser; ad blocking per website | `crates/core/src/browsers.rs`, `launcher/slint/src/screens/icons` | `launcher/slint/tests/tile_menu.rs` |
| Keep an app open when I go Home; its tile brings it back; Close in the tile menu | `crates/launcherd/src/supervisor/background.rs`, `crates/launcherd/src/state.rs`, `launcher/slint/src/screens/icons/tile_menu.rs` | `crates/launcherd/tests/run_loop.rs`, `launcher/slint/tests/tile_menu.rs` |
| Starting an app full screen, closing it, bringing home back | `crates/launcherd/src/supervisor.rs`, `crates/launcherd/src/watchdog.rs` | `crates/launcherd/tests/run_loop.rs` |

## Control

| Feature | Code | Test |
|---|---|---|
| Remote, gamepad, keyboard, mouse and touch on every screen | `launcher/slint/src/core/input.rs`, `crates/launcherd/src/input` | `launcher/slint/tests/contract_keys.rs` |
| Change what each button does | `launcher/slint/src/screens/buttons`, `crates/core/src/buttons.rs` | `launcher/slint/tests/buttons.rs` |
| On-screen keyboard | `launcher/slint/src/core/keyboard.rs` | `launcher/slint/tests/keyboard.rs` |
| Voice typing and commands (optional build) | `crates/launcherd/src/voice`, `crates/core/src/voice.rs` | `launcher/slint/tests/voice.rs` |

## Settings and system

| Feature | Code | Test |
|---|---|---|
| Power menu with confirmation | `crates/launcherd/src/platform/power.rs` | `launcher/slint/tests/power.rs` |
| Sleep timer for this PC or just the screen | `crates/launcherd/src/supervisor/sleep_timer.rs` | `launcher/slint/tests/sleep_timer.rs` |
| Home after wake | `crates/launcherd/src/platform/windows/wake.rs` | `launcher/slint/tests/wake.rs` |
| Resume a local film or start over | `crates/launcherd/src/supervisor/films.rs` | `launcher/slint/tests/resume_film.rs` |
| Save and restore a setup | `crates/core/src/backup.rs` | `launcher/slint/tests/backup.rs` |
| Fit Tenfoot to the TV edges | `launcher/slint/src/screens/themes/mod.rs` | `launcher/slint/tests/fit.rs` |
| Phone remote: buttons, live typing, what is playing | `crates/launcherd/src/supervisor/phone.rs`, `crates/launcherd/assets/phone.html` | `launcher/slint/tests/phone.rs` |
| Phone remote's pad: swipes, hold for Back, the dial that winds a film, a pointer, volume; also inside apps | `crates/launcherd/assets/phone.html`, `crates/launcherd/src/platform/windows/hand.rs`, `crates/launcherd/src/platform/linux/hand.rs` | `scripts/phone-page.mjs`, `crates/launcherd/tests/run_loop.rs` |
| Phone remote's apps: open, reorder, hide, show, add a website; typing into the app in front | `crates/launcherd/src/supervisor/phone_apps.rs`, `crates/launcherd/assets/phone.html` | `scripts/phone-page.mjs`, `crates/launcherd/tests/run_loop.rs` |
| Phone remote wears the TV's home screen: colours and corners | `crates/launcherd/src/supervisor/phone_look.rs`, `crates/launcherd/assets/phone.html` | `phone_look.rs` tests, `scripts/phone-page.mjs` |
| Android app for the phone remote: aiming by turning the phone, volume keys | `phone/android` | `phone/android/app/src/test` |
| Phones that connect by themselves (Android app): allowed once on the TV, encrypted, listed, forgotten, switched off | `crates/launcherd/src/supervisor/phone_door.rs`, `crates/launcherd/src/supervisor/phone_pairs.rs`, `launcher/slint/src/screens/settings/phones.rs`, `phone/android` | `phone.rs` and `phone_door.rs` tests, `launcher/slint/tests/phone.rs`, `phone/android/app/src/test` |
| Setup wizard | `launcher/slint/src/screens/setup`, `crates/launcherd/src/setup.rs` | `launcher/slint/tests/random` |
| Settings code (parental lock, kids) | `crates/core/src/admin.rs`, `launcher/slint/src/screens/settings/code.rs` | `launcher/slint/tests/settings_code.rs` |
| One number pad for every code (phone layout, keys fit their word) | `launcher/slint/ui/core/code.slint` (`NumberPad`) | `launcher/slint/tests/settings_code.rs`, `tests/sizes.rs` |
| Wi-Fi and network | `launcher/slint/src/screens/network`, `crates/launcherd/src/network.rs` | `launcher/slint/tests/network.rs` |
| Asks before closing a game, an app or Tenfoot, or forgetting a Wi-Fi network; focus starts on the safe choice | `launcher/slint/src/screens/icons/tile_menu.rs`, `launcher/slint/src/screens/games`, `launcher/slint/src/screens/network`, `launcher/slint/src/screens/settings` | `launcher/slint/tests/tile_menu.rs`, `launcher/slint/tests/games_screen.rs`, `launcher/slint/tests/network.rs`, `launcher/slint/tests/ui_settings.rs` |
| A held arrow moves at the gamepad's pace (400 ms, then every 120 ms); OK, Back, Home, Menu and Play act once per press; rows stay put under a resting mouse | `launcher/slint/src/core/input.rs`, `launcher/slint/ui/core/focus.slint` | `launcher/slint/tests/held_keys.rs`, `launcher/slint/tests/contract_keys.rs` |
| Weather; "Try again" when it could not be fetched | `crates/core/src/weather.rs` | `launcher/slint/tests/behaviour.rs` |
| This computer: what Tenfoot found on the PC | `launcher/slint/src/screens/settings` | `launcher/slint/tests/this_computer.rs` |
| Start at sign-in; TV-only mode; go to the desktop | `crates/launcherd/src/session.rs`, `crates/launcherd/src/supervisor/desktop.rs` | `crates/launcherd/tests/run_loop.rs` |
| Updates and What's new | `crates/launcherd/src/update`, `crates/core/src/changelog.rs` | `crates/launcherd/tests/update.rs` |
| Text size, Lite mode, focus ring, contrast, screen reader names | `docs/testing.md` | `launcher/slint/tests/contract_text.rs` |

## Build and release

| Feature | Code | Test |
|---|---|---|
| Tenfoot on Linux: the daemon's Linux half and the same TV screen (what works: `docs/port-checklist.md`) | `crates/launcherd/src/platform/linux`, `crates/launcherd/src/input/linux.rs`, `crates/core/src/desktop_entry.rs` | `crates/launcherd/tests/real_linux.rs` |
| The Debian and Ubuntu package, and the Tenfoot session for a TV box | `installer/linux` | |
| Signed updates on Debian and Ubuntu, and going back | `crates/launcherd/src/update/apply.rs`, `crates/launcherd/src/bin/install-update.rs`, `installer/add-package.mjs` | `crates/launcherd/src/update/tests.rs` |
| Tenfoot on Android TV: the TV's own apps, looks, settings, updates (`docs/android-tv-plan.md`) | `launcher/android`, `crates/launcherd/src/platform/android`, `crates/core/src/android.rs` | |
| Third-party notices for the Rust libraries, shipped in `licenses\` | `about.toml`, `resources/licenses/about.hbs`, `scripts/build-dist.ps1` | `npm run notices` (fails on an unknown licence) |
| Dependency check: licences, security advisories, sources | `deny.toml` | `cargo deny check` in `npm run check` |
| Browser comparison on a Debian TV PC: memory, processor, video, protected video | `scripts/linux/browser_bench.py`, `scripts/linux/README.md` | `scripts/linux/test_browser_bench.py` |
| Screenshot compare against the last good set | `scripts/compare_shots.py` | `npm run shots:compare` |
