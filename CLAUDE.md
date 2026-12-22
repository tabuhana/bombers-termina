# CLAUDE.md: Termina

Termina is the brain of Bombers, built from scratch in Rust: a second brain of
notes, people and tags that runs as `bnb` in any terminal and never touches
the network. Communion (a separate tool, later) and Bombers Notebook (the
package) are built around it. The brief, and the
authority, is `../docs/features/termina.md`. Today's Bombers (`../client`,
`../server`) is a reference only: none of its rules apply here unless the brief
says so.

## The folder

```
Cargo.toml            the workspace: two crates, shared versions and lints
scripts/check.sh      fmt, clippy (warnings fail), tests: the one check run
crates/core/          the library. Never prints, reads keys or touches the network
  src/model.rs        Note, Kind, Tag, NewNote; Id is a ULID (sorts by time)
  src/names.rs        clean, fold, handle (how a name is typed), words, short_id
  src/keys.rs         every key the notebook writes, in one place
  src/record.rs       how entries become bytes: a version byte, then postcard
  src/store/          the Store trait: get, scan a prefix, write a batch
    memory.rs         a sorted map in memory, for tests
    disk.rs           redb, one file on disk
  src/notebook/       Notebook: everything you can do, on any Store
    migrate.rs        runs on open; upgrades older notebooks, never deletes
    migrate/handles.rs  the format 2 → 3 step (names indexed by handle)
    migrate/saved.rs  the format 3 → 4 step (tags and kinds named by handle)
    migrate/history.rs  the format 4 → 5 step (a start entry for every record)
    history.rs        commit: the one way a notebook is written, logging each change
    notes.rs          create, edit, rename, delete; find by handle or short id
    kinds.rs          create, rename, delete kinds; the notes of a kind
    tags.rs           find, autocomplete, rename (merges on a clash), delete
    page.rs           any note's page: a section per tag, then Other
    outline.rs        the whole notebook: loose notes, then every page in order
    search.rs         the word index plus page and tag names, forgiving typos
    export.rs         every note as a Markdown file (name + text)
crates/cli/           the `bnb` program over core
  src/args.rs         the commands (clap), including the `bnb "text"` shorthand
  src/run.rs          what each command does
  src/find.rs         turn what was typed into one note, tag or kind
  src/show.rs         how notes, pages and lists print
  src/candidates.rs   what Tab offers (clap_complete's dynamic engine)
  src/notebook.rs     where the notebook lives, and opening it
  src/tests.rs        the commands, run against a notebook in memory
```

## How the data sits

The database is the only copy (his call, 2026-12-21). `bnb export` writes
readable Markdown files on demand, into an empty folder only.

The note is the one thing he writes. A person is a note with the kind
`person` (his call, 2026-12-21). A note's name is its title, or its first
line. Any note has a page, and `-p` puts other notes on it. He makes the
kinds; a new notebook starts with `person`.

Names are typed as a **handle**: lowercase, every run of other characters one
hyphen (`sam-willson`, `gift-ideas`). A note keeps its name as written
("Sam Willson") and is found by its handle; two notes with one handle are
told apart by short id. Tags and kinds ARE their handle (his call,
2026-12-21): saved, shown and exported as `gift-ideas`, unique, and needing at
least one letter or number.

One sorted key-value store. A save writes the entry and its index keys in one
batch, so they never disagree. Every question is a prefix scan.

```
meta/format                the notebook's format (5)
meta/device                this notebook's id, carried by every change
meta/last-change           the number of the last change
note/<id>  kind/<id>  tag/<id>          version byte, then postcard
name/<handle>/<id>         → note id       every note by its handle
kind-name/<handle>         → kind id       one kind per handle
kind-note/<kind>/<id>      → note id       notes of a kind
page-note/<page>/<id>      → note id       notes on a page
tag-name/<handle>          → tag id        one tag per handle
tag-note/<tag>/<id>        → note id       notes with a tag
word-note/<word>/<id>      → note id       notes containing a word
word/<word>                → the word      every word ever written, for typos
short/<short id>/<id>      → id            notes by their short id
change/<number>            the change: number, id (its time), device, what, the record's bytes
change-of/<id>/<number>    → number        every change to one record
change-short/<short id>/<id> → id          every note there has been, deleted too
first-format/<key>         the bytes from before versions, kept for good
format-1/<key>             format 1's people and notes, kept for good
format-2/<key>             records changed by the format 3 step, kept for good
format-3/<key>             tags and kinds renamed by the format 4 step, kept for good
```

- **History** (his call, 2026-12-22): every write goes through `commit` in
  history.rs, which adds one entry per record the batch really changes (made,
  changed, deleted) to the same batch. An entry keeps the new version; a delete
  keeps the last one. Numbers are 20 digits, zero-padded. Communion will read
  `changes_since(n)` and diff two devices' histories. Only migration steps
  call `store.write` directly.
- A short id is the last 6 letters of an id, lowercase; 4 or more find a match.
- Changing a record's shape: raise its `VERSION` in `record.rs` and read the
  old version in `upgrade`. Changing what's stored around records: raise
  `FORMAT` in `migrate.rs` and add a step that archives the old bytes first.
  Neither ever deletes data.

## Commands

Always `bnb <command>`, no hyphens in command words; a bare name opens nothing
(his rules). The one shorthand: `bnb <text>` makes a note from any text that
isn't a reserved word.

```
bnb create "Sam Willson" -k person
bnb create "Loves lavender candles" -p sam-willson -t gift-ideas [--title ...]
bnb "Loves lavender candles" -p sam-willson      (short for create; never a reserved word; never makes a kind)
bnb create kind book
bnb edit <note> ["new text"] [--title T | --no-title] [-k K | --no-kind] [-p ..] [--drop-page ..] [-t ..] [--drop-tag ..]
bnb delete <note>          bnb delete tag <tag>        bnb delete kind <kind>
bnb rename <note> <name>   bnb rename tag <from> <to>  bnb rename kind <from> <to>
bnb view <note>
bnb list                   the whole notebook as an outline: notes on no page, then each page (people first)
bnb list tags              bnb list kinds              bnb list <kind>
bnb search tag <tag>       bnb search word <words>     bnb search <kind> <words>
bnb history                the last 20 changes, newest first
bnb history <note>         every version of one note (a deleted one by short id)
bnb export <empty folder>
bnb completion <shell>     prints the one line that turns on Tab (set up once)
bnb -h / --help, bnb -v / --version
```

`<note>` is a handle or a short id. Reserved words (`RESERVED` in names.rs,
his call: "just like how words are reserved in code") are every command word
plus tag, tags, kind, kinds and word (history is a command word). The shorthand and kind names refuse them;
`bnb create "search"` still makes a note called search. The notebook lives at
`<data folder>/termina/notebook.redb`, or in the folder `BNB_HOME` names.

Tab asks `bnb` itself on every press, so new notes, tags, kinds and commands
show up without setting it up again. After `view`, `-p`, `edit`, `delete` and
`rename` it offers only notes with a kind or a title.

## Rules

- Small files, plain names, no comments except a short why.
- `core` has `#![forbid(unsafe_code)]`; the workspace forbids it everywhere.
- Every piece has a test. A correction from the user becomes a check, not a line here.
- No OS branches unless the OS forces one. Line endings are LF (`.gitattributes`).
- One heavy job at a time: ask Conductor for a GO before `scripts/check.sh` or
  any cargo build, and say when the machine is free.
- He approves the full command list before each commit. Push after each commit
  (`tabuhana/bombers-termina`, private).
- Never use the user's real name in code, comments or commits.
- Migrations never delete data.

## Not built yet

The full-screen terminal view (`bnb open` is kept free for it); links, images
and tables in notes; fields per kind; sync, the phone app, the window, the AI.
