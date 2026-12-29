# The Tenfoot website

Plain HTML, CSS and two scripts: no build step. To look at it, run `python -m http.server 8793` in this folder
and open `http://127.0.0.1:8793/`. To publish it, upload this folder as it is.

- `tv/`: a real picture of each home screen. `img/`: the built-in screens.
- `page.js`: picking a home screen and a feature. `kit.js`: the download button, and arrow keys, a TV remote and a
  controller, which move the white outline. New buttons and links are found by themselves.
- The film is too big for the repository. It sits in its own project on the same host (`tenfoot-film.derpasticous.com`),
  and `index.html` holds its address. Give a new film a new file name.
- Tenfoot in a web browser (`launcher/web`) has its own project too (`tenfoot-app.derpasticous.com`), because it is
  too big to upload together with this folder. It fetches its fonts for other scripts from `letters/` here.
- The download button shows the visitor's own platform, and its links follow the newest GitHub release by themselves: `kit.js`
  asks GitHub for that release and knows the files by their names (`KIND`). Change `KIND` when a file gets another name. The
  addresses in `index.html` are only for when GitHub doesn't answer.
- After a change to `style.css`, `kit.js` or `page.js`, raise the `?v=` number behind them in `index.html` and `404.html`:
  browsers keep these files for hours, and an old one next to a new one breaks the page.
