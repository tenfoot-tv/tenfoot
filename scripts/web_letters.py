"""Makes the fonts the browser version fetches when a name isn't in Latin letters (site/letters/).

    python scripts/web_letters.py <folder with the Noto fonts>

A browser gives a page no way to use the device's own fonts on a canvas, so the page brings them, one file per
writing system, only when a name needs it (launcher/web/page/daemon/letters.js). The Noto fonts are free (SIL Open
Font License); Blender installs them in datafiles/fonts. Needs the fontTools and brotli packages.
"""

import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

OUT = Path(__file__).parent.parent / "site" / "letters"
CJK = "Noto Sans CJK Regular.woff2"
SMALL = {
    "arabic": ("NotoSansArabic-VariableFont_wdth,wght.woff2", [(0x600, 0x700), (0x750, 0x780), (0xFB50, 0xFE00), (0xFE70, 0xFF00)]),
    "hebrew": ("NotoSansHebrew-Regular.woff2", [(0x590, 0x600), (0xFB1D, 0xFB50)]),
    "thai": ("NotoSansThai-VariableFont_wdth,wght.woff2", [(0xE00, 0xE80)]),
    "hindi": ("NotoSansDevanagari-Regular.woff2", [(0x900, 0x980), (0xA8E0, 0xA900)]),
    "bengali": ("NotoSansBengali-VariableFont_wdth,wght.woff2", [(0x964, 0x966), (0x980, 0xA00)]),
    "tamil": ("NotoSansTamil-VariableFont_wdth,wght.woff2", [(0x964, 0x966), (0xB80, 0xC00)]),
    "armenian": ("NotoSansArmenian-VariableFont_wdth,wght.woff2", [(0x530, 0x590)]),
    "georgian": ("NotoSansGeorgian-VariableFont_wdth,wght.woff2", [(0x10A0, 0x1100), (0x1C90, 0x1CC0), (0x2D00, 0x2D30)]),
    "amharic": ("NotoSansEthiopic-Regular.woff2", [(0x1200, 0x13A0)]),
    "emoji": ("NotoEmoji-VariableFont_wght.woff2", [(0x23, 0x3A), (0x200D, 0x200E), (0x20E3, 0x20E4), (0x2100, 0x3300), (0xFE0F, 0xFE10), (0x1F000, 0x20000), (0xE0020, 0xE0080)]),
}


def double_byte(encoding, leads):
    """The characters of a national character set in these rows."""
    for lead in leads:
        for trail in range(0x40, 0xFF):
            try:
                yield ord(bytes([lead, trail]).decode(encoding))
            except (UnicodeDecodeError, TypeError):
                pass


def common_han():
    """The everyday characters of mainland China, Taiwan and Japan (level 1 of each national set)."""
    chars = {*range(0x3000, 0x3130), *range(0xFF00, 0xFFF0)}
    chars |= set(double_byte("gb2312", range(0xB0, 0xD8)))
    chars |= set(double_byte("big5", range(0xA4, 0xC7)))
    for row in range(16, 48):
        for cell in range(1, 95):
            try:
                chars.add(ord(bytes([row + 0xA0, cell + 0xA0]).decode("euc_jp")))
            except UnicodeDecodeError:
                pass
    return chars


def make(name, font, chars):
    if "fvar" in font:
        font = instancer.instantiateVariableFont(font, {a.axisTag: 100 if a.axisTag == "wdth" else 500 for a in font["fvar"].axes})
    options = subset.Options(hinting=False, layout_features=["*"], notdef_outline=True, name_IDs=[0, 1, 2, 13, 14])
    if name in ("chinese-japanese", "korean"):
        options.layout_features = ["ccmp", "locl"]
        options.drop_tables += ["BASE", "VORG", "vhea", "vmtx", "GPOS"]
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=chars)
    subsetter.subset(font)
    path = OUT / f"{name}.{'otf' if 'CFF ' in font else 'ttf'}"
    font.flavor = None
    font.save(path)
    print(f"{path.name}: {len(font.getBestCmap())} characters, {path.stat().st_size // 1024} KB")


def main(fonts):
    OUT.mkdir(exist_ok=True)
    for name, (file, ranges) in SMALL.items():
        make(name, TTFont(fonts / file), {c for a, b in ranges for c in range(a, b)})
    make("korean", TTFont(fonts / CJK, fontNumber=0), {*range(0x3130, 0x3190), *double_byte("euc_kr", range(0xB0, 0xC9))})
    make("chinese-japanese", TTFont(fonts / CJK, fontNumber=0), common_han())


if __name__ == "__main__":
    main(Path(sys.argv[1]))
