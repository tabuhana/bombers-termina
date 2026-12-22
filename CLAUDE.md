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
  src/names.rs        clean (squeeze spaces) and fold (also ignore case)
  src/keys.rs         every key the notebook writes, in one place
  src/store/          the Store trait: get, scan a prefix, write a batch
    memory.rs         a sorted map in memory, for tests
    disk.rs           redb, one file on disk
  src/notebook/       Notebook: everything you can do, on any Store
    people.rs         add, look up by name, list by name
    tags.rs           add, find, autocomplete, rename (merges on a clash)
    notes.rs          add a note; notes about a person or with a tag
    page.rs           a person's page: a section per tag, then Other
    search.rs         words, people and tags, forgiving typos
    export.rs         every note as a Markdown file (name + text)
crates/cli/           the `bombers` program over core
  src/args.rs         the commands (clap)
  src/run.rs          what each command does
  src/show.rs         how notes and pages print
```

## How the data sits

The database is the only copy (his call, 2026-12-21). `bombers export` writes
readable Markdown files on demand, into an empty folder only.

One sorted key-value store. A save writes the entry and its index keys in one
batch, so they never disagree. Every question is a prefix scan.

```
note/<id>                  the note
person/<id>                the person
tag/<id>                   the tag
person-name/<name>/<id>    → person id   (people by name)
tag-name/<name>            → tag id      (one tag per name, any case)
person-note/<person>/<id>  → note id     (notes about someone, oldest first)
tag-note/<tag>/<id>        → note id     (notes with a tag)
```

Values are `postcard` bytes. Names in keys are folded (lowercase, single spaces).

## Commands

```
bombers add-person Sam
bombers add "Loves lavender candles" -p Sam -t "gift ideas" [--title ...]
bombers Sam                 bombers list-people
bombers search-tag "gift ideas"    bombers list-tags
bombers rename-tag gifts "gift ideas"
bombers search-word lavendr
bombers export <empty folder>
```

The notebook lives at `<data folder>/termina/notebook.redb`, or in the folder
`BOMBERS_HOME` names.

## Rules

- Small files, plain names, no comments except a short why.
- `core` has `#![forbid(unsafe_code)]`; the workspace forbids it everywhere.
- Every piece has a test. A correction from the user becomes a check, not a line here.
- No OS branches unless the OS forces one. Line endings are LF (`.gitattributes`).
- One heavy job at a time: ask Conductor for a GO before `scripts/check.sh` or
  any cargo build, and say when the machine is free.
- Commits stay local until the user says where the repo goes.
- Never use the user's real name in code, comments or commits.
- Migrations never delete data.

## Not built yet

The full-screen terminal view; links, images and tables in notes; a real
search index; sync, the phone app, the window, the AI.
