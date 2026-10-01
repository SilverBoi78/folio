CREATE TABLE pages_idx (
    rid          INTEGER PRIMARY KEY,
    id           TEXT NOT NULL UNIQUE,
    workspace_id TEXT,
    title        TEXT NOT NULL DEFAULT '',
    icon         TEXT NOT NULL DEFAULT '',
    parent_id    TEXT,
    kind         TEXT NOT NULL DEFAULT 'page',
    created_at   INTEGER NOT NULL DEFAULT 0,
    trashed      INTEGER NOT NULL DEFAULT 0,
    listed       INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE INDEX pages_idx_by_workspace ON pages_idx (workspace_id);

CREATE TABLE links (
    source_id TEXT NOT NULL,
    position  INTEGER NOT NULL,
    target_id TEXT NOT NULL,
    context   TEXT NOT NULL,
    PRIMARY KEY (source_id, position)
) STRICT;

CREATE INDEX links_by_target ON links (target_id);

CREATE TABLE tags (
    page_id TEXT NOT NULL,
    name    TEXT NOT NULL,
    PRIMARY KEY (page_id, name)
) STRICT, WITHOUT ROWID;

CREATE INDEX tags_by_name ON tags (name);

CREATE TABLE tasks (
    page_id  TEXT NOT NULL,
    position INTEGER NOT NULL,
    text     TEXT NOT NULL,
    checked  INTEGER NOT NULL,
    PRIMARY KEY (page_id, position)
) STRICT;

CREATE VIRTUAL TABLE fts USING fts5 (
    title,
    body,
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TABLE index_queue (
    doc_id TEXT PRIMARY KEY NOT NULL
) STRICT, WITHOUT ROWID;
