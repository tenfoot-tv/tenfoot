#!/usr/bin/env python3
"""Draws the pictures of the file browser (ui/core/browser.slint and
ui/core/picker/picker.slint): what kind of thing a row is.

Original artwork, made by this script and nothing else: every shape is a path
below. Two sets, both SVG:
- line-<kind>.svg  thin white lines on a 24-unit grid, drawn like the
                   controls' glyphs (Glyph: the same stroke share, outlines
                   only); the row's colour goes over them (the Files screen,
                   and the picker of most looks)
- art-<kind>.svg   the same things lit and in colour on a 128-unit grid (the
                   glass look's picker: its rows and its preview)

Usage: python -I scripts/make_files_art.py
Writes into launcher/slint/ui/core/files/.
"""
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "launcher" / "slint" / "ui" / "core" / "files"

LINES = {
    "folder": "M2.5 19V5.5H9L11 8H21.5V19Z",
    "up": "M12 20V5M5.5 11.5L12 5L18.5 11.5",
    "video": "M4 4.5H20A1.5 1.5 0 0 1 21.5 6V18A1.5 1.5 0 0 1 20 19.5H4A1.5 1.5 0 0 1 2.5 18V6A1.5 1.5 0 0 1 4 4.5Z|M10 8.7V15.3L15.6 12Z",
    "music": "M9 17.5V5.5L20 3V15.5|M9 17.5A3 2.5 0 1 1 3 17.5A3 2.5 0 1 1 9 17.5Z|M20 15.5A3 2.5 0 1 1 14 15.5A3 2.5 0 1 1 20 15.5Z",
    "picture": "M3.5 5H20.5V19H3.5ZM3.5 16L9 10.5L13 14.5L15.5 12L20.5 17M17.5 8.75A1.5 1.5 0 1 1 14.5 8.75A1.5 1.5 0 1 1 17.5 8.75Z",
    "program": "M2.5 4.5H21.5V19.5H2.5ZM2.5 8.8H21.5|M4.6 6.2H6.1V7.2H4.6ZM7.2 6.2H8.7V7.2H7.2Z",
    "drive": "M2.5 13.5H21.5M2.5 13.5L5.8 5.4A1.5 1.5 0 0 1 7.2 4.5H16.8A1.5 1.5 0 0 1 18.2 5.4L21.5 13.5V18A1.5 1.5 0 0 1 20 19.5H4A1.5 1.5 0 0 1 2.5 18V13.5Z|M5.7 16.5A0.9 0.9 0 1 1 7.5 16.5A0.9 0.9 0 1 1 5.7 16.5ZM8.9 16.5A0.9 0.9 0 1 1 10.7 16.5A0.9 0.9 0 1 1 8.9 16.5Z",
    "usb": "M8.5 9H15.5V20A1.5 1.5 0 0 1 14 21.5H10A1.5 1.5 0 0 1 8.5 20ZM9.7 9V2.8H14.3V9|M11 5H11.9V6.6H11ZM12.6 5H13.5V6.6H12.6Z",
}


def line(d):
    outline, *filled = d.split("|")
    parts = f'<path d="{outline}" fill="none" stroke="#fff" stroke-width="1.92" stroke-linejoin="round" stroke-linecap="round"/>'
    parts += "".join(f'<path d="{f}" fill="#fff"/>' for f in filled)
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{parts}</svg>\n'


def ramp(name, *stops, across=False):
    end = 'x2="1" y2="0"' if across else 'x2="0" y2="1"'
    body = "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
    return f'<linearGradient id="{name}" x1="0" y1="0" {end}>{body}</linearGradient>'


BLUE = ramp("b", (0, "#8ad4ff"), (0.48, "#2f97e0"), (0.52, "#1878c4"), (1, "#0b4f93"))
BACK = ramp("k", (0, "#2f86c8"), (1, "#0a3c70"))
STEEL = ramp("s", (0, "#f4f7fa"), (0.5, "#b9c3cc"), (1, "#7d8892"))
DARK = ramp("d", (0, "#4a525b"), (0.5, "#262b31"), (1, "#14171a"))
RED = ramp("r", (0, "#ff9a8a"), (0.48, "#dd3a2c"), (0.52, "#c02418"), (1, "#7e120b"))
SKY = ramp("y", (0, "#2f8fe0"), (1, "#bfe6ff"))
SHINE = '<linearGradient id="w" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".75"/><stop offset="1" stop-color="#fff" stop-opacity=".05"/></linearGradient>'


def frame(x, y, turn):
    return (
        f'<g transform="rotate({turn} 64 64)"><path d="M{x} {y}h72v60h-72Z" fill="url(#s)" stroke="#5c6670" stroke-width="1.5"/>'
        f'<path d="M{x + 6} {y + 6}h60v48h-60Z" fill="url(#y)"/>'
        f'<path d="M{x + 6} {y + 54}v-14l17 -17l14 14l9 -8l20 19v6Z" fill="#2f7a3a"/>'
        f'<circle cx="{x + 53}" cy="{y + 18}" r="6" fill="#fff3b0"/></g>'
    )


ART = {
    "folder": (
        BLUE + BACK + SHINE,
        '<path d="M10 30a6 6 0 0 1 6-6h30l10 11h56a6 6 0 0 1 6 6v59H10Z" fill="url(#k)" stroke="#072c52" stroke-width="2"/>'
        '<path d="M22 46h84v40H22Z" fill="#eaf4fb"/>'
        '<path d="M6 54a5 5 0 0 1 5-5h106a5 5 0 0 1 5 5l-4 46a6 6 0 0 1-6 5H16a6 6 0 0 1-6-5Z" fill="url(#b)" stroke="#0a3c70" stroke-width="2"/>'
        '<path d="M9.500 55a3 3 0 0 1 3-3h103a3 3 0 0 1 3 3l-1.600 18Q64 86 11 73Z" fill="url(#w)" opacity=".7"/>',
    ),
    "up": (
        BLUE + SHINE,
        '<path d="M64 12L106 58H82V94H46V58H22Z" fill="url(#b)" stroke="#d9f0ff" stroke-width="4" stroke-linejoin="round"/>'
        '<path d="M64 19L96 54H78V62Q64 68 50 62V54H32Z" fill="url(#w)" opacity=".7"/>'
        '<path d="M22 104H106V116H22Z" fill="url(#b)" stroke="#d9f0ff" stroke-width="3" stroke-linejoin="round"/>',
    ),
    "video": (
        DARK + SKY + SHINE,
        '<path d="M14 24H114V104H14Z" fill="url(#d)" stroke="#9fb0bd" stroke-width="2"/>'
        + "".join(f'<path d="M{x} {y}h8v9h-8Z" fill="#e8eef2"/>' for x in (20, 100) for y in (30, 45, 60, 75, 90))
        + '<path d="M34 30H94V61H34ZM34 67H94V98H34Z" fill="url(#y)"/>'
        '<path d="M34 61V50L50 38L64 51L74 44L94 61ZM34 98V87L50 75L64 88L74 81L94 98Z" fill="#23557c"/>'
        '<path d="M14 24H114V50Q64 66 14 58Z" fill="url(#w)" opacity=".35"/>',
    ),
    "music": (
        BLUE + DARK + SHINE,
        '<circle cx="64" cy="64" r="52" fill="url(#d)" stroke="#9fb0bd" stroke-width="3"/>'
        '<circle cx="64" cy="64" r="41" fill="none" stroke="#5a646e" stroke-width="2"/>'
        '<path d="M50 88V40L92 30V79" fill="none" stroke="#d9f0ff" stroke-width="11" stroke-linejoin="round"/>'
        '<path d="M50 88V40L92 30V79" fill="none" stroke="#1f86d0" stroke-width="6" stroke-linejoin="round"/>'
        '<ellipse cx="41" cy="88" rx="14" ry="11" fill="url(#b)" stroke="#d9f0ff" stroke-width="2.500"/>'
        '<ellipse cx="83" cy="79" rx="14" ry="11" fill="url(#b)" stroke="#d9f0ff" stroke-width="2.500"/>'
        '<path d="M16 56A49 49 0 0 1 112 56Q64 72 16 56Z" fill="url(#w)" opacity=".3"/>',
    ),
    "picture": (STEEL + SKY, frame(14, 26, -10) + frame(40, 42, 7)),
    "program": (
        BLUE + STEEL + SHINE,
        '<path d="M12 22H116V106H12Z" fill="url(#s)" stroke="#5c6670" stroke-width="2"/>'
        '<path d="M12 22H116V44H12Z" fill="url(#b)"/><path d="M12 22H116V33Q64 38 12 33Z" fill="url(#w)" opacity=".6"/>'
        '<path d="M98 28H108V38H98ZM84 28H94V38H84Z" fill="#eaf4fb"/>'
        '<path d="M22 54H58V96H22ZM68 54H106V62H68ZM68 70H106V78H68ZM68 86H92V94H68Z" fill="#3c6f99"/>',
    ),
    "drive": (
        STEEL + BLUE + DARK + SHINE,
        '<path d="M26 36H102L118 74H10Z" fill="url(#s)" stroke="#5c6670" stroke-width="2" stroke-linejoin="round"/>'
        '<ellipse cx="60" cy="55" rx="27" ry="12" fill="#dfe6ec" stroke="#8e99a3" stroke-width="2"/><ellipse cx="60" cy="55" rx="6" ry="3" fill="#6c7680"/>'
        '<path d="M10 74H118V92a6 6 0 0 1-6 6H16a6 6 0 0 1-6-6Z" fill="url(#b)" stroke="#0a3c70" stroke-width="2"/>'
        '<path d="M11 75H117V83Q64 90 11 83Z" fill="url(#w)" opacity=".5"/>'
        '<circle cx="103" cy="87" r="4" fill="#b8ff8a"/>',
    ),
    "usb": (
        STEEL + RED + SHINE,
        '<g transform="rotate(38 64 64)"><path d="M50 8H78V38H50Z" fill="url(#s)" stroke="#5c6670" stroke-width="2"/>'
        '<path d="M55 16H61V24H55ZM67 16H73V24H67Z" fill="#4a525b"/>'
        '<path d="M42 38H86V108a10 10 0 0 1-10 10H52a10 10 0 0 1-10-10Z" fill="url(#r)" stroke="#5e0d08" stroke-width="2"/>'
        '<path d="M46 42H62V112H54a8 8 0 0 1-8-8Z" fill="url(#w)" opacity=".5"/>'
        '<circle cx="72" cy="104" r="4" fill="#ffe9a8"/></g>',
    ),
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for kind, d in LINES.items():
        (OUT / f"line-{kind}.svg").write_text(line(d), encoding="utf-8", newline="\n")
    for kind, (defs, body) in ART.items():
        svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><defs>{defs}</defs>{body}</svg>\n'
        (OUT / f"art-{kind}.svg").write_text(svg, encoding="utf-8", newline="\n")
    print("wrote", len(LINES) + len(ART), "pictures in", OUT)


if __name__ == "__main__":
    main()
