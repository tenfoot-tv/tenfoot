"""Takes the pixel-fitting instructions (hints) out of a TrueType font, in place.

    python scripts/strip_font_hints.py launcher/slint/ui/fonts/noto-sans-400.ttf

The renderer the browser and Linux builds use runs them, and Noto Sans comes out with squashed letters. The
shapes, widths and characters stay as they are.
"""

import struct
import sys

GONE = {b"fpgm", b"prep", b"cvt ", b"hdmx", b"LTSH", b"VDMX", b"gasp"}
WORDS, SCALE, MORE, XY_SCALE, TWO_BY_TWO, INSTRUCTIONS = 0x1, 0x8, 0x20, 0x40, 0x80, 0x100


def u16(data, at):
    return struct.unpack_from(">H", data, at)[0]


def bare(glyph):
    """One glyph without its instructions."""
    if not glyph:
        return b""
    contours = struct.unpack_from(">h", glyph)[0]
    if contours >= 0:
        at = 10 + 2 * contours
        size = u16(glyph, at)
        return glyph[:at] + b"\0\0" + glyph[at + 2 + size :]
    out, at = bytearray(glyph), 10
    while True:
        flags = u16(out, at)
        struct.pack_into(">H", out, at, flags & ~INSTRUCTIONS)
        at += 4 + (4 if flags & WORDS else 2)
        at += 2 if flags & SCALE else 4 if flags & XY_SCALE else 8 if flags & TWO_BY_TWO else 0
        if not flags & MORE:
            return bytes(out[:at])


def checksum(data):
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) & 0xFFFFFFFF


def strip(font):
    tables = {}
    for i in range(u16(font, 4)):
        tag, _, start, size = struct.unpack_from(">4sIII", font, 12 + 16 * i)
        if tag not in GONE:
            tables[tag] = font[start : start + size]
    count = u16(tables[b"maxp"], 4)
    long = u16(tables[b"head"], 50) == 1
    places = struct.unpack_from(f">{count + 1}{'I' if long else 'H'}", tables[b"loca"])
    if not long:
        places = [2 * p for p in places]
    glyphs, starts = bytearray(), [0]
    for a, b in zip(places, places[1:]):
        glyphs += bare(tables[b"glyf"][a:b])
        glyphs += b"\0" * (-len(glyphs) % 4)
        starts.append(len(glyphs))
    tables[b"glyf"] = bytes(glyphs)
    tables[b"loca"] = struct.pack(f">{count + 1}I", *starts)
    head = bytearray(tables[b"head"])
    struct.pack_into(">I", head, 8, 0)
    struct.pack_into(">H", head, 50, 1)
    tables[b"head"] = bytes(head)

    n = len(tables)
    power = 1 << (n.bit_length() - 1)
    header = font[:4] + struct.pack(">4H", n, 16 * power, power.bit_length() - 1, 16 * (n - power))
    entries, body, start = b"", b"", 12 + 16 * n
    for tag, data in sorted(tables.items()):
        entries += struct.pack(">4sIII", tag, checksum(data), start + len(body), len(data))
        body += data + b"\0" * (-len(data) % 4)
    out = bytearray(header + entries + body)
    place = start + body.index(tables[b"head"])
    struct.pack_into(">I", out, place + 8, (0xB1B0AFBA - checksum(bytes(out))) & 0xFFFFFFFF)
    return bytes(out)


if __name__ == "__main__":
    for path in sys.argv[1:]:
        with open(path, "rb") as file:
            before = file.read()
        after = strip(before)
        with open(path, "wb") as file:
            file.write(after)
        print(f"{path}: {len(before)} to {len(after)} bytes")
