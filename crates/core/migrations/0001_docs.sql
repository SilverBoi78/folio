-- CRDT document storage. Each document is a compacted snapshot plus an
-- append-only log of updates received since the last compaction.

CREATE TABLE docs (
    id         TEXT PRIMARY KEY NOT NULL,
    snapshot   BLOB NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE doc_updates (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id     TEXT NOT NULL,
    data       BLOB NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX doc_updates_by_doc ON doc_updates (doc_id, seq);
