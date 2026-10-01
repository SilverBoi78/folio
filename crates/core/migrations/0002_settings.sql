-- Small key/value settings that belong to this device's data, such as the id
-- of the private local workspace.

CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT;
