# CLAUDE.md: Termina

Termina is Bombers rebuilt from scratch in Rust: a second brain of notes,
people and tags that runs as `bombers` in any terminal. The brief, and the
authority, is `../docs/features/termina.md`. Today's Bombers (`../client`,
`../server`) is a reference only: none of its rules apply here unless the brief
says so.

## The folder

```
Cargo.toml            the workspace: two crates, shared versions and lints
scripts/check.sh      fmt, clippy (warnings fail), tests: the one check run
crates/core/          the library. Never prints, reads keys or touches the network
  src/model.rs        Note, Person, Tag, NewNote; Id is a ULID (sorts by time)
  src/names.rs        clean, fold (ignore case and spacing), words, short_id
  src/keys.rs         every key the notebook writes, in one place
  src/record.rs       how entries become bytes: a version byte, then postcard
  src/store/          the Store trait: get, scan a prefix, write a batch
    memory.rs         a sorted map in memory, for tests
    disk.rs           redb, one file on disk
  src/notebook/       Notebook: everything you can do, on any Store
    migrate.rs        runs on open; upgrades older notebooks, never deletes
    people.rs         add, rename, delete, find by name or short id
    tags.rs           add, find, autocomplete, rename (merges on a clash), delete
    notes.rs          add, edit, delete; notes about a person or with a tag
    page.rs           a person's page: a section per tag, then Other
    search.rs         the word index plus people and tags, forgiving typos
    export.rs         every note as a Markdown file (name + text)
crates/cli/           the `bombers` program over core
  src/args.rs         the commands (clap)
  src/run.rs          what each command does
  src/find.rs         turn what was typed into one person, note or tag
  src/show.rs         how notes, pages and lists print
  src/tests.rs        the commands, run against a notebook in memory
```

## How the data sits

The database is the only copy (his call, 2026-12-21). `bombers export` writes
readable Markdown files on demand, into an empty folder only.

One sorted key-value store. A save writes the entry and its index keys in one
batch, so they never disagree. Every question is a prefix scan.

```
meta/format                the notebook's format (1)
note/<id>                  the note        ┐ version byte, then postcard
person/<id>                the person      │
tag/<id>                   the tag         ┘
person-name/<name>/<id>    → person id     people by name
tag-name/<name>            → tag id        one tag per name, any case
person-note/<person>/<id>  → note id       notes about someone
tag-note/<tag>/<id>        → note id       notes with a tag
word-note/<word>/<id>      → note id       notes containing a word
word/<word>                → the word      every word ever written, for typos
short/<short id>/<id>      → id            notes and people by their short id
first-format/<key>         the bytes from before versions, kept for good
```

- Names in keys are folded (lowercase, single spaces).
- A short id is the last 6 letters of an id, lowercase; 4 or more find a match.
- Changing a record's shape: raise its `VERSION` in `record.rs` and read the
  old version in `upgrade`. Changing what's stored around records: raise
  `FORMAT` in `migrate.rs` and add a step. Neither ever deletes data.

## Commands

```
bombers add-note "Loves lavender candles" -p Sam -t "gift ideas" [--title ...]
bombers edit-note <id> ["new text"] [--title T | --no-title] [-p ..] [--drop-person ..] [-t ..] [--drop-tag ..]
bombers delete-note <id>
bombers add-person Sam      bombers rename-person Sam Samantha    bombers delete-person Sam
bombers Sam                 (a person's page; a short id works too)
bombers list-people         bombers list-tags
bombers rename-tag gifts "gift ideas"    bombers delete-tag gifts
bombers search-tag "gift ideas"          bombers search-word lavendr
bombers export <empty folder>
```

Listing commands start with `list-`, searching ones with `search-`, so plain
words stay free for names. The notebook lives at
`<data folder>/termina/notebook.redb`, or in the folder `BOMBERS_HOME` names.

## Rules

- Small files, plain names, no comments except a short why.
- `core` has `#![forbid(unsafe_code)]`; the workspace forbids it everywhere.
- Every piece has a test. A correction from the user becomes a check, not a line here.
- No OS branches unless the OS forces one. Line endings are LF (`.gitattributes`).
- One heavy job at a time: ask Conductor for a GO before `scripts/check.sh` or
  any cargo build, and say when the machine is free.
- Push after each commit (`tabuhana/bombers-termina`, private).
- Never use the user's real name in code, comments or commits.
- Migrations never delete data.

## Not built yet

The full-screen terminal view; links, images and tables in notes; sync, the
phone app, the window, the AI.
