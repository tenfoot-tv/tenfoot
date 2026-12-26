"""What have we already said about this? Searches everything, so nobody has to remember.

    python scripts/recall.py home button android      all of these words
    python scripts/recall.py "google tv"              a phrase counts as one word

Looks in the project's documents (by section), the commit messages and, when this
computer has a folder of private notes and saved chats, that folder too. Read-only
and offline. Name the folder once (it stays on this computer, for every worktree):

    git config recall.notes <folder>

With `--hook` it reads a message (JSON with a `prompt`, on stdin) and answers with
the few notes closest to it, so past decisions come up unasked.
"""

import json
import math
import re
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
hook = sys.argv[1:] == ["--hook"]
words = [w.lower() for w in sys.argv[1:]]
if not words:
    sys.exit(__doc__)
sys.stdout.reconfigure(encoding="utf-8", errors="replace")


def score(text):
    """How often the words appear, or 0 unless every word does."""
    low = text.lower()
    counts = [low.count(w) for w in words]
    return sum(counts) if all(counts) else 0


def around(text):
    at = min(i for i in (text.lower().find(w) for w in words) if i >= 0)
    return re.sub(r"\s+", " ", text[max(0, at - 90) : at + 190]).strip()


def show(title, hits, most):
    print(f"\n== {title}: {len(hits)}")
    for hit in hits[:most]:
        print("  " + hit)
    if len(hits) > most:
        print(f"  ... and {len(hits) - most} more; add a word to narrow it")


notes_folder = subprocess.run(
    ["git", "config", "recall.notes"], cwd=root, capture_output=True, text=True, encoding="utf-8"
).stdout.strip()
memory = Path(notes_folder) if notes_folder else root / "no-private-notes"
files = [*root.glob("*.md"), *root.glob("docs/**/*.md"), *root.glob("spikes/*/*.md"), *memory.glob("memory/*.md")]


def notes(split):
    """Every note as (where, title, text), cut at the lines `split` matches."""
    for path in files:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
        starts = [0] + [i for i, line in enumerate(lines) if i and re.match(split, line)] + [len(lines)]
        name = path.relative_to(root).as_posix() if path.is_relative_to(root) else f"memory: {path.name}"
        for a, b in zip(starts, starts[1:]):
            yield f"{name}:{a + 1}", lines[a].lstrip("# -*") if lines else "", "\n".join(lines[a:b])


FILLER = set(
    """about after again all already also always and any anything are ask back because been before being but can check
    cool could did does doing done don even ever every feel few find fine finish for forgot from get give goes going
    good got had happen has have haven here how idea idk into isn just keep kind know last let like little lol look
    lot mabe make many may maybe mean might more most much need never new next nice not now off okay one only other
    our out over own past please pre pretty probably put really right same say see should show some something sorry
    still stuff sure take talk tell than thank thanks that the their them then there these they thing think this
    those time today too tool try two use very wait want was way well were what when where which while who why will
    with won work would yah yeah yes yet you your""".split()
)


def stems(text):
    """Words that say something, without common endings: "launchers" finds "launcher"."""
    found = (w for w in re.findall(r"[a-z][a-z0-9]{2,}", text.lower()) if w not in FILLER)
    return [w if len(w) < 5 else re.sub(r"(?<=...)(ing|ed|es|s)$", "", w).rstrip("e") for w in found]


def answer_prompt():
    """The notes closest to a prompt (BM25; a word in the title or heading counts three times)."""
    prompt = json.loads(sys.stdin.buffer.read().decode("utf-8", "replace")).get("prompt", "")
    asked = set(stems(prompt[:4000]))
    if len(asked) < 2 or prompt.lstrip().startswith(("<task-notification", "/")):
        return
    found, heading = [], ("", "")
    for where, title, text in notes(r"#{1,4} |- \*\*|\| [A-Z*]"):
        if where.startswith(("CONTRIBUTING.md", "AGENTS.md", "memory:")):  # every chat has these already
            continue
        if not text.startswith(("- **", "| ")):
            heading = (where, title)
        section = heading if heading[0].rsplit(":", 1)[0] == where.rsplit(":", 1)[0] else (where, title)
        bold = re.match(r"- \*\*(.+?)\*\*", text, re.S)
        head = stems(section[1]) + (stems(bold[1]) if bold else [])
        found.append((section, where, text, head * 3 + stems(text)))
    usual = sum(len(body) for *_, body in found) / len(found)
    counts = {w: sum(w in body for *_, body in found) for w in asked}
    rare = {w: math.log(1 + (len(found) - n + 0.5) / (n + 0.5)) for w, n in counts.items() if n}
    best = {}
    for section, where, text, body in found:
        hits = {w: body.count(w) for w in rare if w in body}
        if len(hits) < 2:
            continue
        size = 0.4 + 0.6 * len(body) / usual
        worth = sum(rare[w] * n * 2.2 / (n + 1.2 * size) for w, n in hits.items())
        if where.startswith("docs/FEATURES.md"):  # what exists already matters most
            worth *= 1.8
        if worth > best.get(section, (0,))[0]:
            best[section] = (worth, where, text)
    top = sorted(best.items(), key=lambda b: -b[1][0])[:4]
    top = [t for t in top if t[1][0] >= 8 and t[1][0] >= 0.6 * top[0][1][0]]
    if top:
        lines = []
        for (_, title), (_, where, text) in top:
            short = re.sub(r"[*#|\s]+", " ", text).strip(" -")[:220]
            lines.append(f"- {where}  [{title[:80]}] {short}")
        print(
            "Project notes that may already cover this message (scripts/recall.py; automatic, can be off-topic). "
            "Read the ones that fit before proposing or researching:\n" + "\n".join(lines)
        )


if hook:
    try:
        answer_prompt()
    except Exception as error:  # a search that fails must never hold up the person's message
        print(f"recall could not search the notes: {error}", file=sys.stderr)
    sys.exit(0)

sections = []
for where, title, text in notes(r"#{1,4} "):
    if n := score(text):
        sections.append((n, f"{where}  {title[:90]}\n      {around(text)}"))
sections.sort(key=lambda s: -s[0])
show("Documents, best match first", [s for _, s in sections], 12)

log = subprocess.run(
    ["git", "log", "--all", "--format=%h %as %s%n%b%x00"], cwd=root, capture_output=True, text=True, encoding="utf-8"
).stdout
show("Commits", [c.strip().splitlines()[0] for c in log.split("\0") if score(c)], 8)

chats = []
for path in memory.glob("*.jsonl"):
    for line in path.open(encoding="utf-8", errors="replace"):
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        if entry.get("type") not in ("user", "assistant") or entry.get("isMeta") or entry.get("isSidechain"):
            continue
        content = (entry.get("message") or {}).get("content")
        if isinstance(content, list):
            content = "\n".join(b.get("text", "") for b in content if b.get("type") == "text")
        if not content or content.startswith("<") or "continued from a previous conversation" in content:
            continue
        if score(content):
            chats.append(f"{entry.get('timestamp', '')[:16]} {entry['type']}: {around(content)}")
show("Chats on this computer, newest first", sorted(chats, reverse=True), 12)
