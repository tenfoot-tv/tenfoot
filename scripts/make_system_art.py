#!/usr/bin/env python3
"""Draws the pictures of the system screens (Settings, Buttons, Network, Icons,
Add an app, Themes, Setup, the code screen): the image half of the
pipeline.

Original artwork, made by this script and nothing else. Every picture is
static: the launcher never draws a gradient or a blur at run time (plan §6.4).

Usage: python -I scripts/make_system_art.py
Needs Pillow and numpy. Writes into launcher/slint/ui/core/art/:
- fade-neutral.png  the continuation cue (visual redesign §3.5): the Neutral
                    palette's background, from clear at the top to solid at
                    the bottom. A frame stretches it over the bottom of its
                    scrolling area while more content lies below, so the next
                    row peeks out of it instead of being cut off.
- fade-neutral-up.png  the same, upside down: the top of a list that has
                    scrolled, so the row above peeks out too (the setup
                    wizard and Settings; a shell tints both to its own surface).
- fade-neutral-left.png / fade-neutral-right.png  the same turned sideways,
                    for a row that runs past its left or right edge (the
                    Living Room's docks).

The colour is read from launcher/slint/ui/tokens.slint
(`system-color-background`), so the fade always matches the system palette.
"""
import re
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
TOKENS = ROOT / "launcher" / "slint" / "ui" / "tokens.slint"
ART = ROOT / "launcher" / "slint" / "ui" / "core" / "art"


def token_colour(name):
    """An `in property <color> name: #rrggbb;` value from tokens.slint, as RGB."""
    text = TOKENS.read_text(encoding="utf-8")
    m = re.search(r"\b" + re.escape(name) + r":\s*#([0-9a-fA-F]{6})\b", text)
    if not m:
        raise SystemExit(f"{name} not found in {TOKENS}")
    h = m.group(1)
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def fade(rgb, w=8, h=96):
    """Clear at the top to solid at the bottom, eased so the row under it
    still reads in its upper half (smoothstep on alpha)."""
    t = np.linspace(0.0, 1.0, h, dtype=np.float32)
    a = t * t * (3 - 2 * t)
    alpha = (np.clip(a, 0, 1) * 255).astype(np.uint8)
    img = np.zeros((h, w, 4), np.uint8)
    img[..., 0], img[..., 1], img[..., 2] = rgb
    img[..., 3] = alpha[:, None]
    return Image.fromarray(img, "RGBA")


def main():
    ART.mkdir(parents=True, exist_ok=True)
    down = fade(token_colour("system-color-background"))
    down.save(ART / "fade-neutral.png", optimize=True)
    down.transpose(Image.Transpose.FLIP_TOP_BOTTOM).save(ART / "fade-neutral-up.png", optimize=True)
    # Solid at the edge the row runs past, clear towards the row.
    down.transpose(Image.Transpose.ROTATE_90).save(ART / "fade-neutral-right.png", optimize=True)
    down.transpose(Image.Transpose.ROTATE_270).save(ART / "fade-neutral-left.png", optimize=True)
    print("wrote the four fades in", ART)


if __name__ == "__main__":
    main()
