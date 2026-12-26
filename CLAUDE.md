# CLAUDE.md: Termina

Termina is the brain of Bombers, built from scratch in Rust: it runs as `tatl`
in any terminal and never touches the network. Communion (a separate tool,
later) and Bombers Notebook (the package) are built around it. Today's Bombers
(`../client`, `../server`) is a reference only: none of its rules apply here.

## The idea

There is one kind of thing: a piece of data that hangs off other things. It can
be a word, a number or a paragraph, and what it hangs off gives it meaning:
`workout > monday > bench > reps > 12`. A thing can hang off several others and
is still one thing. There are no notes, kinds, tags, titles or pages to
learn. Build what is asked and nothing more (he called the old system bloated).

## The folder

```
scripts/check.sh      fmt, clippy (warnings fail), tests: the one check run
crates/core/src/      the library. Never prints, reads keys or touches the network
  schema.sql          the tables and indexes
  model.rs            Thing, Link, Tie, the history's types
  names.rs            handle (how a name is typed), a name's key, words
  db.rs               Things: opening, taking turns, and the small reads
  edit.rs             the only place things, links and ties change, logging each change
  editing.rs          the edit command
  undo.rs             a row for each turn, taking the last one back, and redo
  history.rs          reading the changes
  watch.rs            hearing of what any program saves
  things.rs           writing, and `+`
  sets.rs             details typed together: reading, saving and showing a set
  date.rs             reading `date=2026-12-12`
  delete.rs           delete, and exact paths
  moving.rs           move, and joining two sections
  ties.rs             linking two sections, and unlinking them
  ids.rs              the id a piece is shown and typed with
  path.rs             finding a path and climbing
  view.rs             the ladder, the top, get
  numbers.rs          adding up what get finds
  data.rs             what get finds, for other programs
  timeline.rs         what was written, by the day it happened
  turn.rs             what a program changes: by whole ids, as it is, several as one turn
  order.rs            putting a thing before or after another
  found.rs            what a program reads: by whole ids, and between two days
  drawing.rs          keeping the bytes of drawings
  import.rs           taking a CSV or a longer text apart; saves nothing
  search.rs           words, forgiving typos
  messy.rs            tests: long runs of commands picked by chance, all undone and redone
  mishaps.rs          tests: a save cut off, a full disk, a damaged file
  work.rs             tests: no command does more work when more is saved
  million.rs          the ignored speed test
  testing.rs          what core's tests share
crates/cli/src/       the `tatl` program over core
  args.rs             the commands (clap)
  date.rs             `@dec12`, written out before core sees it
  run.rs              what each command does
  show.rs             how things print
  data.rs             JSON and CSV
  import.rs           writing what is in a file
  complete.rs         what Tab offers (clap_complete's dynamic engine)
  file.rs             where the file lives, and opening it
  tests.rs, tests/    the commands, run against memory and disk
crates/cli/tests/
  together.rs         several programs with one file, the real `tatl` among them
  mishaps.rs          the real `tatl` killed while it saves, and with a damaged file
  numbers.rs          that data is printed alone, and what was left out beside it
```

## The data

One SQLite file, `<data folder>/termina/termina.db`, or in the folder `TATL_HOME`
names. It is the only copy: no second one beside it, no folder of files (his call).
While it is open, SQLite keeps `-wal` and `-shm` files beside it, and the newest
saves can be in `-wal`: never copy `termina.db` alone. `things.redb` and
`notebook.redb` there are never opened.

Tables (`schema.sql`): `things`, `links` (`above` NULL is the top; `place` is the
order; `name` is what is below's, for finding a path step), `ties` (two sections
linked as equals, the smaller id in `one`), `words`, `changes`,
`turns` (one row for each turn that changed something: what it did, to what, and
which turn an undo or a redo took back), `drawings`, `drawing_parts`, `meta`. `written` is false for a step made
on the way. An id is a ULID's 16 bytes. The format number is `PRAGMA user_version`;
a higher one is refused. Changing a table: raise it and carry the old data over.

A set (`reps=12 weight=60`) is a thing with an empty value and `written` true.
Under it hangs one thing per name, and under that its values, both `written` false.

`date` is the day a thing happened, `2026-12-12`, or NULL when that wasn't said: then it
counts on the local day it was written. It is a column, never a detail or words to
search. Core knows no time zone and no today: the caller turns times into days.

A drawing is a thing with an empty value and `drawing` set: the SHA-256 of its bytes. They
are cut where their content says and each different part is kept once, for good, since the
history names every version. Only a program makes one; no command reads or searches its bytes.

A name's key is its handle, or its folded text when it has no handle; past 64
characters it is the first 64 plus an FNV-1a hash of the whole.

Several programs can have the file open: an agent writes while he has it open and
he sees it. One writes at a time and the others wait up to 5 seconds; reading never
waits. A write is one turn (`save`): looking up and saving happen inside it, and any
error saves nothing. A command's reads share one read transaction (`read`), or the turn
they are in. Turns don't nest.

Only `edit.rs` changes `things`, `links` and `ties`, and it logs each change in `changes`.
All that one command did shares a `turn`, and `save` makes it say what that was.
Undo takes back the newest turn not yet taken back, whoever did it, as new changes;
turns without a row (format 1) are out of its reach, and so is a turn that `stays` with
all before it. Redo takes back the newest undo,
until another command changes something. No command shows the history;
it is also there for Communion. `watch` hands a program every change after a number,
told by the file system, never polling.

## Commands

```
tatl workout monday bench reps 12              write: the last word is the value
tatl biology + gardening "Plants make sugar."  one thing in two places
tatl biology + gardening                       link two sections, neither inside the other
tatl biology + gardening <id>                  a piece of gardening's, in biology too
tatl workout monday bench reps=12 weight=60    details that belong together: one set
tatl weight 80.2 date=2026-12-12               the day it happened; last, or among details
tatl weight 80.2 @dec12                        the same, short for this year; also @now,
                                               @today, @yesterday, @tomorrow, and
                                               @mon to @sun (the next) and @lastmon to
                                               @lastsun (the last), never today
tatl view [path]
tatl get <path> [--all]                        just the data; all levels with --all
tatl get <path> --sum                          one number from it; also --avg, --min, --max
tatl get <path> --json                         also --csv; both can go with --all
tatl import <path> <file>                      what is in a csv, tsv, json, txt or md file
tatl search <words>
tatl timeline [path] [--all]                   the latest 7 days unless --all
tatl delete <path> <id>                        one piece
tatl delete <path> -r                          a section and everything in it
tatl delete biology + gardening                take the link away
tatl move <path> [id] to <path>                a piece by id, a section by name; `to top`
tatl edit <path> <id> "new text"               a piece by id; `weight=65` for one detail
tatl edit <path> <id> @dec12                   set the day; new text can go with it
tatl edit <path> <section> <name>              rename a section
tatl undo                                      the last command; again goes further back
tatl redo                                      what undo took back, until something changes
tatl completion <shell>
tatl -h/--help, -v/--version
```

- A section holds something, is linked, or was made on the way; it has no id. Anything
  else is a piece, shown with the last 6 letters of its ULID in front.
- A set is one piece: one line in `view`, printed as typed by `get`, found by `search`
  through anything in it. What is inside is never listed, counted or given an id.
  Details go last, and always make a new set.
- Delete and move take exact paths, no step left out (delete.rs, moving.rs).
  Delete takes a thing out of the one place named; it is gone only when the top
  can't reach it any more.
- A section moved to where one of its name is becomes one with it; so does one
  renamed to a name that is there.
- Edit keeps a thing's id, places and time.
- A date is typed in those forms only (his call); it has no time of day. Any other `date=...`, and any other
  single word that starts with `@`, is refused: a typo must not become text. Only a
  piece takes one. PowerShell drops an unquoted `@dec12` before `tatl` sees it.
- Command words count only when first. Anything else writes.
- Writing finds or makes each step under the one before, and never skips one.
  The value is always added, unless a thing of that name there holds things:
  then it names that place. The top has one thing per name.
- A path leads to every section. So a piece never becomes one by what is written under it
  while another place it hangs in has a section of its name: a new section is made.
- With `+`, a last path that names a section links it and writes nothing; no
  command hangs a section in a second place.
- `view` puts what also hangs elsewhere at the bottom of its section, under
  `linked: <where>` (his layout), and prints no thing twice. No "also in" text.
- Reading a path may leave out any step; the last word is the thing. But `get` doesn't say
  where a value is from, so there a section the whole path names is the only match.
- Numbers are plain text, read as exact decimals only when added up. Only a piece or a
  detail that is all number counts, once however many places it hangs in; how many
  were left out goes to stderr.
- `--json` keeps the levels. `--csv` is one table with a column for each detail: it leaves
  out sections, saying how many on stderr, and has a thing in two places once. Both give
  values as typed, and always a day: the date, or the day it was written.
- Import is one turn: all of the file, or nothing and the row or item that is wrong. A row
  or an object is a set, its `date` the day; a text is cut into its paragraphs and lines of
  a list. It takes what `--json` and `--csv` give, but drawings, which are only named there.
- Anything that walks up or down stops at a thing it is already inside.
- Tab offers what holds things under the path so far, and everything at the top.

## The library, for programs

Bombers' built-in parts are written against it, so ask the Bombers lead before a name or a
meaning changes. A program goes by whole ids and says what it means, so no word it saves is
read as `+`, a detail or a date.

- `change` is one turn and one undo: all of it, or nothing when it gives an error, which can
  be the program's own. A step refused inside it leaves nothing of itself. `Turn` reads like
  `Things`.
- It can do no more than `tatl` could type back: detail names, one thing per name at the top,
  a path to every section.
- `place` moves only the thing's own link, unless there is no room left between two.
- `rename` and `place` give the id a thing has now: two sections of one name become one.
- `link` refuses two things of one name in one place, which could not be told apart.
- For carrying old notes over: `written` gives what is added the time it was first written,
  and `stays` keeps undo from taking the carry back.

## Rules

- Small files, plain names, no comments except a short why.
- `core` has `#![forbid(unsafe_code)]`; the workspace forbids it everywhere.
- Every piece has a test. A correction from the user becomes a check, not a line here.
- A new command, or a new form of one, also goes into `messy.rs` and `work.rs`. After a
  change to how things are saved, joined or undone, run the two ignored tests too; each
  file has its line at the top.
- View, get, search and timeline follow indexes; they never read everything.
- Migrations never delete data.
- No OS branches unless the OS forces one. Line endings are LF (`.gitattributes`).
- One heavy job at a time: ask Conductor for a GO before `scripts/check.sh` or
  any cargo build, and say when the machine is free.
- Which commands there are, and how they look, is settled with him before building.
- Commit and push (`tabuhana/bombers-termina`, private) when a piece of work is done and
  its checks pass, without asking him. When there is something to try, say it is ready
  and give the install line.
- Never use the user's real name in code, comments or commits.
