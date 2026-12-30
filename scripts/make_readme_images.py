"""Make the README pictures in docs/images/ from the Slint screenshot test.

1. Take the screenshots (software renderer, headless, real apps of this PC
   with the icons Tenfoot finds for them; see that test's header):
     cargo test -p tenfoot-ui --test readme_shots readme_apps -- --ignored
     cargo test -p tenfoot-ui --test readme_shots readme_pictures -- --ignored
     cargo test -p tenfoot-ui --test readme_shots readme_features -- --ignored
   They land in shots/slint/readme/ (gitignored).
2. Run:  python -I scripts/make_readme_images.py
   It writes compressed JPEGs.

The pictures that need a real film, photo or song (film-controls, photo, player,
own-picture, phone-remote, phone-playing, games) are stills of the same screens filmed
with the media named in docs/images/CREDITS.md; this script leaves them alone.

Needs Pillow. Deterministic for the same screenshots.
"""

from __future__ import annotations

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SHOTS = ROOT / "shots" / "slint" / "readme"
OUT = ROOT / "docs" / "images"

# Every home screen, then every other picture: shots/slint/readme/<name>.png
# becomes docs/images/<name>.jpg.
HOMES = [
    "living-room",
    "dock",
    "one-row",
    "lavender",
    "guide",
    "split",
    "split-horizon",
    "horizon-minimal",
    "discover-rail",
    "crossbar",
    "nebula",
    "rainy-window-rain",
    "pop-sticker",
    "blue-bar",
    "estuary",
]
SCREENS = [
    "add-app",
    "add-installed",
    "add-store",
    "add-website",
    "app-logos",
    "background-cat",
    "background-dream",
    "backup",
    "buttons",
    "code",
    "code-asks",
    "computer",
    "files",
    "fit-tv",
    "general",
    "keyboard",
    "lite-mode",
    "living-room-2x",
    "network",
    "now-playing",
    "phone-code",
    "power",
    "radio",
    "resume-film",
    "row-menu",
    "screensaver",
    "settings",
    "setup-look",
    "sleep-timer",
    "sounds",
    "themed-icons",
    "themes",
    "themes-colours",
    "themes-share",
    "tile-menu",
    "tv-box",
    "updates",
    "visualizer-bars",
    "visualizer-canyon",
    "visualizer-dream",
    "visualizer-lights",
    "visualizer-rings",
    "weather",
    "widgets",
]
HERO_WIDTH, WIDTH = 1600, 1200

QUALITY = 85


def load(name: str) -> Image.Image:
    path = SHOTS / name
    if not path.exists():
        sys.exit(f"MISSING: {path}  How to fix: run the screenshot tests (see this script's header)")
    return Image.open(path).convert("RGB")


def save(img: Image.Image, name: str) -> None:
    path = OUT / name
    img.save(path, "JPEG", quality=QUALITY, optimize=True, progressive=True)
    print(f"{name}: {path.stat().st_size // 1024} KB")


def scaled(img: Image.Image, width: int) -> Image.Image:
    height = round(img.height * width / img.width)
    return img.resize((width, height), Image.Resampling.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for name in HOMES + SCREENS:
        save(scaled(load(f"{name}.png"), HERO_WIDTH if name == HOMES[0] else WIDTH), f"{name}.jpg")


if __name__ == "__main__":
    main()
