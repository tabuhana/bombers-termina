CREATE TABLE meta (
    name TEXT PRIMARY KEY,
    value ANY NOT NULL
) STRICT, WITHOUT ROWID;

-- name is names::key(value), what a path step is matched on.
CREATE TABLE things (
    id BLOB PRIMARY KEY,
    value TEXT NOT NULL,
    name TEXT NOT NULL,
    written INTEGER NOT NULL,
    date TEXT,
    drawing BLOB
) STRICT, WITHOUT ROWID;
CREATE INDEX things_named ON things (name);
CREATE INDEX things_undated ON things (id) WHERE written AND date IS NULL;
CREATE INDEX things_dated ON things (date, id) WHERE date IS NOT NULL;

-- above is NULL at the top. name is the one of what is below, so that a place
-- finds what it holds by name however much it holds.
CREATE TABLE links (
    id BLOB PRIMARY KEY,
    above BLOB REFERENCES things,
    below BLOB NOT NULL REFERENCES things,
    name TEXT NOT NULL,
    place BLOB NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX links_under ON links (above, place, below);
CREATE INDEX links_named ON links (above, name, below);
CREATE INDEX links_over ON links (below, id, above);

-- Two sections linked as equals. one is the smaller id, so a pair is there once.
CREATE TABLE ties (
    id BLOB PRIMARY KEY,
    one BLOB NOT NULL REFERENCES things,
    other BLOB NOT NULL REFERENCES things,
    CHECK (one < other)
) STRICT, WITHOUT ROWID;
CREATE UNIQUE INDEX ties_one ON ties (one, other);
CREATE UNIQUE INDEX ties_other ON ties (other, one);

CREATE TABLE words (
    word TEXT,
    thing BLOB REFERENCES things,
    PRIMARY KEY (word, thing)
) STRICT, WITHOUT ROWID;
CREATE INDEX words_of ON words (thing);

-- hash is the SHA-256 of the bytes; parts is the hashes of its parts in order.
-- Neither table ever loses a row, since the history names them.
CREATE TABLE drawings (
    hash BLOB PRIMARY KEY,
    size INTEGER NOT NULL,
    parts BLOB NOT NULL
) STRICT;
CREATE TABLE drawing_parts (
    hash BLOB PRIMARY KEY,
    bytes BLOB NOT NULL
) STRICT;

CREATE TABLE changes (
    number INTEGER PRIMARY KEY,
    turn INTEGER NOT NULL,
    at INTEGER NOT NULL,
    device BLOB NOT NULL,
    what INTEGER NOT NULL CHECK (what BETWEEN 0 AND 2),
    record BLOB NOT NULL,
    value TEXT,
    written INTEGER,
    above BLOB,
    below BLOB,
    place BLOB,
    one BLOB,
    other BLOB,
    date TEXT,
    drawing BLOB
) STRICT;
CREATE INDEX changes_of ON changes (record);

-- One row for each turn that changed something, numbered as its changes are.
CREATE TABLE turns (
    number INTEGER PRIMARY KEY,
    did INTEGER NOT NULL,
    thing BLOB NOT NULL,
    undoes INTEGER
) STRICT;
