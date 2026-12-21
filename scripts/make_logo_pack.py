#!/usr/bin/env python3
"""Packs the Simple Icons app and brand logos into one small file for Tenfoot.

Tenfoot ships Simple Icons (https://simpleicons.org, CC0 1.0) so App logos in a
tile's picture menu works without internet. The brands keep their trademarks.
Only logos whose own entry names no licence, or a licence that asks for no
credit line, are packed (Simple Icons' DISCLAIMER.md: some icons carry their own
licence, such as CC BY; those are left out).

Every Simple Icons drawing is one path on a 24 x 24 square, so the pack holds
only that path: one line per logo, `slug<TAB>title<TAB>other names<TAB>path`,
gzip-compressed. The first line is `#simple-icons <version>`. The reader is
`crates/core/src/icons/logos.rs`.

Usage:
  npm pack simple-icons@<version>      (in an empty folder of its own)
  tar -xzf simple-icons-<version>.tgz
  python -I scripts/make_logo_pack.py <that folder>/package

Writes resources/logos/simple-icons.tsv.gz.
"""
import gzip
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "resources" / "logos" / "simple-icons.tsv.gz"

# Licences that ask for no credit line beside the picture (no entry: the
# project's own CC0).
KEPT_LICENCES = {None, "CC0-1.0", "MIT", "Apache-2.0", "ISC", "Unlicense", "0BSD"}
PATH = re.compile(r'<path d="([^"]+)"')


def clean(text):
    return " ".join(str(text).replace("\t", " ").split())


def main(package):
    package = Path(package)
    version = json.loads((package / "package.json").read_text(encoding="utf-8"))["version"]
    data = json.loads((package / "data" / "simple-icons.json").read_text(encoding="utf-8"))
    lines = [f"#simple-icons {version}"]
    left_out = 0
    for entry in sorted(data, key=lambda e: e["slug"]):
        licence = (entry.get("license") or {}).get("type")
        if licence not in KEPT_LICENCES:
            left_out += 1
            continue
        svg = (package / "icons" / f"{entry['slug']}.svg").read_text(encoding="utf-8")
        if 'viewBox="0 0 24 24"' not in svg:
            raise SystemExit(f"{entry['slug']}: not a 24 x 24 drawing")
        paths = PATH.findall(svg)
        if len(paths) != 1:
            raise SystemExit(f"{entry['slug']}: {len(paths)} paths, expected one")
        aliases = entry.get("aliases") or {}
        names = list(aliases.get("aka") or [])
        names += [v for v in (aliases.get("loc") or {}).values()]
        names += [d.get("title", "") for d in aliases.get("dup") or []]
        other = ",".join(clean(n).replace(",", " ") for n in names if n)
        lines.append("\t".join([entry["slug"], clean(entry["title"]), other, paths[0]]))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    body = ("\n".join(lines) + "\n").encode("utf-8")
    # mtime 0: the same package always gives the same bytes.
    OUT.write_bytes(gzip.compress(body, compresslevel=9, mtime=0))
    print(f"simple-icons {version}: {len(lines) - 1} logos ({left_out} left out for their licence), "
          f"{OUT.stat().st_size // 1024} KB packed, {len(body) // 1024} KB unpacked -> {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    main(sys.argv[1])
