"""Tests for browser_bench.py: python -m unittest discover -s scripts/linux

The last class starts stand-in programs, never a browser, and needs Linux with a systemd user session.
"""

import subprocess
import sys
import tempfile
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import browser_bench as bench


def linux_session():
    if sys.platform != "linux":
        return False
    return bool(bench.output("systemctl", "--user", "show", "-p", "Version"))


class Commands(unittest.TestCase):
    def test_a_browser_that_takes_one_address_is_started_once_per_page(self):
        by_key = {b.key: b for b in bench.BROWSERS}
        starts = {k: len(bench.start_commands(b, "x", Path("p"), bench.HEAVY)) for k, b in by_key.items()}
        self.assertEqual(starts, {"helium": 1, "brave": 1, "firefox": 1, "pimersus": 7, "servo": 7})


class Numbers(unittest.TestCase):
    def test_range_header(self):
        self.assertIsNone(bench.byte_range(None, 100))
        self.assertEqual(bench.byte_range("bytes=0-", 100), (0, 99))
        self.assertEqual(bench.byte_range("bytes=10-500", 100), (10, 99))
        self.assertEqual(bench.byte_range("bytes=-10", 100), (90, 99))

    def test_video_result(self):
        first = {"at": 10, "played": 5, "frames": 300, "dropped": 0, "window": "1920x1080"}
        last = {"at": 20, "played": 15, "frames": 900, "dropped": 60, "window": "1920x1080"}
        self.assertEqual(
            bench.video_result(first, last),
            {"speed_pct": 100, "window": "1920x1080", "shown_fps": 54.0, "lost_pct": 10.0},
        )

    def test_a_browser_that_counts_no_frames_still_gives_its_speed(self):
        page = {"frames": None, "dropped": None, "window": "1x1"}
        result = bench.video_result({"at": 0, "played": 0} | page, {"at": 10, "played": 5} | page)
        self.assertEqual(result, {"speed_pct": 50, "window": "1x1"})

    def test_summary_names_failures_and_skipped_browsers(self):
        rows = [
            {"browser": "Helium", "stage": "video", "result": "ok", "memory_mb": 100, "shown_fps": 60},
            {"browser": "Helium", "stage": "video", "result": "ok", "memory_mb": 300, "shown_fps": 50},
            {"browser": "Servo", "stage": "video", "result": "the video did not play"},
        ]
        text = bench.summary(rows, ["Pimersus"], ["A PC"])
        self.assertIn("200 MB (100-300)", text)
        self.assertIn("Servo (1 of 1 failed: the video did not play) | no result", text)
        self.assertIn("Skipped: Pimersus", text)


class Server(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        clip = Path(folder.name) / "clip.mp4"
        clip.write_bytes(bytes(range(100)))
        self.pages = bench.Pages(clip)
        self.addCleanup(self.pages.server.server_close)
        self.addCleanup(self.pages.server.shutdown)

    def test_part_of_the_clip(self):
        url = self.pages.open("clip.mp4")
        request = urllib.request.Request(url, headers={"Range": "bytes=10-19"})
        with urllib.request.urlopen(request) as answer:
            self.assertEqual((answer.status, answer.read()), (206, bytes(range(10, 20))))

    def test_a_page_from_an_earlier_start_cannot_report(self):
        old = self.pages.open("blank")
        self.pages.open("blank")
        with self.assertRaises(urllib.error.HTTPError) as refused:
            urllib.request.urlopen(old)
        refused.exception.close()
        urllib.request.urlopen(old.replace("blank", "report"), data=b'{"blank":1}').close()
        self.assertEqual(self.pages.reports, [])


# Holds 100 MB, keeps one core busy, and (like Chromium) has the session move it to a scope of its own.
STAND_IN = """
import os, subprocess, sys, time
if "move" in sys.argv:
    subprocess.run(["busctl", "--user", "call", "org.freedesktop.systemd1", "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager", "StartTransientUnit", "ssa(sv)a(sa(sv))",
        f"app-standin-{os.getpid()}.scope", "fail", "1", "PIDs", "au", "1", str(os.getpid()), "0"],
        check=True, stdout=subprocess.DEVNULL)
    time.sleep(1)
subprocess.Popen([sys.executable, "-c", "import time; b = bytearray(os.urandom(1)) * (100 << 20); time.sleep(99)"
    .replace("import time", "import os, time")], start_new_session=True)
while True: pass
"""


@unittest.skipUnless(linux_session(), "needs Linux with a systemd user session")
class Counting(unittest.TestCase):
    def count(self, *words):
        running = bench.Running([[sys.executable, "-c", STAND_IN, *words]], None)
        try:
            time.sleep(4)
            memory, before = running.usage()
            time.sleep(2)
            _, after = running.usage()
            groups = list(running.groups)
        finally:
            running.stop()
        self.assertFalse(running.alive())
        self.assertAlmostEqual(memory / 2**20, 110, delta=25)
        self.assertAlmostEqual(after - before, 2, delta=0.5)
        return groups

    def test_helpers_are_counted_and_closed(self):
        self.assertEqual(len(self.count()), 1)

    def test_a_browser_that_moves_to_its_own_group_is_followed(self):
        self.assertTrue(any("app-standin-" in group for group in self.count("move")))

    def test_other_programs_are_left_alone(self):
        other = subprocess.Popen(["systemd-run", "--user", "--scope", "--quiet", "sleep", "60"])
        try:
            time.sleep(1)
            self.count()
            self.assertIsNone(other.poll())
        finally:
            other.terminate()
            other.wait()


if __name__ == "__main__":
    unittest.main()
