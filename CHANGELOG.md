# Changelog

What changed in each Tenfoot release, newest first, in plain words. Tenfoot shows the section for
its own version in Settings, Updates, What's new (`launcher_core::changelog`), so keep each line short
and about what a person on the sofa notices. A release's notes for the updater go in the
manifest's `notes` (`installer\build.ps1` copies this file's section for the version).

## 0.5.0 (31 December 2026)

- A new home screen, Dock: your apps in a see-through bar along the bottom, and the one you're on opens up wide. In Look and colors you can keep it the same size, or make the bar solid.
- On Dock, the song playing is in the corner: press OK on it for its cover and buttons. Press OK on the weather for the next hours, what it feels like and the next five days.
- A new install starts with Dock on a new picture: a cat's shadow on the wall. If you already use Tenfoot, your home screen and its picture stay as they are.
- Two more home screens. No Dock: a large clock and just the logos of your apps, with nothing behind them; the one you're on grows and shows its name. App Grid: every row on one page, as cards with the logo and the name.
- App cards on Split Horizon and Discover Rail are filled by the app's own logo and colors, in place of drawn pictures.
- Lavender, Split and Pop Sticker are tidied up: even spacing, and your apps' real logos.
- Living Room, Guide and Split Horizon Minimal are gone. If you used one, you get Dock, Lavender or Split Horizon, and your apps and rows stay as they are.
- The weather can sit straight on the picture, with no box behind it: Look and colors, Weather, on One row. It stays easy to read on bright pictures.

## 0.4.0 (28 December 2026)

- The phone remote has one large pad: tap or swipe to move, hold OK for Back, and circle around OK to wind a film.
- Pointer, on the pad: drag to move the mouse pointer on the TV, tap to click, two fingers scroll.
- The phone remote works inside apps and websites too, and has volume buttons.
- Apps, on the phone remote: tap an app to open it on the TV. Edit moves, hides or shows apps and adds a website.
- Type into websites and other apps from the phone.
- The phone remote has a new look: OK is a large yellow disc that never moves, the tabs are under your thumb, and the volume buttons have words.
- The cat at the top of the phone remote shows that it is connected; its empty outline means it is not.
- When the TV goes off, the phone remote says so within seconds, and connects again when the TV is back.
- The phone remote takes on the colours and corners of the TV's home screen, and changes when it does.
- 10 seconds back and forward beside the time, for films and music that can be wound.
- A straight swipe near OK no longer winds the film.
- On Windows, with the Android app Tenfoot Remote: scan the code once, check that both show the same number and press Allow on the TV with its own remote. From then on the app connects by itself, encrypted, on your home network.
- Settings, Phone remote, Paired phones lists those phones: forget one, or switch them all off without forgetting any.
- On a network that Windows marks public, Phone remote says so instead of showing a code that can't work.
- Another screensaver: Bunchie the dog, bouncing like the logo. Choose it at each home screen's "Screensaver".
- Rainy Window has its falling rain on from the start. Switch it off in Themes, Falling rain; Less movement and Lite mode keep it still.
- On Linux, Home after waking and what's playing come back by themselves when the system cuts Tenfoot off for a moment.

## 0.3.0 (26 December 2026)

- Tenfoot for Android TV: one app for Android TV 8 and newer, on TVs with 64-bit Android. Many cheaper boxes and sticks have 32-bit Android and can't install it yet. The home screens, themes, icons and widgets, with the TV's own apps in your rows. What needs a PC, such as the media player and the phone remote, is not part of it.
- Linux and Android TV are betas: they were tested on virtual machines and a simulated TV, not on real devices yet.
- Tenfoot for Linux: a package for Debian 13, Ubuntu 24.04 and newer. The same home screens, themes, settings, music, player and remote control as on Windows, and your apps from the system's own menu.
- On a Linux computer that is only a TV box, choose "Tenfoot" on the sign-in screen and it starts straight into the home screen.
- Tenfoot updates itself on Linux and Android TV too, with the same signed check as on Windows. Linux can also go back to the version before, once it has updated itself twice; Android TV can't.
- Tenfoot's own sounds don't play on Linux and Android TV yet.
- An app you add shows its own picture at once instead of its first letter.
- An app that opens with a small loading window first now fills the screen when its real window comes.

## 0.2.0 (21 December 2026)

- Use your phone as the remote: Settings, Phone remote shows a code to scan on your home network. Arrows, OK, Back and typing work from the phone; the first time, Windows asks once to let it through the firewall (home networks only). It turns off after 10 minutes without use.
- A power menu on every home screen: sleep, restart, shut down or close Tenfoot, each asking first.
- A sleep timer: in 30, 60 or 90 minutes the PC sleeps, or only the screen turns off.
- Back up your setup to one file (Tenfoot.zip) on a USB stick or in a folder, and restore it later. Sign-ins and the settings code stay on this PC.
- A film you stopped asks whether to go on where you left off or start over.
- After the PC wakes, Tenfoot comes back to Home.
- Fit to the TV: move Tenfoot's edges in if your TV cuts off the sides.
- At the largest text, app names and cards that don't fit are never cut in half: Guide, Lavender and Discover Rail show only whole ones, with a small arrow while more follow. Split Horizon gives names two lines.
- At the largest text, One Row keeps the clock, the date and its buttons (the weather becomes a small chip), and Blue Bar shows MAKE IT YOURS in full.
- The date and the temperatures use the clock's clear numbers, so a 0 no longer looks like Ø.
- List screens keep Back and the title at the top while the rows scroll.
- Setup: the buttons' words sit in the middle, step 2's code pad has a Clear key, and steps still to come are easier to tell apart.
- Tile pictures line up in even columns, and the tile color cards always fit the page.
- A picture found online only ever draws itself: it can never open a file or anything else on your PC or network.
- Picking a logo and then a color right away keeps both.
- A tile's picture can now be an app logo: Menu on a tile, App logos, and type a name. About 3,300 logos come with Tenfoot, so they work without internet.
- "Find a picture online" searches a free picture library for a word you type. Tenfoot asks once first; nothing is sent before you say OK.
- Every home screen has "Themed icons": all app icons in the look's color, or in a color you pick. Pictures you chose yourself keep theirs.
- Every system screen got a tidy-up: Settings is one calm panel per page (Network and Buttons too), Setup has the same header on every step and a progress line, and the final check shows what is ready and what is left side by side.
- Every code (Settings code, forgetting Wi-Fi, Setup) uses one phone-style number pad.
- The player's times sit beside the progress line and are easier to read.
- Closing a game, an app or Tenfoot, and forgetting a Wi-Fi network, now ask first; the safe choice is chosen.
- Error messages say what to do next, and the weather has "Try again".
- Holding an arrow moves at a steady pace instead of racing ahead; OK and Back act once per press.
- A mouse resting on the screen no longer scrolls the rows.
- The visualizer has ‹ › arrows to change its speed with a mouse or a finger.
- Estuary's menu no longer covers the apps, and Blue Bar's and Estuary's text is easier to read.
- Some colour sets have slightly darker panels so every letter stays readable.
- A new home screen, Estuary: the modern media-centre look, with your rows in a dark menu with big icons and the chosen row's apps as square cards beside it. Charcoal and green colours too.
- Keep an app open when you go Home, so its music or video can go on and it opens again at once. Press Menu on an app and turn on "Keep open when I go Home"; Close is in the same menu. Two apps can stay open this way.
- Music has its own screen: what's playing, internet radio by kind or by name, your favorite stations, and a place for your own music. Open it in Settings, or under a row called Music on Blue Bar.
- A screensaver: Tenfoot's logo bouncing on black, a new color at every wall. Each home screen's "Screensaver" starts it after 2, 5 or 10 minutes without a key (off by default); the next key only ends it, and it never starts while an app is open.
- A moving background behind any home screen: Settings, the home screen's "Background" picks its picture, rain, Dream, Canyon or the vibing cat: our cat in pixel sunglasses, nodding to the beat of what plays (slowly when nothing does). It moves only on the home screen, never in Lite mode, and stops while an app is open and after five minutes without a key.
- Dream, a new visualizer: soft shapes of light that fold into each other with the music. Choose it with Up and Down in the visualizer; Menu changes its colors.
- Films have Tenfoot's own controls: the folder, the title, how far you are, subtitles and sound, and the play buttons, in the same style as the music player. While they're hidden, OK pauses and Left and Right jump 10 seconds.
- A music player over the whole screen: the cover, the song and how far it is, with previous, play and next in the middle, a heart that keeps a radio station, and the visualizer. After a few seconds only the song shows, larger; any button brings the rest back. Open it from Music, Player.
- The chosen item now has a soft gray fill with a thin white edge instead of a thick ring, on every home screen except the ones that copy another system's look.
- A visualizer turns your music into a moving picture over the whole screen: Canyon, Lights, Bars or Rings. Canyon is a glowing land that your music raises while you fly over it, in eight worlds from lava to dunes. Open it from what's playing; Up and Down change the picture, Left and Right its speed, and Menu the world in Canyon. Each home screen has its own, and can turn it off in Look and colors.
- New: Files. Look through your folders, drives and USB sticks with the remote; OK plays a video full screen, plays a song in the background or shows a picture, and Left and Right show the next one. It is in Settings, and as a tile in Add an app.
- New: Games. A wall with the covers of the games Steam has installed on this PC. OK plays one, Home tucks it away without closing it, and Menu closes it or takes it off the wall. It is in Settings, Games; Add an app puts it on the home screen.
- Choosing a picture, a program or a folder works the same everywhere now, with the folders you know first. On Blue Bar it slides in from the right.
- Settings, General has a Music folder: where your songs are.
- A new home screen, Blue Bar: the classic media-centre look, with your rows as big words on a black bar, the chosen row's apps as cards over it and blue lights behind. Choose it in Settings, Look and colors.
- On Blue Bar, Settings and the pages around it now look like the home screen: dark glass, groups on the left, one line per setting, and the chosen one explained at the bottom. They take the color set too.
- Settings and the pages around it now look like your home screen on every home screen, not only Blue Bar: its own background, colors, letters and highlight. The color set you choose changes them too.
- On Lavender, Guide and Split, the Add an app button shows only while you are on Settings (or when there are no apps yet).
- On Blue Bar, the buttons to add apps and rows and change the look are now under System only. Menu on a row or an app still opens its own choices.
- Blue Bar comes in more colors: Silver, Emerald, Ruby, Violet and Amber, next to its blue. App icons can keep their own colors or all take the theme's. Both are in Settings, Look and colors.
- Blue Bar shows what's playing with buttons next to Search: previous, rewind, pause, stop, forward and next.
- Home pressed in Settings or another screen now starts Blue Bar at its first row again; it stayed on System.
- Blue Bar shows a new row at once, with a card that adds its first app. Press Menu on a row's word to rename, move or remove the row.
- With a settings code on, closing a tile's menu or Add a row brings you back to where you were on the home screen, not to its start.
- Sounds when you move, choose or go back, with their own set on each home screen. Turn "Tenfoot sounds" on in Settings, General.
- A new home screen, Discover Rail: your rows in a rail on the left, the chosen row as big cards of drawn shapes and the next one under it, on deep teal. Choose it in Settings, Look and colors.
- Two new home screens, Split Horizon and Split Horizon Minimal: a large clock over a row of tall tiles, drawn arches, rings, steps, dunes and orbits with a warm glow on one, and plain tiles with nothing else on the other. Choose them in Settings, Look and colors.
- Small app icons, like Netflix's, are no longer stretched and blurry: they show at a size they hold, in the middle of their own background colour.
- Settings now shows a QR code to support Tenfoot on Ko-fi, next to the licence. Nothing is locked and nothing pops up. The licence note, which sat where the remote could not reach, is now on screen too.
- Back from Network, Music, Files or Games returns to the line in Settings you opened, not to the top of the list.
- A new home screen, Crossbar: your rows are icons across the screen and their apps run down through them, over slow waves of light, with your games and music in columns of their own. Nine colors. Choose it in Settings, Look and colors.
- The weather shows a moon after sunset, not a sun.
- A new home screen, Nebula: northern lights over the whole screen, your rows in a glass menu on the left and the chosen row's apps as glass tiles along the bottom. Choose it in Settings, Look and colors.
- A new home screen, Rainy Window: a painted town at dusk behind a dock of your apps, with falling rain if you turn it on in Themes. Choose it in Settings, Look and colors.
- A new home screen, Pop Sticker: bright sticker tiles on dotted yellow paper. Choose it in Settings, Look and colors.
- Tenfoot now recognises LibreWolf and Waterfox: a website tile can open in either, each with its own sign-in.
- Setup's graphics-driver help names your PC's own graphics maker, and opening an app while Tenfoot starts says so plainly.
- Pluto TV plays again: sites that refuse ad blockers open with blocking off, and every website tile's menu has "Block adverts: On/Off".
- Tenfoot now spells "color" the American way everywhere, such as Settings, Look and colors.
- A website tile's menu has a "Browser" choice: Automatic (recommended) or any up-to-date browser on the PC. Each browser keeps its own sign-in.
- When a website opens a pop-up window over itself, Home (or holding Back) now closes the pop-up and brings the site back. Press Home again to go home.
- Website apps no longer open in a browser too old for today's sites (such as a Windows Edge that never updates), which showed a white page or an "externref" error on YouTube, Stremio and others. Tenfoot uses Helium, Brave or another up-to-date browser instead; if there is none, it says how to add one. Setup names the old browser and offers Helium.
- Add an app can install programs from Tenfoot's own list, such as YouTube for TV (VacuumTube), VLC, Kodi and Steam, then adds their tile. Before, it only said to install them first.
- The remote's Home button no longer also opens the web browser. Many remotes send a "browser home" key; Tenfoot now keeps it to itself.
- Tenfoot has moved to github.com/tenfoot-tv/tenfoot. Updates now come from there; copies already installed are redirected there.
- A new logo: a black cat watching a warm yellow screen. It is Tenfoot's icon in the taskbar, on the program, the installer and the README.
- Add an app also looks in the Windows app store: choose an app there and Tenfoot installs it and puts it on the home screen.
- Website apps now prefer Helium, a fast browser that blocks ads, and Setup offers to add it. Apps already signed in with another browser stay with it.
- Choose what Tenfoot does when another program comes in front: let it (a shared PC) or keep the TV screen (a TV box).
- Go to the desktop without closing Tenfoot: from Settings, General, or with Ctrl+Alt+D. Home brings Tenfoot back.
- The Menu button on a tile opens its menu: rename the tile or its row, choose its picture, or remove it from home.
- Add an app can browse for a program's file with the remote, starting in the Start menu and on the desktop.
- The weather says why it is missing, and a town typed with its state or country is found.
- Hold Esc, or a controller's Back, for a second to go home from any app. It can be switched off in Settings, Buttons.
- Tenfoot says when an update is ready to install, and setup asks whether to look for updates every day.
- What's new: these notes, in Settings, Updates.
- Rows your way: move a tile along its row or to another row, add a row, and move or remove a row, from the tile's menu.
- A row can show its most used apps first. Tenfoot counts what you open on this PC and sends it nowhere.
- Your own picture as the background, chosen in Settings, Look and colours.
- Apps can sit at the bottom of the screen, 5 to 8 to a row (Living Room and One row; set in Look and colours).
- Right after adding a website or program, Choose its picture gives its tile a real picture.
- Setup offers Brave (it blocks ads) even when another browser is there, and new websites open in Brave once it is (sites you are signed in to stay in their browser).
- One file browser everywhere: for a program, a tile's picture and the background.
- Two new home screens: Guide (one line per app under its row's name, with the player beside the app that plays) and Split (a photo with what is playing on one side, the apps in two columns on the other).
- A Recently used row (switch it on in Settings, Tiles), and every row, empty ones too, can be renamed, moved or removed there.
- Ready-made colours: three colour sets for each home screen, one press in Look and colours.
- This computer, in Settings: what Tenfoot found on this PC (browsers, players, helpers) and what it can add.
- Now playing shows how far the song has played on Lavender, Guide and Split.
- Small text is bigger, the weather forecast is easier to read, and Living Room's network sign says Wi-Fi, Cable or Offline.
- A tile's name keeps its colour when it is focused and stays readable on every tile colour.
- Screen readers hear when a button is unavailable, which choice is chosen, and the full name of a song or row the screen shortens.
- One Back on each page: menus no longer have a Back of their own.
- Holding Esc or Back no longer goes home while a game is in front; the controller's Back+Start still does.
- Fixes: moving a tile twice quickly moves it twice; a refused change is no longer shown as done; a background picture never replaces another one; an unreadable file is no longer overwritten.
- App logos stand out from their tile: a logo close to its tile's colour sits on a light or dark plate.
- Setup and Themes show a small picture of Guide and Split, and Setup offers Split.
- Updates download on slow connections, and a check that fails is tried again within hours, not a day.
- A new version that keeps failing to start goes back to the one before by itself.
- Turning shell mode on is safe even if the power goes during the "keep these changes?" question.
- Shell mode and setup no longer ask for WebView2, which Tenfoot does not use.
- Wi-Fi joins networks with unusual names and older WPA2 routers.
- "Still open" stays right when an app closes, is renamed, or hands over to another program (Spotify).
- An old forecast starts at today; a dropped link to Tenfoot's service never leaves a screen stuck waiting, shows a song that stopped, or says a change was saved when it was not.
- Delete on the on-screen keyboard removes a whole emoji or accented letter; long theme codes are no longer cut short; voice never types into a password.
- One text size, in Settings, General: Look and colours no longer has its own. If a saved theme had one, your text stays the same size.
- Colours apply as you pick them, like every other setting: no Save button. "Undo colour changes" brings back the colours you had when you opened Look and colours. Your own colours stay one saved theme however many you pick, and a new background picture is never undone by a colour pick.

## 0.1.4 (9 December 2026)

- A town chosen in Settings fetches the forecast at once, instead of up to 30 minutes later.
- A town search that fails says why, instead of looking for good.

## 0.1.3 (9 December 2026)

- Alt+Tab to the desktop is left alone, unless TV-only mode is on.
- Settings, General has "Close Tenfoot and go to the desktop": the window ends and the taskbar comes back.
- After a restart Tenfoot opens at home; setup opens only on the very first start.

## 0.1.2 (9 December 2026)

- Three home screens to choose from: Living Room, Living Room one row and Lavender.
- Now playing: what plays on this PC shows on the home screen, with its buttons. Off unless switched on.
- Installed web apps can be added as tiles that open in your own browser profile.

## 0.1.1 (8 December 2026)

- Lavender, a new home screen, and Living Room in one row.
- A website shortcut becomes a full-screen website tile with its own browser profile.
- App names in every script draw real letters.
- Voice search hears app names better.
- Long names fit on two lines, with the full name said aloud.
- Spotify and other Store apps that hand over to another window are no longer reported as closed.

## 0.1.0 (6 December 2026)

- The first test release: the home screen, apps and websites as tiles, Settings, setup, the remote,
  controller and keyboard, voice search, and signed updates.
