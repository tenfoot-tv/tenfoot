"""Fails when docs/MAP.md or docs/FEATURES.md names a path that no longer exists."""

import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
tops = ("crates", "launcher", "docs", "scripts", "installer", "spikes", "CONTRIBUTING.md")
bad = False
for page in ("docs/MAP.md", "docs/FEATURES.md"):
    text = (root / page).read_text(encoding="utf-8")
    paths = {p for p in re.findall(r"`([\w./-]+)`", text) if p.split("/")[0] in tops}
    missing = sorted(p for p in paths if not (root / p).exists())
    for p in missing:
        print(f"{page} names {p}, which does not exist")
    print(f"{len(paths)} paths in {page}, {len(missing)} missing")
    bad |= bool(missing) or not paths
sys.exit(1 if bad else 0)
