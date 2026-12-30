# Default theme

Assets the default skin and the Living Room shell use (plan §4.8, §9.1). The design direction is in
`DESIGN.md` at the repository root; licences and provenance in `LICENSES.md`.

- `wallpapers/<id>.jpg`: 1920×1080 wallpapers, referenced from a skin as `bundled:<id>`
  (`dusk`, `meadow`, `ocean`, `plum`). `wallpapers/make_wallpapers.py` draws them. `cat` is One row's,
  rendered by `wallpapers/cat_wallpaper.py`.
- Fonts live with the UI in `launcher/ui/src/theme/fonts/` (Atkinson Hyperlegible Next for body text,
  Lexend for display, both SIL OFL 1.1); their provenance is in `LICENSES.md` here.

The theme system (Wave 2, theme agent) resolves `bundled:<id>` to `wallpapers/<id>.jpg` and sets
`--wallpaper-image`. Until it does, the Living Room shell shows `dusk.jpg` directly.
