# Browser test for a Debian TV PC

`browser_bench.py` measures Helium, Brave, Firefox, Pimersus and Servo the same way, so the Linux plan's browser choice
(`docs/linux-plan.md`, section 4) rests on numbers from the PC itself. It installs nothing and skips a browser that isn't there.

**Run it only on the TV PC.** It needs Python 3 and a signed-in desktop (Wayland or X11). Copy this folder there, then:

```sh
python3 browser_bench.py check        # what is installed and what is missing
python3 browser_bench.py run --try    # a few minutes: does every browser start?
python3 browser_bench.py run          # the real test, about 2 hours, nobody needed
python3 browser_bench.py drm          # does Netflix play? Needs a person and a keyboard
```

- Close every browser first and keep the screen on. Over SSH, start it inside `tmux`, so a lost connection doesn't stop it.
- Helpful extras: `sudo apt install grim vainfo ffmpeg` (pictures, what the graphics chip decodes, the test video).
- A real recording is a harder and fairer video than the made one: `--video FILE.mp4` (720p60 H.264).
- Other choices: `--only helium brave`, `--stages video`, `--rounds 5`, `--path servo=/where/it/is`.

## What it does

Each browser gets a fresh profile and one start that isn't measured (its first start and its ad blocker's lists). Then, for each
round and in a changing order, with 30 seconds to cool down between two starts:

| Step | Settles | Measured |
|---|---|---|
| At rest: one blank page | 30 s | 30 s |
| One ordinary page: Wikipedia | 30 s | 60 s |
| The seven heavy pages of 12 December 2026 at once | 60 s | 60 s |
| A 720p60 H.264 video from the PC itself, muted | 20 s | 60 s |

Results are in `~/tenfoot-browser-test/<date>/`: `summary.md`, `results.csv` (saved after every measurement) and a picture of each
step. The files hold no user name, host name or address, but look at the pictures before sharing them.

## Reading the numbers

- **Memory** is what the browser's processes hold themselves, including what was swapped out. Memory the graphics driver takes is
  not in it; `pc_memory_mb` in the CSV (how much less the whole PC had free) shows that roughly.
- **Processor** is a share of the whole processor: 100 % is every core busy. "Whole PC" adds the desktop's own work of drawing the
  windows, and anything else that runs.
- **Look at the pictures.** A page that shows an error, a cookie question or nothing is cheap and proves nothing.
- Helium, Brave and Firefox run full screen. Pimersus and Servo have no switch for it that we know of, so they get a normal
  window, which is less work in the video step; the "Window" column shows the size.
- Pimersus and Servo are started once per page in the heavy step, because they take one address at a time.
- Hardware decoding stays as each browser ships it.
- Never decide on one round (`docs/phase0-results.md` shows why).

Tests: `python -m unittest discover -s scripts/linux`. Three of them need Linux with a systemd user session; they start small
stand-in programs, never a browser.
