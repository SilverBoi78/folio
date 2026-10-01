ALTER TABLE pages_idx ADD COLUMN ord TEXT NOT NULL DEFAULT '';
ALTER TABLE pages_idx ADD COLUMN edited_at INTEGER NOT NULL DEFAULT 0;

CREATE INDEX pages_idx_by_parent ON pages_idx (parent_id);

CREATE TABLE props_idx (
    page_id TEXT NOT NULL,
    key     TEXT NOT NULL,
    value   TEXT NOT NULL,
    PRIMARY KEY (page_id, key)
) STRICT, WITHOUT ROWID;
