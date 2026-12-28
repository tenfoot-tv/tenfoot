# The Tenfoot website

Plain HTML, CSS and one script: no build step. To look at it, run `python -m http.server 8793` in this folder
and open `http://127.0.0.1:8793/`. To publish it, upload this folder as it is.

- `tv/`: real pictures of each home screen, one for each app in focus (`<home>-<row>-<column>.webp`).
- The film is too big for the repository. It sits in its own project on the same host (`tenfoot-film.derpasticous.com`), and
  `index.html` holds its address. Give a new film a new file name. Its still picture is `video/tenfoot.jpg`.
- Tenfoot in a web browser (`launcher/web`) has its own project too (`tenfoot-app.derpasticous.com`), because it is
  too big to upload together with this folder.
- `video/canyon.mp4`: a recording of the Canyon visualizer.
- The download button shows the visitor's own platform, and its links follow the newest GitHub release by themselves: `site.js`
  asks GitHub for that release and knows the files by their names (`KIND`). Change `KIND` when a file gets another name. The
  addresses in `index.html` are only for when GitHub doesn't answer.
- Arrow keys, a TV remote and a controller move the white outline (part 6 of `site.js`). New buttons and links are found by
  themselves.
- After a change to `style.css` or `site.js`, raise the `?v=` number behind both in `index.html` and `404.html`: browsers keep
  these files for hours, and an old one next to a new one breaks the page.
