# The Tenfoot website

Plain HTML, CSS and one script: no build step. To look at it, run `python -m http.server 8793` in this folder
and open `http://127.0.0.1:8793/`. To publish it, upload this folder as it is.

- `tv/`: real pictures of each home screen, one for each app in focus (`<home>-<row>-<column>.webp`).
- `video/tenfoot.mp4`: the film. It is too big for the repository, so copy it in before publishing. The host
  takes files up to 25 MB. Its still picture is `video/tenfoot.jpg`.
- `video/canyon.mp4`: a recording of the Canyon visualizer.
- When a platform is released, change its line in the `platforms` table in `index.html`.
- The download button points at one version's installer: change that link, and its size, with each release.
