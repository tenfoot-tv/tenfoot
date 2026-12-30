# Default theme: licences and provenance

Everything in this folder is either original to this project or open-licensed. Nothing is copied from
Microsoft, Google, Apple, Roku or any other company (themes brief §3, PRODUCT.md "Originality").

## Wallpapers (`wallpapers/`)

| File | Used as | Origin |
|---|---|---|
| `dusk.jpg` | `bundled:dusk` (Living Room) | Original. Drawn by `wallpapers/make_wallpapers.py` |
| `meadow.jpg` | `bundled:meadow` | Original. Same script |
| `ocean.jpg` | `bundled:ocean` | Original. Same script |
| `plum.jpg` | `bundled:plum` | Original. Same script |
| `cat.jpg` | `bundled:cat` (One row, the home screen of a new install) | Original. A scene made and rendered for this project by `wallpapers/cat_wallpaper.py` (Blender); the cat is drawn for this project (`cat_wallpaper.json`). No photo, texture or model from anywhere |

`make_wallpapers.py` draws large soft discs in the Material style (gradient fills, soft paper shadows, a little grain)
from fixed colour lists. It uses no source images, no fonts, no third-party artwork and no image
generator. Run it again with `python -I themes/default/wallpapers/make_wallpapers.py` (Pillow and numpy);
the output is deterministic. The script also checks that the clock and status areas stay dark enough for
white text at 7:1, and fails if a wallpaper breaks that.

Licence: the same as this repository's code; the owner may relicense them freely.

## Focus shadow (`launcher/ui/src/shells/living-room/assets/focus-shadow.png`)

Original. Drawn by the same script (a blurred rounded rectangle, black at 55 % opacity). The Living Room
shell shows it under the focused tile, because plan §6.4 allows shadows only as prepared pictures.

## Fonts (`launcher/ui/src/theme/fonts/`)

The launcher's one set of faces, shared by every shell and screen (declared in
`launcher/ui/src/theme/fonts.css`).

| File | Family | Licence |
|---|---|---|
| `atkinson-hyperlegible-next-latin.woff2`, `atkinson-hyperlegible-next-latin-ext.woff2` | Atkinson Hyperlegible Next (variable, weights 200–800), body text | SIL Open Font License 1.1, text in `OFL-atkinson-hyperlegible-next.txt` |
| `lexend-latin.woff2`, `lexend-latin-ext.woff2` | Lexend (variable, weights 100–900), display text | SIL Open Font License 1.1, text in `OFL-lexend.txt` |

- Atkinson Hyperlegible Next: Copyright 2020-2024 The Atkinson Hyperlegible Next Project Authors
  (https://github.com/googlefonts/atkinson-hyperlegible-next), designed for the Braille Institute of America.
  Chosen because it was drawn for readers with low vision (distinct I, l and 1, wide letter shapes).
- Lexend: Copyright 2018 The Lexend Project Authors (https://github.com/googlefonts/lexend), Reserved Font
  Name "RevReading Lexend". Chosen for the clock, temperature and titles: drawn for reading ease, and its
  zero is plain (Atkinson's zero is slashed, which makes a clock read "6:ØØ").

The WOFF2 subsets are the unmodified files Google Fonts serves (latin and latin-ext), fetched with
a font download tool.

## The Lavender home screen (`launcher/slint/ui/screens/lavender/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `fonts/inter-tight-450.ttf`, `fonts/inter-tight-700.ttf` | Inter Tight at weights 450 and 700, Lavender's only face (the owner's design is drawn in a tight geometric sans; Lexend is much wider) | Copyright 2022 The Inter Project Authors (https://github.com/rsms/inter-tight). SIL Open Font License 1.1, text in `fonts/OFL-inter-tight.txt`. Static instances of the variable font from the google/fonts repository (`ofl/intertight`), cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`). Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `fonts/barlow-sc-500.ttf`, `fonts/barlow-sc-600.ttf`, `fonts/barlow-sc-700.ttf` | Barlow Semi Condensed at weights 500, 600 and 700, the Guide's only face (the owner's design is drawn in it) | Copyright 2017 The Barlow Project Authors (https://github.com/jpt/barlow). SIL Open Font License 1.1, text in `fonts/OFL-barlow-semi-condensed.txt`. Static fonts from the google/fonts repository (`ofl/barlowsemicondensed`), cut to the same Latin characters as the bundled Lexend files with fontTools (`subset`), the family name of the 500 and 600 files set to "Barlow Semi Condensed" so all three are one family. Modified (subset, renamed within the family) as the OFL allows; the font has no Reserved Font Name |
| `screens/lavender/backdrop.jpg` | The photo behind the top right of the home screen | "Cityscape Skyline" by Verne Ho, https://stocksnap.io/photo/cityscape-skyline-KDOIQSH4ZW, released under CC0 1.0 (public domain dedication; no attribution required, credited here as thanks). The 960 px download, colour-graded to the purple dusk of the owner's design (a gradient map from night purple to warm light, mixed with the original, highlights compressed so white text keeps 7:1 on any pixel) and saved as a 73 KB JPEG |

## The Split home screen (`launcher/slint/ui/screens/split/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `fonts/figtree-500.ttf`, `fonts/figtree-600.ttf`, `fonts/figtree-700.ttf` | Figtree at weights 500, 600 and 700, Split's sans (the owner's design is drawn in a friendly geometric sans) | Copyright 2022 The Figtree Project Authors (https://github.com/erikdkennedy/figtree). SIL Open Font License 1.1, text in `fonts/OFL-figtree.txt`. Static instances of the variable font from the google/fonts repository (`ofl/figtree`), cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`), the three weights given one family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `fonts/newsreader-600.ttf` | Newsreader at weight 600 and its 72 pt optical size, the serif of the title of what plays | Copyright 2020 The Newsreader Project Authors (https://github.com/productiontype/Newsreader). SIL Open Font License 1.1, text in `fonts/OFL-newsreader.txt`. A static instance of the variable font from the google/fonts repository (`ofl/newsreader`), cut the same way. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `screens/split/backdrop.jpg` | The photo on the left of the home screen | "Misty Mountain" by Free Nature Stock, https://stocksnap.io/photo/misty-mountain-FQK6GNZBAL, released under CC0 1.0 (public domain dedication; no attribution required, credited here as thanks). The 960 px download, cropped to the panel (760 x 1080) and graded towards the cool grey-green of the owner's design (less saturation, a little darker, the warm cast taken out) |

## The Pop Sticker home screen (`launcher/slint/ui/screens/pop-sticker/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `fonts/plus-jakarta-sans-600.ttf`, `fonts/plus-jakarta-sans-700.ttf` | Plus Jakarta Sans at weights 600 and 700, Pop Sticker's words (the owner's design is drawn in it) | Copyright 2020 The Plus Jakarta Sans Project Authors (https://github.com/tokotype/PlusJakartaSans). SIL Open Font License 1.1, text in `fonts/OFL-plus-jakarta-sans.txt`. Static instances of the variable font from the google/fonts repository (`ofl/plusjakartasans`), cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`, no hinting), the two weights given one family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `fonts/space-grotesk-700.ttf` | Space Grotesk at weight 700, Pop Sticker's clock, temperature, app names and key caps | Copyright 2020 The Space Grotesk Project Authors (https://github.com/floriankarsten/space-grotesk). SIL Open Font License 1.1, text in `fonts/OFL-space-grotesk.txt`. A static instance of the variable font from the google/fonts repository (`ofl/spacegrotesk`), cut the same way. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `screens/pop-sticker/dots-*.svg` | The dotted paper's dot, one file per screen size (a tiled picture does not scale) | Drawn for this project (a circle) |

## The Rainy Window home screen (`launcher/slint/ui/screens/rainy-window/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/rainy-window/backdrop.jpg` | The painted town at dusk behind the home screen | Made by the project's owner for Tenfoot (their "dusk city, version 3"), shipped with the project under its licence. Scaled to 1920 x 1080 |
| `screens/rainy-window/rain-far.png`, `screens/rainy-window/rain-near.png` | The two layers of falling rain (the "Falling rain" setting) | Drawn for this project by a script (slanted streaks, after the owner's rain loop) |
| `screens/rainy-window/window-glow.png`, `screens/rainy-window/focus-glow.png` | A window's warm light and the focused tile's glow, drawn once so nothing blurs at run time | Drawn for this project by a script |
| `fonts/plus-jakarta-sans-400.ttf` | Plus Jakarta Sans at weight 400, Rainy Window's clock and weather line | As the 600 and 700 weights above: the google/fonts variable font, instanced and cut the same way. SIL Open Font License 1.1, text in `fonts/OFL-plus-jakarta-sans.txt` |

## The Split Horizon home screens (`launcher/slint/ui/screens/split-horizon/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/split-horizon/art-*.svg` | The five flat pictures on the tiles (arches, rings, steps, dunes, orbits) | The owner's design, redrawn by hand as shapes for this project |
| `screens/split-horizon/symbol-*.svg` | The badge symbols (film, music, games, photos, web) | Drawn for this project after the owner's design |
| `screens/split-horizon/tile-glow.png` | The focused tile's glow, drawn once so nothing blurs at run time | Drawn for this project by a script |
| `fonts/inter-300.ttf`, `fonts/inter-400.ttf`, `fonts/inter-700.ttf` | Inter at weights 300, 400 and 700, Split Horizon's clock and words | Copyright 2020 The Inter Project Authors (https://github.com/rsms/inter). SIL Open Font License 1.1, text in `fonts/OFL-inter.txt`. Static instances of the google/fonts variable font (`ofl/inter`, optical size 14), cut to the same Latin characters as the bundled Plus Jakarta Sans files with fontTools (`instancer`, `subset`, no hinting), the three weights given one family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |

## The Blue Bar home screen (`launcher/slint/ui/screens/blue-bar/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/blue-bar/backdrop.jpg` | The background: round lights on deep blue | Drawn for this project by a script |
| `screens/blue-bar/panel.png` | The card's dark panel | Drawn for this project by a script from measured shades; no original file copied |
| `screens/blue-bar/end-*.svg`, `glass.svg`, `star.svg`, `power.svg`, `search.svg`, `arrow-*.svg`, `key-*.svg`, `fullscreen.svg` | The slanted ends, the light on a chosen button, the icons and arrows | Drawn for this project after the look of a classic media-centre skin; no original file copied |
| `screens/blue-bar/logo.svg` | Tenfoot's icon in white | Tenfoot's own (`assets/logo`) |
| `fonts/roboto-400.ttf`, `fonts/roboto-700.ttf` | Roboto Regular and Bold | Copyright 2011 Google Inc. Apache License 2.0, text in `fonts/APACHE-roboto.txt`. Modified: cut to Latin, Greek and Cyrillic characters with fontTools |

## The Estuary home screen (`launcher/slint/ui/screens/estuary/`, `launcher/slint/ui/fonts/`)

Estuary is Kodi's default skin. Its art is by Team Kodi (https://kodi.tv), from `addons/skin.estuary` of https://github.com/xbmc/xbmc, taken 18 December 2026, under the Creative Commons Attribution-ShareAlike 4.0 licence (https://creativecommons.org/licenses/by-sa/4.0/). The changed files below are passed on under the same licence. Tenfoot is not made or endorsed by Team Kodi; Kodi's name and logo are not used.

| File | What | Origin and licence |
|---|---|---|
| `screens/estuary/menu-*.png` | The side menu's icons | Estuary's `media/icons/sidemenu/` (addons, programs, favourites, tv, movies, music, games). CC BY-SA 4.0, unchanged |
| `screens/estuary/button-power.png`, `button-settings.png`, `button-search.png` | The buttons above the menu | Estuary's `media/icons/power.png`, `settings.png`, `search.png`. CC BY-SA 4.0, unchanged |
| `screens/estuary/round-focus.png`, `shadow.png`, `top-bar.png` | A focused button's disc, the shadow round panels and cards, the top bar's shade | Estuary's `media/buttons/roundbutton-fo.png`, `media/overlays/shadow.png`, `media/frame/InfoBar.png`. CC BY-SA 4.0, unchanged |
| `screens/estuary/shade.png`, `pattern.png` | The background's light and its faint pattern, laid over the skin's colour | Estuary's `extras/backgrounds/primary.jpg` (as a dark see-through layer, made smaller) and `pattern1.png` (as a see-through layer). CC BY-SA 4.0, changed by a script on 18 December 2026 |
| `fonts/noto-sans-400.ttf` | Noto Sans Regular, Estuary's words | Copyright 2015 Google Inc. SIL Open Font License 1.1, text in `fonts/OFL-noto-sans.txt`. Modified: cut to Latin, Greek and Cyrillic characters with fontTools |
| `fonts/roboto-100.ttf` | Roboto Thin, Estuary's clock | Copyright 2011 Google Inc. Apache License 2.0, text in `fonts/APACHE-roboto.txt`. Modified: cut to Latin, Greek and Cyrillic characters with fontTools |

## Interface sounds (`launcher/slint/sounds/`)

| File | What | Origin and licence |
|---|---|---|
| `classic/move.wav`, `classic/ok.wav`, `classic/back.wav`, `classic/notice.wav` | Blue Bar's and Estuary's sounds: move, OK, Back and a notice | By Team Kodi (https://kodi.tv), from `addons/resource.uisounds.kodi` of https://github.com/xbmc/xbmc, where they are `cursor`, `click`, `back` and `notify`. GPL-2.0-or-later, passed on here under GPL-3.0-or-later (`LICENSE`). Renamed, and set to an equal loudness on 16 December 2026. Tenfoot is not made or endorsed by Team Kodi |
| `warm/`, `soft/`, `remote/`, `glass/`, `drops/`, `pop/` (four files each) | The other home screens' sounds | "Interface Sounds (1.0)" by Kenney (www.kenney.nl), CC0 1.0, taken 16 December 2026 from https://opengameart.org/content/interface-sounds. Mixed to mono, shortened and made quieter; which file is which: `launcher/slint/sounds/README.md` |

## The Discover Rail home screen (`launcher/slint/ui/screens/discover-rail/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/discover-rail/art-*.svg` | The seven flat drawn pictures on the cards (tide, beacon, mesa, kites, grid, bars, sunrise) | Drawn for this project (circles, arcs, bands and polygons), after the style of the owner's design, not copied from it |
| `screens/discover-rail/icon-*.svg`, `screens/discover-rail/key-*.svg` | The rail's line icons (apps, compass, recent, TV, film, music, games) and the arrows on the key hints | Drawn for this project (24-unit line drawings) |
| `screens/discover-rail/ambient.png`, `screens/discover-rail/card-glow.png` | The page's soft light and the focused card's glow, drawn once so nothing blurs at run time | Drawn for this project by a script |
| `fonts/mulish-700.ttf` | Mulish at weight 700, Discover Rail's clock, headings and card titles | Copyright 2016 The Mulish Project Authors (https://github.com/googlefonts/mulish). SIL Open Font License 1.1, text in `fonts/OFL-mulish.txt`. Static instance of the google/fonts variable font (`ofl/mulish`), instanced at weight 700 and cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`, no hinting), named with the plain family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `fonts/instrument-sans-400.ttf`, `fonts/instrument-sans-500.ttf` | Instrument Sans at weights 400 and 500, Discover Rail's words and rail | Copyright 2022 The Instrument Sans Project Authors (https://github.com/Instrument/instrument-sans). SIL Open Font License 1.1, text in `fonts/OFL-instrument-sans.txt`. Static instances of the google/fonts variable font (`ofl/instrumentsans`), instanced at weight 400 and 500 and cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`, no hinting), named with the plain family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |
| `fonts/spline-sans-mono-500.ttf` | Spline Sans Mono at weight 500, the key names on Discover Rail's hints | Copyright 2022 The Spline Sans Mono Project Authors (https://github.com/SorkinType/SplineSansMono). SIL Open Font License 1.1, text in `fonts/OFL-spline-sans-mono.txt`. Static instance of the google/fonts variable font (`ofl/splinesansmono`), instanced at weight 500 and cut to the same Latin characters as the bundled Lexend files with fontTools (`instancer`, `subset`, no hinting), named with the plain family name. Modified (instanced and subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |

## The Crossbar home screen (`launcher/slint/ui/screens/crossbar/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/crossbar/icon-*.svg` | The line icons of the columns and their items | From the design the project's owner made for Tenfoot, shipped with the project under its licence |
| `screens/crossbar/glow.png`, `screens/crossbar/disc.png` | The soft light behind the chosen item and the disc of what plays | Drawn for this project by a script after the owner's design |
| `fonts/mplus-1p-400.ttf`, `fonts/mplus-1p-500.ttf` | M PLUS 1p at weights 400 and 500, Crossbar's only face (the owner's design is drawn in it) | Copyright 2016 The M+ Project Authors. SIL Open Font License 1.1, text in `fonts/OFL-mplus-1p.txt`. The google/fonts files (`ofl/mplus1p`) cut to the same Latin characters as the bundled Lexend files with fontTools (`subset`, no hinting). Modified (subset) as the OFL allows; the font keeps its name, which has no Reserved Font Name |

The gradient and the waves behind it are drawn by the program. Its sounds: `launcher/slint/sounds/README.md`.

## The Nebula home screen (`launcher/slint/ui/screens/nebula/`, `launcher/slint/ui/fonts/`)

| File | What | Origin and licence |
|---|---|---|
| `screens/nebula/aurora.jpg`, `screens/nebula/aurora-blur.jpg` | The northern lights over a lake, and the same picture blurred once for the glass | Drawn for this project by a script (curves and noise), after the composition of the owner's design; no photo used |
| `screens/nebula/icon-*.svg` | The menu's line icons (screen, headphones, game controller) and the note | Drawn for this project (24-unit line drawings); the other symbols are Discover Rail's |
| `screens/nebula/tile-glow.png` | The focused tile's glow, drawn once so nothing blurs at run time | Drawn for this project by a script |
| `fonts/alata-400.ttf` | Alata Regular, Nebula's clock | Copyright 2016 The Alata Project Authors (https://github.com/SorkinType/Alata). SIL Open Font License 1.1, text in `fonts/OFL-alata.txt`. From google/fonts (`ofl/alata`), cut to the same Latin characters as the bundled Mulish with fontTools |

The other letters are Instrument Sans, bundled for Discover Rail (above).

## Weather icons, symbols and status icons

Original line drawings in `launcher/ui/src/shells/living-room/icons.tsx` (inline SVG, made for this project).
