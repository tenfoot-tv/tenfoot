# Instructions for AI coding tools

1. Read `CONTRIBUTING.md`: the project's rules.
2. Read `docs/MAP.md`: what is wired to what, and where each feature lives.
3. Read `docs/FEATURES.md`: what already exists. Never build a second one; a new feature adds its line.
4. Read `docs/BACKLOG.md` for what is left.

**Before researching, proposing or calling anything new, run `python scripts/recall.py <words>`.** It searches
the documents, the commits and this computer's past chats. Read the sections it finds. Say what was already
decided, and add to the existing section instead of starting another.

**Looking for similar projects or code to reuse: search GitHub itself, not only the web.** Small new projects rarely
show in web search. Try several wordings, newest first, and read the README before judging:
`gh search repos "android tv launcher" --language=rust --sort=updated --limit=30`

Before any commit, `npm run check` must pass; after a UI change, `npm run shots` too.
