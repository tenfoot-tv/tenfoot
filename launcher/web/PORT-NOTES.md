# The browser build of the interface: notes

Built and opened in headless Chrome on a PC (27 December 2026): phone, foldable, laptop, desktop and ultrawide sizes, keys and
touch. Not tried on a real phone, a TV, Safari or Firefox. Build with `node launcher/web/build.mjs` (about ten minutes);
`node launcher/web/build.mjs --page` only copies the page files again.

## What changed
- `launcher/web`: the crate `tenfoot-web` (empty on other targets). `src/lib.rs` has the exports, `src/page.rs` the calls to
  `window.tenfoot` and the sounds, `src/themes.rs` the theme codes.
- `Cargo.toml` (workspace): the new member and the profile `web`.
- `crates/core`: `clock.rs` (web-time in a browser) and `host.rs` (files: `std::fs` on a PC, `readFile` in a browser).
  reqwest, rustls and ureq, with `HttpFetcher`, `http_get*` and `download_model`, are not in the browser build. `weather::cached`
  only reads `weather.json`. The config folder is `/config`; the catalog, icons and logos come from `/assets`.
- `launcher/slint`: feature `web` (FemtoVG on WebGL 2; Slint's software renderer has no window in a browser). tokio and the
  pipe are left out. Pictures go through `core::pictures::open`, painting threads through `canyon::on_a_thread`. The window
  is never hidden, and the page hears `atHome(bool)`, also for the first home screen.

## The page must
- Answer `readFile("/config/apps/")` (a path that ends in `/`) with a JSON list of the names in that folder, as bytes.
  Without it `load_apps` finds no apps and the home screen has no app tiles.
- Keep pictures in the config folder as `data:image/...;base64,...` text, or answer with their bytes.
- Send `configChanged` after it writes `weather.json`: that reads the forecast again.
- Serve `assets/logos/simple-icons.tsv.gz` as it is, without `Content-Encoding: gzip`.

## Size
- The host takes no file over 25 MiB. The wasm is 22.1 MB (about 7 MB on the way). Two things keep it there: only the decoders
  Slint needs (`image-default-formats` is left out for wasm) and `opt-level = "z"` for `tenfoot-ui` in the profile `web`.

## Known limits, and what may still fail
- Copy and Paste of theme codes ask `navigator.clipboard` inside the key press. It needs https (or localhost), and pasting
  may show the browser's own question. A gamepad press may not count as a press; the screen then says it was refused.
- `wasm-bindgen` and the profile: `strip` stays off because it reads custom sections.
- **Release builds only.** `page/app.js` caps the pixel ratio winit reads at 2, and a debug check in winit may trip on it.
- Any `std::time::Instant`, `SystemTime::now` or `std::thread` left on a path the interface takes: it panics, and the console
  says where. `files.rs` in the core still uses them, for the daemon's work only.
- Names in Chinese, Japanese, Korean, Arabic, Hebrew, Thai or Hindi, and emoji: a browser gives no system fonts. The fonts in
  `ui/fonts` and Slint's own Inter are built in; other letters show as boxes until a font for them is bundled.
- The visualizers paint on the one thread there is. How fast they are has not been measured.
- A tile picture replaced under the same file name can keep its old colors and crop until the page is loaded again: two
  caches in `data.rs` go by the file's change time, which a browser does not have.
- The safe theme and the shell packs are not in this build.
