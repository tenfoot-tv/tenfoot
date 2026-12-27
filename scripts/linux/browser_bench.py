#!/usr/bin/env python3
"""Measures browsers the same way on a Debian TV PC: memory, processor, video, protected video.

    python3 browser_bench.py check      what is installed, what is missing (changes nothing)
    python3 browser_bench.py run --try  every step once and very short, to see that all start
    python3 browser_bench.py run        the real test, 3 rounds, about 2 hours, nobody needed
    python3 browser_bench.py drm        does Netflix play? Needs a person and a keyboard

Run it on the TV PC only, in its own desktop, never on a PC in use for other work. It installs
nothing, closes only what it started, and skips a browser that isn't there. How to read the results: README.md.
"""

import argparse
import csv
import json
import os
import re
import secrets
import shutil
import signal
import statistics
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

CGROUPS = Path("/sys/fs/cgroup")
# The pages of the tests of December 2026 (docs/plan-amendments.md, "Browser choice", items 10 and 12).
ORDINARY = ["https://en.wikipedia.org/wiki/Television"]
HEAVY = ORDINARY + [
    "https://edition.cnn.com/",
    "https://www.reddit.com/",
    "https://github.com/torvalds/linux",
    "https://www.bbc.com/news",
    "https://www.amazon.com/",
    "https://weather.com/",
]
DRM_PAGES = ["https://bitmovin.com/demos/drm/", "https://www.netflix.com/"]
# Stage: seconds to settle, seconds to measure.
STAGES = {"rest": (30, 30), "ordinary": (30, 60), "heavy": (60, 60), "video": (20, 60)}
STAGE_TITLES = {
    "rest": "At rest (one blank page)",
    "ordinary": "One ordinary page (Wikipedia)",
    "heavy": "Seven heavy pages at once",
    "video": "A 720p60 H.264 video playing",
}
COOL_DOWN = 30
LOW_MEMORY_MB = 250
FIELDS = [
    "round", "browser", "version", "stage", "result", "memory_mb", "pc_memory_mb", "load_cpu_s",
    "cpu_pct", "pc_cpu_pct", "shown_fps", "lost_pct", "speed_pct", "window", "temp_c", "clock_mhz", "time",
]  # fmt: skip


@dataclass(frozen=True)
class Browser:
    key: str
    name: str
    kind: str
    commands: tuple
    how: str


BROWSERS = [
    Browser("helium", "Helium", "chromium", ("helium",),
            "add its apt repository, then apt install helium-bin: https://github.com/imputnet/helium-linux"),
    Browser("brave", "Brave", "chromium", ("brave-browser", "brave"),
            "add its apt repository, then apt install brave-browser: https://brave.com/linux/"),
    Browser("firefox", "Firefox", "firefox", ("firefox-esr", "firefox"), "sudo apt install firefox-esr"),
    Browser("pimersus", "Pimersus", "plain", ("pimersus-browser",),
            "its page on SourceForge has a Debian 13 package (project pimersusos). Read first: no license is stated, "
            "and the page says it may not be used in California"),
    Browser("servo", "Servo", "servo", ("servo", "servoshell", "~/servo/servo", "~/servo/servoshell"),
            "unpack servo-x86_64-linux-gnu.tar.gz in your home folder: https://github.com/servo/servo/releases"),
]  # fmt: skip

FIREFOX_PREFS = {
    "browser.aboutwelcome.enabled": False,
    "browser.shell.checkDefaultBrowser": False,
    "browser.sessionstore.resume_from_crash": False,
    "datareporting.policy.dataSubmissionEnabled": False,
    "datareporting.policy.firstRunURL": "",
    "toolkit.startup.max_resumed_crashes": -1,
}


def missing(what, how):
    print(f"MISSING: {what}  How to fix: {how}")


def output(*command):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return done.stdout.strip()


def read(path):
    try:
        return Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


# ---- Starting a browser and counting everything it uses ----


def start_commands(browser, program, profile, urls):
    """The commands that open `urls`. Browsers that take one address at a time get one start per page."""
    if browser.kind == "chromium":
        flags = [
            "--no-first-run", "--no-default-browser-check", "--password-store=basic",
            "--hide-crash-restore-bubble", "--start-fullscreen", f"--user-data-dir={profile}",
        ]  # fmt: skip
        return [[program, *flags, *urls]]
    if browser.kind == "firefox":
        return [[program, "--no-remote", "--profile", str(profile), "--kiosk", *urls]]
    if browser.kind == "servo":
        return [[program, "--config-dir", str(profile), "--window-size", "1280x720", url] for url in urls]
    return [[program, url] for url in urls]


def profile_environment(browser, profile):
    """Pimersus has no switch for a profile folder that we know of, so it gets a home folder of its own."""
    env = dict(os.environ)
    if browser.kind == "plain":
        env["HOME"] = str(profile)
        for name in ("CONFIG", "DATA", "CACHE", "STATE"):
            env[f"XDG_{name}_HOME"] = str(profile / name.lower())
    return env


def cgroup_of(pid):
    found = re.search(r"^0::(/.*)$", read(f"/proc/{pid}/cgroup"), re.M)
    return found.group(1) if found else ""


def children_of(seeds):
    """`seeds` and every process below them."""
    below = {}
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            # The name in brackets may hold spaces: count the fields after it.
            fields = read(f"/proc/{entry}/stat").rpartition(")")[2].split()
            if len(fields) > 1:
                below.setdefault(int(fields[1]), []).append(int(entry))
    found, todo = set(), list(seeds)
    while todo:
        pid = todo.pop()
        if pid not in found:
            found.add(pid)
            todo += below.get(pid, [])
    return found


def scopes():
    return {"/" + str(p.relative_to(CGROUPS)) for p in CGROUPS.glob("user.slice/**/*.scope")}


def key_values(text):
    return {k: int(v) for k, v in re.findall(r"^(\S+) (\d+)$", text, re.M)}


class Running:
    """A started browser. The kernel counts its memory and processor time per control group, which also
    covers sandboxed and finished helper processes. Chromium moves itself to a group of its own after the
    start, so groups that appear for its processes are followed; groups from before are never touched."""

    def __init__(self, commands, env):
        self.before = scopes()
        self.groups = {}
        self.started = []
        for command in commands:
            unit = f"tenfoot-bench-{secrets.token_hex(4)}.scope"
            wrapped = [
                "systemd-run", "--user", "--scope", "--quiet", "--collect", f"--unit={unit}",
                "-p", "CPUAccounting=yes", "-p", "MemoryAccounting=yes", "-p", "TimeoutStopSec=10s", "--", *command,
            ]  # fmt: skip
            self.started.append(
                subprocess.Popen(wrapped, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                 stderr=subprocess.DEVNULL, start_new_session=True)
            )  # fmt: skip
            time.sleep(0.5)
            self.follow()

    def follow(self):
        seeds = {p.pid for p in self.started if p.poll() is None}
        for group in self.groups:
            seeds |= {int(pid) for pid in read(f"{CGROUPS}{group}/cgroup.procs").split()}
        for pid in children_of(seeds):
            group = cgroup_of(pid)
            if group.endswith(".scope") and group not in self.before:
                self.groups.setdefault(group, 0)

    def usage(self):
        """Memory now in bytes (its own, shared between its processes, and swapped out) and processor
        seconds since the start."""
        self.follow()
        memory = 0
        for group in self.groups:
            here = f"{CGROUPS}{group}"
            stat = key_values(read(f"{here}/memory.stat"))
            memory += stat.get("anon", 0) + stat.get("shmem", 0) + int(read(f"{here}/memory.swap.current") or 0)
            # A group that is gone keeps its last count.
            used = key_values(read(f"{here}/cpu.stat")).get("usage_usec", 0)
            self.groups[group] = max(self.groups[group], used)
        return memory, sum(self.groups.values()) / 1e6

    def alive(self):
        self.follow()
        return any(read(f"{CGROUPS}{group}/cgroup.procs").strip() for group in self.groups)

    def stop(self):
        self.follow()
        units = [group.rsplit("/", 1)[1] for group in self.groups]
        for how in ("SIGTERM", "SIGKILL"):
            for unit in units:
                subprocess.run(["systemctl", "--user", "kill", f"--signal={how}", "--", unit], capture_output=True)
            end = time.monotonic() + 10
            while self.alive() and time.monotonic() < end:
                time.sleep(0.5)
            if not self.alive():
                break
        for process in self.started:
            try:
                process.wait(5)
            except subprocess.TimeoutExpired:
                print("  A browser did not close. Close it by hand before going on.")


# ---- The whole PC ----


def pc_times():
    numbers = [int(n) for n in read("/proc/stat").split("\n", 1)[0].split()[1:9]]
    return sum(numbers), numbers[3] + numbers[4]  # all, idle


def pc_free():
    found = re.search(r"MemAvailable:\s+(\d+)", read("/proc/meminfo"))
    return int(found.group(1)) * 1024 if found else 0


def temperature():
    """The hottest sensor in °C, and the average clock in MHz: they tell whether heat slowed a later round."""
    sensors = [*Path("/sys/class/thermal").glob("thermal_zone*/temp"), *Path("/sys/class/hwmon").glob("*/temp*_input")]
    heat = [int(t) / 1000 for t in (read(s).strip() for s in sensors) if t.lstrip("-").isdigit()]
    clocks = [read(p).strip() for p in Path("/sys/devices/system/cpu").glob("cpu*/cpufreq/scaling_cur_freq")]
    clocks = [int(c) / 1000 for c in clocks if c.isdigit()]
    return (round(max(heat)) if heat else "", round(statistics.mean(clocks)) if clocks else "")


# ---- Our own pages: blank, video, protected video ----

PAGE = """<!doctype html><meta charset=utf-8><title>Tenfoot browser test</title>
<style>html,body{margin:0;height:100%%;background:#000;color:#fff;font:28px sans-serif}
video{width:100vw;height:100vh;display:block}main{padding:40px}button{font:inherit;padding:12px 24px}</style>
%s<script>const send=d=>fetch('report',{method:'POST',body:JSON.stringify(d)}).catch(()=>{});%s</script>"""

BLANK = PAGE % ("", "send({blank:1})")

VIDEO = PAGE % (
    "<video src=clip.mp4 autoplay muted loop playsinline></video>",
    """
const v=document.querySelector('video');let played=0,last=0,presented=null;
if(!v.getVideoPlaybackQuality&&v.requestVideoFrameCallback){
  const next=(t,m)=>{presented=m.presentedFrames;v.requestVideoFrameCallback(next)};v.requestVideoFrameCallback(next)}
v.play&&Promise.resolve(v.play()).catch(()=>{});
setInterval(()=>{const now=v.currentTime;played+=now<last?now+(v.duration||0)-last:now-last;last=now;
  const q=v.getVideoPlaybackQuality?v.getVideoPlaybackQuality():null;
  send({at:performance.now()/1000,played,frames:q?q.totalVideoFrames:presented,
    dropped:q?q.droppedVideoFrames:null,window:innerWidth+'x'+innerHeight,error:v.error?v.error.code:0})},1000)""",
)

DRM = PAGE % (
    "<main><h1>Protected video</h1><p id=o>Checking...</p><button onclick=check()>Check again</button></main>",
    """
const o=document.querySelector('#o');
async function check(){let r;try{const a=await navigator.requestMediaKeySystemAccess('com.widevine.alpha',
  [{initDataTypes:['cenc'],videoCapabilities:[{contentType:'video/mp4;codecs="avc1.42E01E"',
  robustness:'SW_SECURE_CRYPTO'}]}]);await a.createMediaKeys();r='ready'}catch(e){r='not ready ('+e.name+')'}
  o.textContent='Widevine is '+r;send({widevine:r})}
check()""",
)


def byte_range(header, size):
    """The (first, last) byte a Range header asks for, or None for the whole file."""
    found = re.fullmatch(r"bytes=(\d*)-(\d*)", header or "")
    if not found or not any(found.groups()):
        return None
    first, last = found.groups()
    if not first:
        return max(0, size - int(last)), size - 1
    return int(first), min(int(last), size - 1) if last else size - 1


class Pages:
    """Serves the pages to this PC only. Every start gets an address of its own, so an old page can't report."""

    def __init__(self, clip=None):
        self.clip = clip
        self.token = ""
        self.reports = []
        pages = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def answer(self, code, body=b"", kind="text/html", extra=()):
                self.send_response(code)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(body)))
                for name, value in extra:
                    self.send_header(name, value)
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(body)

            def do_GET(self):
                _, token, page = (self.path.split("/") + ["", ""])[:3]
                html = {"blank": BLANK, "video": VIDEO, "drm": DRM}.get(page)
                if token != pages.token:
                    self.answer(404)
                elif html:
                    self.answer(200, html.encode())
                elif page == "clip.mp4" and pages.clip:
                    self.send_clip()
                else:
                    self.answer(404)

            do_HEAD = do_GET

            def send_clip(self):
                size = pages.clip.stat().st_size
                wanted = byte_range(self.headers.get("Range"), size)
                if wanted and wanted[0] > wanted[1]:
                    self.answer(416, extra=[("Content-Range", f"bytes */{size}")])
                    return
                first, last = wanted or (0, size - 1)
                self.send_response(206 if wanted else 200)
                self.send_header("Content-Type", "video/mp4")
                self.send_header("Accept-Ranges", "bytes")
                self.send_header("Content-Length", str(last - first + 1))
                if wanted:
                    self.send_header("Content-Range", f"bytes {first}-{last}/{size}")
                self.end_headers()
                if self.command == "HEAD":
                    return
                with open(pages.clip, "rb") as file:
                    file.seek(first)
                    left = last - first + 1
                    try:
                        while left > 0 and (part := file.read(min(left, 1 << 18))):
                            self.wfile.write(part)
                            left -= len(part)
                    except OSError:
                        self.close_connection = True  # the browser had enough

            def do_POST(self):
                body = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 10_000))
                try:
                    data = json.loads(body)
                except ValueError:
                    data = None
                if self.path == f"/{pages.token}/report" and isinstance(data, dict):
                    pages.reports.append(data)
                self.answer(204)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.daemon_threads = True
        self.server.handle_error = lambda *_: None  # a browser that closes mid-answer is normal here
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def open(self, page):
        self.token = secrets.token_hex(8)
        self.reports = []
        return f"http://127.0.0.1:{self.server.server_port}/{self.token}/{page}"


def video_result(first, last):
    """Frames shown a second, percent lost and playing speed between two reports of the video page."""
    seconds = last["at"] - first["at"]
    if seconds <= 0:
        return {}
    result = {"speed_pct": round(100 * (last["played"] - first["played"]) / seconds), "window": last["window"]}
    if None not in (first["frames"], last["frames"]):
        frames = last["frames"] - first["frames"]
        lost = (last["dropped"] or 0) - (first["dropped"] or 0)
        result["shown_fps"] = round((frames - lost) / seconds, 1)
        if last["dropped"] is not None and frames > 0:
            result["lost_pct"] = round(100 * lost / frames, 1)
    return result


# ---- One measurement ----


def measure(browser, program, profile, stage, pages, seconds, picture):
    settle, watch = seconds
    urls = {"ordinary": ORDINARY, "heavy": HEAVY}.get(stage) or [pages.open("video" if stage == "video" else "blank")]
    row = {}
    free_before = pc_free()
    running = Running(start_commands(browser, program, profile, urls), profile_environment(browser, profile))

    def wait(until):
        while time.monotonic() < until:
            time.sleep(1)
            if not running.alive():
                return "closed by itself"
            if pc_free() < LOW_MEMORY_MB << 20:
                return "stopped: the PC ran out of memory"
        return ""

    try:
        problem = wait(time.monotonic() + settle)
        if problem:
            return {"result": problem}
        _, loading = running.usage()
        reports_before = len(pages.reports)
        all_before, idle_before = pc_times()
        begin = time.monotonic()
        samples = []
        for step in range(1, 6):
            problem = wait(begin + watch * step / 5)
            if problem:
                return {"result": problem}
            memory, used = running.usage()
            samples.append((memory, free_before - pc_free()))
        took = time.monotonic() - begin
        all_after, idle_after = pc_times()
        heat, clock = temperature()
        row = {
            "result": "ok",
            "memory_mb": round(statistics.median(m for m, _ in samples) / 2**20),
            "pc_memory_mb": round(statistics.median(p for _, p in samples) / 2**20),
            "load_cpu_s": round(loading, 1),
            "cpu_pct": round(100 * (used - loading) / took / os.cpu_count(), 1),
            "pc_cpu_pct": round(100 * (1 - (idle_after - idle_before) / max(1, all_after - all_before)), 1),
            "temp_c": heat,
            "clock_mhz": clock,
        }
        reports = pages.reports[max(0, reports_before - 1) :]
        if stage == "rest" and not pages.reports:
            row["result"] = "the page did not open"
        if stage == "video":
            if len(reports) > 1:
                row |= video_result(reports[0], reports[-1])
            if row.get("speed_pct", 0) <= 0:
                row["result"] = "the video did not play"
        if picture and shutil.which("grim"):
            subprocess.run(["grim", str(picture)], capture_output=True, timeout=30)
        return row
    finally:
        running.stop()


# ---- What is here ----


def find_program(browser, given):
    for command in [given[browser.key]] if browser.key in given else browser.commands:
        found = shutil.which(os.path.expanduser(command))
        if found:
            return found
    return None


def version_of(program):
    """From the package, because not every browser has a --version that opens no window."""
    package = output("dpkg-query", "-S", os.path.realpath(program)).split(":")[0]
    version = output("dpkg-query", "-W", "-f=${Version}", package) if package else ""
    if not version and Path(program).name.startswith("servo"):
        version = output(program, "--version")
    return version or "unknown"


def connect_to_screen():
    """Lets the test be started over SSH: finds the desktop of the person who is signed in."""
    runtime = os.environ.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    if not (os.environ.get("WAYLAND_DISPLAY") or os.environ.get("DISPLAY")):
        for socket in sorted(Path(runtime).glob("wayland-*")):
            if socket.is_socket():
                os.environ["WAYLAND_DISPLAY"] = socket.name
                break
    return bool(os.environ.get("WAYLAND_DISPLAY") or os.environ.get("DISPLAY"))


def ready():
    """Prints what is missing. False when the test can't run at all."""
    fine = True
    if not connect_to_screen():
        missing("a desktop to open browsers in", "sign in on the TV PC first, as the same user")
        fine = False
    if not (shutil.which("systemd-run") and output("systemctl", "--user", "show", "-p", "Version")):
        missing("systemd's user session", "sudo apt install systemd dbus-user-session, then sign in again")
        fine = False
    here = f"{CGROUPS}/user.slice/user-{os.getuid()}.slice/user@{os.getuid()}.service/cgroup.controllers"
    if not {"cpu", "memory"} <= set(read(here).split()):
        missing("memory and processor counting per program", "start the PC with systemd's default (cgroup v2) settings")
        fine = False
    if not shutil.which("grim"):
        missing("grim, for a picture of each page (the test runs without)", "sudo apt install grim")
    if not shutil.which("vainfo"):
        missing("vainfo, which says what the graphics chip can decode", "sudo apt install vainfo")
    if output("pgrep", "-x", "swayidle"):
        print("NOTE: swayidle is running and may switch the screen off during the test. Close it first.")
    return fine


def open_browsers():
    names = {"helium", "brave", "chrome", "chromium", "firefox", "firefox-esr", "servo", "servoshell"}
    names.add("pimersus-browser"[:15])  # the kernel keeps 15 letters
    return sorted({n for n in (read(p).strip() for p in Path("/proc").glob("[0-9]*/comm")) if n in names})


def make_clip(folder, given):
    if given:
        clip = Path(given).expanduser()
        if clip.is_file():
            return clip
        missing(f"the video {clip}", "check the path given with --video")
        return None
    if not shutil.which("ffmpeg"):
        missing("a video to play", "sudo apt install ffmpeg, or give a 720p60 H.264 file: --video FILE.mp4")
        return None
    print("Making the test video (this takes a few minutes on a slow PC)...")
    clip = folder / "clip.mp4"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=60", "-t", "30",
         "-vf", "noise=alls=20:allf=t", "-c:v", "libx264", "-preset", "veryfast", "-profile:v", "high",
         "-pix_fmt", "yuv420p", "-b:v", "4M", "-maxrate", "5M", "-bufsize", "8M", "-movflags", "+faststart", str(clip)]
    )  # fmt: skip
    return clip if clip.is_file() and clip.stat().st_size else None


def about_pc():
    """Model names only: no host name, user name or address, so the file can be shared."""
    memory = re.search(r"MemTotal:\s+(\d+)", read("/proc/meminfo"))
    lines = [
        re.search(r"PRETTY_NAME=\"?([^\"\n]*)", read("/etc/os-release") + "\nPRETTY_NAME=unknown").group(1),
        "Kernel " + os.uname().release,
        re.search(r"model name\s*:\s*(.*)", read("/proc/cpuinfo") + "\nmodel name: unknown").group(1),
        f"{os.cpu_count()} cores, {round(int(memory.group(1)) / 2**20, 1) if memory else '?'} GB",
    ]
    lines += [line.split(": ", 1)[-1] for line in output("lspci").splitlines() if re.search("VGA|Display|3D", line)]
    lines += [line.strip() for line in output("vainfo").splitlines() if "Driver version" in line or "VLD" in line]
    return lines


# ---- Results ----


def spread(rows, field, unit=""):
    values = [float(r[field]) for r in rows if r.get(field) not in (None, "")]
    if not values:
        return "not known"
    low, middle, high = min(values), statistics.median(values), max(values)
    text = f"{middle:g}{unit}"
    return text if low == high else f"{text} ({low:g}-{high:g})"


def summary(rows, skipped, about):
    lines = ["# Browser test on this PC", "", *(f"- {line}" for line in about), ""]
    lines += ["The middle value of all rounds, with the lowest and highest in brackets.", ""]
    browsers = list(dict.fromkeys(r["browser"] for r in rows if r["browser"] != "nothing"))
    for stage, title in STAGE_TITLES.items():
        of_stage = [r for r in rows if r["stage"] == stage]
        if not any(r["browser"] != "nothing" for r in of_stage):
            continue
        heads = ["Browser", "Memory", "Processor while loading", "Processor after that", "Whole PC"]
        heads += ["Shown a second", "Lost", "Speed", "Window"] if stage == "video" else []
        lines += [f"## {title}", "", "| " + " | ".join(heads) + " |", "|---" * len(heads) + "|"]
        for browser in browsers:
            mine = [r for r in of_stage if r["browser"] == browser]
            good = [r for r in mine if r["result"] == "ok"]
            bad = [r["result"] for r in mine if r["result"] != "ok"]
            if not mine:
                continue
            cells = [browser]
            if good:
                cells += [spread(good, "memory_mb", " MB"), spread(good, "load_cpu_s", " s")]
                cells += [spread(good, "cpu_pct", " %"), spread(good, "pc_cpu_pct", " %")]
                if stage == "video":
                    cells += [spread(good, "shown_fps"), spread(good, "lost_pct", " %"), spread(good, "speed_pct", " %")]
                    cells += [", ".join(sorted({r["window"] for r in good if r.get("window")}))]
            else:
                cells += ["no result"] + [""] * (len(heads) - 2)
            if bad:
                cells[0] += f" ({len(bad)} of {len(mine)} failed: {'; '.join(sorted(set(bad)))})"
            lines.append("| " + " | ".join(cells) + " |")
        lines.append("")
    nothing = [r for r in rows if r["browser"] == "nothing"]
    if nothing:
        lines.append(f"With no browser open the whole PC used {spread(nothing, 'pc_cpu_pct', ' %')} of its processor.")
    heat = [r for r in rows if r.get("temp_c") not in (None, "")]
    if heat:
        lines.append(f"Hottest sensor: {spread(heat, 'temp_c', ' °C')}; clock {spread(heat, 'clock_mhz', ' MHz')}.")
    lines += [f"Skipped: {name} (not installed)." for name in skipped]
    lines += ["", "Look at the pictures before believing a number: a page that shows an error or a question is cheap."]
    return "\n".join(lines) + "\n"


def save_row(path, row):
    """After every measurement, so a crash loses one at most."""
    new = not path.exists()
    with open(path, "a", newline="", encoding="utf-8") as file:
        writer = csv.DictWriter(file, FIELDS, restval="")
        if new:
            writer.writeheader()
        writer.writerow(row)
        file.flush()
        os.fsync(file.fileno())


# ---- The commands ----


def installed(options):
    """The browsers to test with their programs, and the names of those that aren't here."""
    here, absent = {}, []
    for browser in BROWSERS:
        if options.only and browser.key not in options.only:
            continue
        program = find_program(browser, options.path)
        if program:
            here[browser] = program
        else:
            absent.append(browser.name)
            missing(f"{browser.name}, so it is skipped", browser.how)
    return here, absent


def check(options):
    fine = ready()
    here, _ = installed(options)
    for browser, program in here.items():
        print(f"{browser.name}: {version_of(program)} ({program})")
    return 0 if fine and here else 1


def busy():
    names = open_browsers()
    if names:
        print(f"These are open and would spoil the numbers: {', '.join(names)}. Close them, then start again.")
    return bool(names)


def run(options):
    fine = ready()
    here, skipped = installed(options)
    if not fine or not here or busy():
        return 1
    folder = Path(options.out).expanduser() / datetime.now().strftime("%Y-%m-%d-%H%M%S")
    folder.mkdir(parents=True)
    about = about_pc()
    versions = {browser: version_of(program) for browser, program in here.items()}
    about += [f"{browser.name} {version}" for browser, version in versions.items()]
    stages = options.stages or list(STAGES)
    clip = make_clip(folder, options.video) if "video" in stages else None
    if not clip and "video" in stages:
        stages = [s for s in stages if s != "video"]
        print("The video part is left out.")
        about.append("The video part was left out: no video file.")
    pages = Pages(clip)
    rounds = 1 if options.short else options.rounds
    seconds = {stage: (5, 5) if options.short else STAGES[stage] for stage in STAGES}
    cool = 2 if options.short else COOL_DOWN
    if options.short:
        about.append("A very short try-out: the numbers mean nothing.")
    rows = []

    def keep(row):
        row["time"] = datetime.now().strftime("%H:%M:%S")
        rows.append(row)
        save_row(folder / "results.csv", row)
        (folder / "summary.md").write_text(summary(rows, skipped, about), encoding="utf-8")

    profiles = {browser: folder / "profiles" / browser.key for browser in here}
    try:
        time.sleep(cool)
        before = pc_times()
        time.sleep(cool)
        after = pc_times()
        idle = 100 * (1 - (after[1] - before[1]) / max(1, after[0] - before[0]))
        keep({"round": 0, "browser": "nothing", "stage": "rest", "result": "ok", "pc_cpu_pct": round(idle, 1)})
        for browser, program in here.items():
            # A first start sets up the profile and fetches the ad blocker's lists: never measured.
            profiles[browser].mkdir(parents=True)
            if browser.kind == "firefox":
                prefs = (f"user_pref({json.dumps(k)}, {json.dumps(v)});\n" for k, v in FIREFOX_PREFS.items())
                (profiles[browser] / "user.js").write_text("".join(prefs), encoding="utf-8")
            print(f"{browser.name}: first start, not measured")
            measure(browser, program, profiles[browser], "ordinary", pages, seconds["ordinary"], None)
        order = list(here.items())
        for number in range(1, rounds + 1):
            for stage in stages:
                for browser, program in order:
                    time.sleep(cool)
                    print(f"Round {number} of {rounds}, {stage}: {browser.name} ... ", end="", flush=True)
                    picture = folder / f"{number}-{stage}-{browser.key}.png"
                    row = measure(browser, program, profiles[browser], stage, pages, seconds[stage], picture)
                    print(row["result"])
                    keep({"round": number, "browser": browser.name, "version": versions[browser], "stage": stage} | row)
            # Another browser goes first in the next round: heat must not always hit the same one.
            order = order[1:] + order[:1]
    finally:
        shutil.rmtree(folder / "profiles", ignore_errors=True)
        print(f"Results: {folder}")
    print((folder / "summary.md").read_text(encoding="utf-8"))
    return 0


def ask(question, answers):
    while True:
        given = input(f"  {question} [{'/'.join(answers)}] ").strip().lower()
        if given in answers:
            return given


def drm(options):
    """Opens each browser as the person normally uses it, so a sign-in or an allowed Widevine stays."""
    fine = ready()
    here, skipped = installed(options)
    if not fine or not here or busy():
        return 1
    folder = Path(options.out).expanduser()
    folder.mkdir(parents=True, exist_ok=True)
    pages = Pages()
    lines = [f"# Protected video, {datetime.now():%Y-%m-%d %H:%M}", ""]
    lines += ["| Browser | Widevine | Test page | Netflix | Note |", "|---|---|---|---|---|"]
    lines += [f"| {name} | not installed | | | |" for name in skipped]
    for browser, program in here.items():
        print(f"\n{browser.name} opens three pages: our check, a public test page, and Netflix.")
        print("  If it offers to install or allow protected video, say yes, then press Check again on our page.")
        print("  Sign in to Netflix yourself and start any film. Nothing you type there is read by this test.")
        commands = [[program, page] for page in [pages.open("drm"), *DRM_PAGES]]
        if browser.kind in ("chromium", "firefox"):
            commands = [[program, *(page for _, page in commands)]]
        running = Running(commands, dict(os.environ))
        try:
            demo = ask("Did the video on the Bitmovin page play?", ["yes", "no", "skip"])
            netflix = ask("Did a film on Netflix play?", ["yes", "no", "skip"])
            note = input("  Error code or anything odd (Enter for nothing): ").strip().replace("|", "/")
        finally:
            running.stop()
        found = [r["widevine"] for r in pages.reports if "widevine" in r]
        version = version_of(program)
        lines.append(f"| {browser.name} {version} | {found[-1] if found else 'no answer'} | {demo} | {netflix} | {note} |")
        (folder / "protected-video.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n" + "\n".join(lines) + f"\n\nSaved in {folder / 'protected-video.md'}")
    return 0


def program_path(text):
    key, _, path = text.partition("=")
    if key not in {b.key for b in BROWSERS} or not path:
        raise argparse.ArgumentTypeError("write it as servo=/path/to/servo")
    return key, path


def main():
    keys = [b.key for b in BROWSERS]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["check", "run", "drm"])
    parser.add_argument("--only", nargs="+", choices=keys, help="only these browsers")
    parser.add_argument("--stages", nargs="+", choices=list(STAGES), help="only these steps")
    parser.add_argument("--rounds", type=int, default=3, help="3 unless given; never decide on 1")
    parser.add_argument("--try", dest="short", action="store_true", help="one very short round; ignore the numbers")
    parser.add_argument("--video", help="a 720p60 H.264 file to play instead of the made one")
    parser.add_argument("--path", action="append", type=program_path, default=[], metavar="BROWSER=PROGRAM")
    parser.add_argument("--out", default="~/tenfoot-browser-test", help="folder for the results")
    options = parser.parse_args()
    options.path = dict(options.path)
    if sys.platform != "linux":
        missing("Linux", "run this on the Debian TV PC, not here")
        return 1
    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, lambda *_: sys.exit("Stopped."))
    return {"check": check, "run": run, "drm": drm}[options.command](options)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit("Stopped.")
